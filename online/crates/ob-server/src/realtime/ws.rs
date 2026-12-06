//! `GET /workspaces/{ws}/ws`: the live connection.
//!
//! The server sends `hello {conn_id, head_seq}`. The client answers `resume {after_seq}`; the server
//! then sends every event after it that the person may receive, or `resync` when the cursor is
//! before the pruned log (or past the head). After that, each commit wakes the connection, which
//! reads the new events through the same access filter. Frames go through a bounded queue to a
//! writer task: a queue that stays full, or a write that waits, longer than the send timeout closes the
//! connection as too slow, and the client resumes from its cursor.
//!
//! Live frames (who is online, who is typing, who is editing a page and its unsaved text) carry no
//! seq. After each accepted `resume` the server sends who is online and who is editing which page;
//! then each change, typing in channels, and page leases and text, as they happen. Every one is checked against what the
//! person may see at that moment, like events.
//!
//! Pages: `doc.edit {editing: true}` asks for a page's lease and is answered with `doc.lease`;
//! `doc.frame` sends the text being typed, which renews the lease (or takes it when free) and goes
//! to everyone else who can see the page. The lease is let go on `doc.edit {editing: false}` and
//! when the connection closes; it lapses 30 s after the last frame.
use std::collections::HashSet;

use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use ob_shared::access::Level;
use ob_shared::docs::MAX_DOC_BYTES;
use ob_shared::wire::{ClientFrame, Live, ServerFrame};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc};
use tokio::time::Instant;
use uuid::Uuid;

use super::deliver::{self, PAGE};
use super::hub::LiveNote;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::service::docs;
use crate::state::AppState;

/// Close codes the client acts on.
pub const CLOSE_SLOW: u16 = 4008;
pub const CLOSE_SIGNED_OUT: u16 = 4401;

/// The largest frame a client may send: a page's whole text (256 KiB) escaped in JSON, with room.
pub const MAX_CLIENT_FRAME: usize = 1024 * 1024;

pub async fn connect(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    let me = Member::load(&state, session, ws).await?;
    Ok(upgrade.max_message_size(MAX_CLIENT_FRAME).on_upgrade(move |socket| run(state, me, socket)))
}

enum Outcome {
    Closed,
    Slow,
    SignedOut,
}

async fn run(state: AppState, me: Member, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::channel::<Message>(state.config.ws_queue.max(1));
    let send_timeout = state.config.ws_send_timeout;
    let writer = tokio::spawn(async move {
        while let Some(message) = rx.recv().await {
            let closing = matches!(message, Message::Close(_));
            match tokio::time::timeout(send_timeout, sink.send(message)).await {
                Ok(Ok(())) if !closing => {}
                _ => break,
            }
        }
        let _ = sink.close().await;
    });

    let mut editing = Editing::default();
    let outcome = serve(&state, &me, &tx, &mut stream, &mut editing).await;
    // The pages this connection was editing are free again.
    let held: Vec<Uuid> = editing.held.into_iter().collect();
    if !held.is_empty()
        && let Ok(released) = docs::end_editing(&state.pool, me.ws, me.user_id, &held).await
    {
        docs::released(&state, me.ws, &released);
    }
    let close = match outcome {
        Ok(Outcome::Closed) | Err(_) => None,
        Ok(Outcome::Slow) => Some((CLOSE_SLOW, "too slow; resume from your cursor")),
        Ok(Outcome::SignedOut) => Some((CLOSE_SIGNED_OUT, "signed out")),
    };
    if let Some((code, reason)) = close {
        // A full queue cannot take the close frame either; then the socket is simply dropped.
        let _ = tx.try_send(Message::Close(Some(CloseFrame { code, reason: Utf8Bytes::from_static(reason) })));
    }
    drop(tx);
    if matches!(outcome, Ok(Outcome::Slow)) {
        writer.abort();
    } else {
        let _ = writer.await;
    }
}

fn frame(frame: &ServerFrame) -> Message {
    Message::Text(serde_json::to_string(frame).expect("frames serialize").into())
}

