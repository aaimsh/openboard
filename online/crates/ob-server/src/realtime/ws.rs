//! `GET /workspaces/{ws}/ws`: the live connection.
//!
//! The server sends `hello {conn_id, head_seq}`. The client answers `resume {after_seq}`; the server
//! then sends every event after it that the person may receive, or `resync` when the cursor is
//! before the pruned log (or past the head). After that, each commit wakes the connection, which
//! reads the new events through the same access filter. Frames go through a bounded queue to a
//! writer task: a queue that stays full, or a write that waits, longer than the send timeout closes the
//! connection as too slow, and the client resumes from its cursor.
//!
//! Live frames (who is online, who is typing) carry no seq. After each accepted `resume` the
//! server sends who is online; then each change, and typing in channels, as they happen. Every
//! one is checked against what the person may see at that moment, like events.
use axum::extract::ws::{CloseFrame, Message, Utf8Bytes, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use ob_shared::wire::{ClientFrame, Live, ServerFrame};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc};
use tokio::time::Instant;
use uuid::Uuid;

use super::deliver::{self, PAGE};
use super::hub::LiveNote;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

/// Close codes the client acts on.
pub const CLOSE_SLOW: u16 = 4008;
pub const CLOSE_SIGNED_OUT: u16 = 4401;

pub async fn connect(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    let me = Member::load(&state, session, ws).await?;
    Ok(upgrade.max_message_size(64 * 1024).on_upgrade(move |socket| run(state, me, socket)))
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

    let outcome = serve(&state, &me, &tx, &mut stream).await;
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

async fn serve(
    state: &AppState,
    me: &Member,
    tx: &mpsc::Sender<Message>,
    stream: &mut futures_util::stream::SplitStream<WebSocket>,
) -> ApiResult<Outcome> {
    let mut heads = state.hub.head(me.ws);
    let mut person = state.hub.person(me.user_id);
    let mut live = state.hub.live();
    let (head, _) = deliver::log_bounds(&state.pool, me.ws).await?;
    if !queue(state, tx, frame(&ServerFrame::Hello { conn_id: Uuid::new_v4(), head_seq: head })).await {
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
                    Ok(ClientFrame::Live { kind, data }) => {
                        if let Live::Typing { channel_id, .. } = Live::parse(&kind, &data) {
                            typing(state, me, channel_id, &mut last_typing).await?;
                        }
                        continue;
                    }
                    Err(_) => continue,
                }
            }
            note = live.recv() => {
                let sent = match note {
                    Ok(note) if cursor.is_some() => pass_on(state, me, tx, note).await?,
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

/// Who is online now, of the people this person can see.
async fn send_online(state: &AppState, me: &Member, tx: &mpsc::Sender<Message>) -> ApiResult<bool> {
    let users: Vec<Uuid> = sqlx::query_scalar(
        "SELECT u FROM unnest($3::uuid[]) AS u WHERE u IN (SELECT ob_visible_people($1, $2)) ORDER BY u",
    )
    .bind(me.ws)
    .bind(me.user_id)
    .bind(state.hub.online(me.ws))
    .fetch_all(&state.pool)
    .await?;
    Ok(queue(state, tx, frame(&Live::Online { users }.to_server_frame())).await)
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

/// Passes a live note on, if it is for this workspace, about someone else, and something this
/// person may see now. `false` when the reader is too slow.
async fn pass_on(state: &AppState, me: &Member, tx: &mpsc::Sender<Message>, note: LiveNote) -> ApiResult<bool> {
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
        let events = deliver::visible_events(&state.pool, me.ws, me.user_id, *after, PAGE).await?;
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
    let events = deliver::visible_events(&state.pool, ws, me.user_id, q.after, limit).await?;
    Ok(axum::Json(EventsPage { head_seq: head, events }))
}