/// Queues a frame, waiting for room at most the send timeout; `false` when the reader is too slow
/// (the queue stayed full) or the writer is gone. A healthy reader catching up on a long gap keeps
/// the queue moving, so only a stalled one is cut off.
async fn queue(state: &AppState, tx: &mpsc::Sender<Message>, message: Message) -> bool {
    matches!(tokio::time::timeout(state.config.ws_send_timeout, tx.send(message)).await, Ok(Ok(())))
}

/// The pages a connection edits, and how fast it may send their text.
#[derive(Default)]
struct Editing {
    /// Pages whose lease this connection took; let go when it closes.
    held: HashSet<Uuid>,
    frames: FrameBudget,
}

/// Frames a connection may send: a burst of `BURST`, then one per `FRAME_EVERY`. Clients send one
/// at most every 250 ms; the burst absorbs frames bunched up on the way. Frames past the budget are
/// dropped (the saved text follows anyway).
#[derive(Default)]
struct FrameBudget {
    used: u32,
    since: Option<Instant>,
}

const BURST: u32 = 5;
const FRAME_EVERY: std::time::Duration = std::time::Duration::from_millis(100);

impl FrameBudget {
    fn take(&mut self, now: Instant) -> bool {
        let since = *self.since.get_or_insert(now);
        let earned = (now.saturating_duration_since(since).as_millis() / FRAME_EVERY.as_millis()) as u32;
        if earned > 0 {
            self.used = self.used.saturating_sub(earned);
            self.since = Some(since + FRAME_EVERY * earned);
        }
        if self.used == 0 {
            // Nothing owed: the clock starts again from now.
            self.since = Some(now);
        }
        if self.used >= BURST {
            return false;
        }
        self.used += 1;
        true
    }
}

async fn serve(
    state: &AppState,
    me: &Member,
    tx: &mpsc::Sender<Message>,
    stream: &mut futures_util::stream::SplitStream<WebSocket>,
    editing: &mut Editing,
) -> ApiResult<Outcome> {
    let mut heads = state.hub.head(me.ws);
    let mut person = state.hub.person(me.user_id);
    let mut live = state.hub.live();
    let conn_id = Uuid::new_v4();
    let (head, _) = deliver::log_bounds(&state.pool, me.ws).await?;
    if !queue(state, tx, frame(&ServerFrame::Hello { conn_id, head_seq: head })).await {
        return Ok(Outcome::Slow);
    }
    // Online while this connection is open.
    let _online = state.hub.connected(me.ws, me.user_id);
    // No events, and nothing live, until the client says where it is.
    let mut cursor: Option<i64> = None;
    let mut last_typing: Option<Instant> = None;
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + state.config.ws_ping, state.config.ws_ping);
    loop {
        tokio::select! {
            incoming = stream.next() => {
                let Some(Ok(message)) = incoming else { return Ok(Outcome::Closed) };
                let text = match message {
                    Message::Text(text) => text,
                    Message::Close(_) => return Ok(Outcome::Closed),
                    _ => continue,
                };
                match serde_json::from_str::<ClientFrame>(&text) {
                    Ok(ClientFrame::Resume { after_seq }) => {
                        let (head, pruned) = deliver::log_bounds(&state.pool, me.ws).await?;
                        if deliver::cursor_is_usable(after_seq, head, pruned) {
                            cursor = Some(after_seq);
                            if !send_online(state, me, tx).await? {
                                return Ok(Outcome::Slow);
                            }
                        } else {
                            // The client reloads the snapshot and resumes from its seq.
                            cursor = None;
                            if !queue(state, tx, frame(&ServerFrame::Resync { head_seq: head })).await {
                                return Ok(Outcome::Slow);
                            }
                            continue;
                        }
                    }
                    Ok(ClientFrame::Ping) => {
                        if !queue(state, tx, frame(&ServerFrame::Pong)).await {
                            return Ok(Outcome::Slow);
                        }
                        continue;
                    }
                    // A read-only token can't take a page, send its text, or say it is typing.
                    Ok(ClientFrame::Live { .. }) if !me.session.can_write => continue,
                    Ok(ClientFrame::Live { kind, data }) => {
                        let ok = match Live::parse(&kind, &data) {
                            Live::Typing { channel_id, .. } => {
                                typing(state, me, channel_id, &mut last_typing).await?;
                                true
                            }
                            // Pages are edited only once the client is caught up.
                            Live::DocEdit { doc_id, editing: true } if cursor.is_some() => {
                                edit_doc(state, me, tx, conn_id, editing, doc_id, None).await?
                            }
                            Live::DocEdit { doc_id, editing: false } => {
                                stop_editing(state, me, conn_id, editing, doc_id).await?;
                                true
                            }
                            Live::DocFrame { doc_id, content, .. }
                                if cursor.is_some()
                                    && content.len() <= MAX_DOC_BYTES
                                    && editing.frames.take(Instant::now()) =>
                            {
                                edit_doc(state, me, tx, conn_id, editing, doc_id, Some(content)).await?
                            }
                            _ => true,
                        };
                        if !ok {
                            return Ok(Outcome::Slow);
                        }
                        continue;
                    }
                    Err(_) => continue,
                }
            }
            note = live.recv() => {
                let sent = match note {
                    Ok(note) if cursor.is_some() => {
                        // Text saved before a lease changed reaches the client before the change.
                        if matches!(note, LiveNote::DocLease { .. })
                            && let Some(after) = cursor.as_mut()
                            && !deliver_from(state, me, tx, after).await?
                        {
                            return Ok(Outcome::Slow);
                        }
                        pass_on(state, me, tx, conn_id, note).await?
                    }
                    Ok(_) => true,
                    // Missed some: say again who is online.
                    Err(broadcast::error::RecvError::Lagged(_)) if cursor.is_some() => send_online(state, me, tx).await?,
                    Err(broadcast::error::RecvError::Lagged(_)) => true,
                    Err(broadcast::error::RecvError::Closed) => return Ok(Outcome::Closed),
                };
                if !sent {
                    return Ok(Outcome::Slow);
                }
                continue;
            }
            changed = heads.changed() => {
                if changed.is_err() {
                    return Ok(Outcome::Closed);
                }
            }
            changed = person.changed() => {
                if changed.is_err() || !still_signed_in(state, me).await? {
                    return Ok(Outcome::SignedOut);
                }
                // Access may have changed; the next delivery reads it afresh.
            }
            _ = ping.tick() => {
                if !queue(state, tx, Message::Ping(Default::default())).await {
                    return Ok(Outcome::Slow);
                }
                continue;
            }
        }
        if let Some(after) = cursor.as_mut()
            && !deliver_from(state, me, tx, after).await?
        {
            return Ok(Outcome::Slow);
        }
    }
}

/// Who is online now, of the people this person can see, then who is editing the pages they can
/// see (what was missed while away is not replayed).
async fn send_online(state: &AppState, me: &Member, tx: &mpsc::Sender<Message>) -> ApiResult<bool> {
    let users: Vec<Uuid> = sqlx::query_scalar(
        "SELECT u FROM unnest($3::uuid[]) AS u WHERE u IN (SELECT ob_visible_people($1, $2)) ORDER BY u",
    )
    .bind(me.ws)
    .bind(me.user_id)
    .bind(state.hub.online(me.ws))
    .fetch_all(&state.pool)
    .await?;
    if !queue(state, tx, frame(&Live::Online { users }.to_server_frame())).await {
        return Ok(false);
    }
    let leases: Vec<(Uuid, Uuid, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT d.id, d.editing_user_id, d.editing_until FROM doc d
         WHERE d.workspace_id = $1 AND d.editing_until > now()
           AND d.id IN (SELECT doc_id FROM ob_visible_docs($1, $2))
         ORDER BY d.id",
    )
    .bind(me.ws)
    .bind(me.user_id)
    .fetch_all(&state.pool)
    .await?;
    for (doc_id, user_id, until) in leases {
        let live = Live::DocLease { doc_id, user_id: Some(user_id), until: Some(until) };
        if !queue(state, tx, frame(&live.to_server_frame())).await {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The least time between two typing notes from one connection; clients send one every few
/// seconds while typing.
const TYPING_EVERY: std::time::Duration = std::time::Duration::from_millis(1000);

/// This person is typing in a channel: tell the others who can see it, if they can see it too.
async fn typing(state: &AppState, me: &Member, channel: Uuid, last: &mut Option<Instant>) -> ApiResult<()> {
    if last.is_some_and(|at| at.elapsed() < TYPING_EVERY) {
        return Ok(());
    }
    if crate::service::chat::can_see(&mut *state.pool.acquire().await?, me.ws, me.user_id, channel).await? {
        *last = Some(Instant::now());
        state.hub.typing(me.ws, channel, me.user_id);
    }
    Ok(())
}

fn lease_frame(doc: Uuid, lease: Option<&ob_shared::records::DocLease>) -> Live {
    Live::DocLease { doc_id: doc, user_id: lease.map(|l| l.user_id), until: lease.map(|l| l.until) }
}

/// The person asks to edit a page (`content` is `None`) or sends the text they are typing. The
/// lease is taken or renewed when it is free; the asker learns who holds it, the others learn
/// when that changes, and the text goes to everyone else who can see the page. `false` when the
/// reader is too slow.
async fn edit_doc(
    state: &AppState,
    me: &Member,
    tx: &mpsc::Sender<Message>,
    conn_id: Uuid,
    editing: &mut Editing,
    doc: Uuid,
    content: Option<String>,
) -> ApiResult<bool> {
    let now = docs::begin_editing(&state.pool, me.ws, me.user_id, doc).await?;
    if !now.visible {
        editing.held.remove(&doc);
        if now.changed {
            state.hub.doc_lease(me.ws, doc, None, Some(conn_id));
        }
        return Ok(true);
    }
    let mine = now.lease.as_ref().filter(|l| l.user_id == me.user_id);
    if mine.is_some() {
        editing.held.insert(doc);
    } else {
        editing.held.remove(&doc);
    }
    if now.changed {
        state.hub.doc_lease(me.ws, doc, now.lease.clone(), Some(conn_id));
    }
    // The asker hears who holds the lease when asking, when it changed, and when a frame didn't
    // count because someone else holds it.
    if (content.is_none() || now.changed || mine.is_none())
        && !queue(state, tx, frame(&lease_frame(doc, now.lease.as_ref()).to_server_frame())).await
    {
        return Ok(false);
    }
    if let (Some(lease), Some(content)) = (mine, content) {
        state.hub.doc_frame(docs::frame_note(me.ws, conn_id, lease, &content));
    }
    Ok(true)
}

/// The person stops editing a page: its lease, if they hold it, is let go.
async fn stop_editing(state: &AppState, me: &Member, conn_id: Uuid, editing: &mut Editing, doc: Uuid) -> ApiResult<()> {
    editing.held.remove(&doc);
    for released in docs::end_editing(&state.pool, me.ws, me.user_id, &[doc]).await? {
        state.hub.doc_lease(me.ws, released, None, Some(conn_id));
    }
    Ok(())
}

/// Passes a live note on, if it is for this workspace, about someone else, and something this
/// person may see now. `false` when the reader is too slow.
async fn pass_on(
    state: &AppState,
    me: &Member,
    tx: &mpsc::Sender<Message>,
    conn_id: Uuid,
    note: LiveNote,
) -> ApiResult<bool> {
    let live = match note {
        LiveNote::Presence { ws, user, online } if ws == me.ws && user != me.user_id => {
            let visible: bool = sqlx::query_scalar("SELECT $3 IN (SELECT ob_visible_people($1, $2))")
                .bind(me.ws)
                .bind(me.user_id)
                .bind(user)
                .fetch_one(&state.pool)
                .await?;
            visible.then_some(Live::Presence { user_id: user, online })
        }
        LiveNote::Typing { ws, channel, user } if ws == me.ws && user != me.user_id => {
            let mut conn = state.pool.acquire().await?;
            crate::service::chat::can_see(&mut conn, me.ws, me.user_id, channel)
                .await?
                .then_some(Live::Typing { channel_id: channel, user_id: user })
        }
        // The person's other windows hear about their own lease too.
        LiveNote::DocLease { ws, from, doc, lease } if ws == me.ws && from != Some(conn_id) => {
            let mut conn = state.pool.acquire().await?;
            (docs::level(&mut conn, me.ws, me.user_id, doc).await? > Level::None)
                .then(|| lease_frame(doc, lease.as_ref()))
        }
        LiveNote::DocFrame { ws, from, doc, user, content, until } if ws == me.ws && from != conn_id => {
            let mut conn = state.pool.acquire().await?;
            (docs::level(&mut conn, me.ws, me.user_id, doc).await? > Level::None).then(|| Live::DocFrame {
                doc_id: doc,
                user_id: user,
                content: content.to_string(),
                until: Some(until),
            })
        }
        _ => None,
    };
    match live {
        Some(live) => Ok(queue(state, tx, frame(&live.to_server_frame())).await),
        None => Ok(true),
    }
}

/// Sends everything after `*after` that the person may receive and moves the cursor past it.
async fn deliver_from(state: &AppState, me: &Member, tx: &mpsc::Sender<Message>, after: &mut i64) -> ApiResult<bool> {
    loop {
        let events =
            deliver::visible_events(&state.pool, me.ws, me.user_id, !me.session.is_api(), *after, PAGE).await?;
        let full_page = events.len() as i64 == PAGE;
        for event in events {
            *after = event.seq;
            if !queue(state, tx, frame(&ServerFrame::Ev(event))).await {
                return Ok(false);
            }
        }
        if !full_page {
            return Ok(true);
        }
    }
}

async fn still_signed_in(state: &AppState, me: &Member) -> ApiResult<bool> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM auth_token t
             JOIN workspace_member m ON m.user_id = t.user_id AND m.workspace_id = $2
             WHERE t.id = $1 AND t.revoked_at IS NULL AND (t.expires_at IS NULL OR t.expires_at > now())
               AND m.deactivated_at IS NULL
         )",
    )
    .bind(me.session.token_id)
    .bind(me.ws)
    .fetch_one(&state.pool)
    .await?;
    Ok(ok)
}

// --- GET /workspaces/{ws}/events?after= (catch-up without a socket, for agents and tests) ---

#[derive(Deserialize)]
pub struct EventsQuery {
    pub after: i64,
    pub limit: Option<i64>,
}

#[derive(Serialize)]
pub struct EventsPage {
    pub head_seq: i64,
    pub events: Vec<ob_shared::wire::EventEnvelope>,
}

pub async fn events(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Query(q): Query<EventsQuery>,
) -> ApiResult<axum::Json<EventsPage>> {
    let me = Member::load(&state, session, ws).await?;
    let (head, pruned) = deliver::log_bounds(&state.pool, ws).await?;
    if !deliver::cursor_is_usable(q.after, head, pruned) {
        return Err(ApiError::new(
            axum::http::StatusCode::GONE,
            "resync",
            "These events are no longer kept. Reload the snapshot.",
        )
        .with_details(serde_json::json!({ "head_seq": head })));
    }
    let limit = q.limit.unwrap_or(PAGE).clamp(1, PAGE);
    let events = deliver::visible_events(&state.pool, ws, me.user_id, !me.session.is_api(), q.after, limit).await?;
    Ok(axum::Json(EventsPage { head_seq: head, events }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_come_in_bursts_of_five_then_one_per_100_ms() {
        let start = Instant::now();
        let mut budget = FrameBudget::default();
        for n in 0..BURST {
            assert!(budget.take(start), "frame {n} of the burst");
        }
        assert!(!budget.take(start), "past the burst");
        assert!(!budget.take(start + std::time::Duration::from_millis(99)));
        assert!(budget.take(start + std::time::Duration::from_millis(100)), "one earned");
        assert!(!budget.take(start + std::time::Duration::from_millis(150)));
        // A client sending every 250 ms is never refused.
        let mut budget = FrameBudget::default();
        for n in 0..100u32 {
            assert!(budget.take(start + std::time::Duration::from_millis(250) * n), "frame {n}");
        }
        // After a pause the whole burst is back.
        let later = start + std::time::Duration::from_secs(60);
        for n in 0..BURST {
            assert!(budget.take(later), "frame {n} after a pause");
        }
        assert!(!budget.take(later));
    }
}
