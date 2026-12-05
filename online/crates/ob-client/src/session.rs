//! The live session: loads the snapshot, keeps the WebSocket open, resumes after a drop with
//! backoff, fetches bundles and reloads when the store asks, and sends changes and calls one at a
//! time in the order they were made. Runs on a Tokio runtime; talks to the store only through
//! channels.
use std::time::Duration;

use ob_sdk::{Client, SdkError};
use ob_shared::records::{ChannelBundle, MessageRecord, ProjectBundle, Snapshot};
use ob_shared::wire::{Live, ServerFrame};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use uuid::Uuid;

use crate::calls::{Call, CallId};
use crate::chat::MESSAGE_PAGE;
use crate::ops::Op;
use crate::store::{Cmd, Conn, Update};
use ob_sdk::ws::{Connection, Ended};

/// The longest wait between reconnects.
pub const MAX_BACKOFF_SECS: u64 = 30;

/// The store's end of a session. Dropping `cmds` ends the session.
pub struct Link {
    pub cmds: UnboundedSender<Cmd>,
    pub updates: UnboundedReceiver<Update>,
}

/// Starts a session for workspace `ws` on `rt`.
pub fn start(rt: &tokio::runtime::Handle, client: Client, ws: Uuid) -> Link {
    let (cmd_tx, cmd_rx) = unbounded_channel();
    let (up_tx, up_rx) = unbounded_channel();
    rt.spawn(run(client, ws, cmd_rx, up_tx));
    Link { cmds: cmd_tx, updates: up_rx }
}

fn signed_out(e: &SdkError) -> bool {
    e.status() == Some(401)
}

enum Exit {
    Stop,
    SignedOut,
    Dropped(String),
}

async fn run(client: Client, ws: Uuid, mut cmds: UnboundedReceiver<Cmd>, updates: UnboundedSender<Update>) {
    let (perform_tx, perform_rx) = unbounded_channel();
    tokio::spawn(performer(client.clone(), ws, perform_rx, updates.clone()));
    let mut cursor: Option<i64> = None;
    let mut backoff = 1;
    loop {
        let _ = updates.send(Update::Status(Conn::Connecting));
        let exit = connected(&client, ws, &mut cursor, &mut cmds, &updates, &perform_tx, &mut backoff).await;
        let reason = match exit {
            Exit::Stop => return,
            Exit::SignedOut => {
                let _ = updates.send(Update::Status(Conn::SignedOut));
                return;
            }
            Exit::Dropped(reason) => reason,
        };
        let _ = updates.send(Update::Status(Conn::Offline { reason, retry_in_secs: backoff }));
        let sleep = tokio::time::sleep(Duration::from_secs(backoff));
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => break,
                cmd = cmds.recv() => match cmd {
                    None => return,
                    Some(Cmd::Perform { op, change }) => { let _ = perform_tx.send(Work::Change(op, change)); }
                    Some(Cmd::Call { id, call }) => { let _ = perform_tx.send(Work::Call(id, call)); }
                    // A reload happens anyway once connected again.
                    Some(Cmd::Reload) => cursor = None,
                    Some(Cmd::FetchBundle(_) | Cmd::FetchChannel(_)) => cursor = None,
                    // Asked again once live; typing doesn't matter offline.
                    Some(Cmd::FetchMessages { .. } | Cmd::Live(_)) => {}
                },
            }
        }
        backoff = (backoff * 2).min(MAX_BACKOFF_SECS);
    }
}

async fn load(client: &Client, ws: Uuid, updates: &UnboundedSender<Update>) -> Result<i64, SdkError> {
    let snap: Snapshot = client.get(&format!("/workspaces/{ws}/snapshot")).await?;
    let head = snap.head_seq;
    let _ = updates.send(Update::Snapshot(Box::new(snap)));
    Ok(head)
}

fn dropped(e: SdkError) -> Exit {
    if signed_out(&e) { Exit::SignedOut } else { Exit::Dropped(e.to_string()) }
}

/// One connection's life. Returns why it ended.
async fn connected(
    client: &Client,
    ws: Uuid,
    cursor: &mut Option<i64>,
    cmds: &mut UnboundedReceiver<Cmd>,
    updates: &UnboundedSender<Update>,
    perform_tx: &UnboundedSender<Work>,
    backoff: &mut u64,
) -> Exit {
    let mut conn: Connection = match client.connect(ws).await {
        Ok(c) => c,
        Err(e) => return dropped(e),
    };
    let head = match *cursor {
        Some(c) => c,
        None => match load(client, ws, updates).await {
            Ok(h) => h,
            Err(e) => return dropped(e),
        },
    };
    *cursor = Some(head);
    if let Err(e) = conn.resume(head).await {
        return dropped(e);
    }
    loop {
        tokio::select! {
            frame = conn.next() => match frame {
                Ok(ServerFrame::Hello { .. }) => {
                    *backoff = 1;
                    let _ = updates.send(Update::Status(Conn::Live));
                }
                Ok(ServerFrame::Ev(ev)) => {
                    *cursor = Some(cursor.unwrap_or(0).max(ev.seq));
                    let _ = updates.send(Update::Event(Box::new(ev)));
                }
                Ok(ServerFrame::Live { kind, data }) => {
                    let _ = updates.send(Update::Live(Live::parse(&kind, &data)));
                }
                Ok(ServerFrame::Resync { .. }) => {
                    match load(client, ws, updates).await {
                        Ok(h) => *cursor = Some(h),
                        Err(e) => return dropped(e),
                    }
                    if let Err(e) = conn.resume(cursor.unwrap_or(0)).await {
                        return dropped(e);
                    }
                }
                Ok(_) => {}
                Err(Ended::Closed { code: 4401, .. }) => return Exit::SignedOut,
                Err(Ended::Closed { code, reason }) => {
                    return Exit::Dropped(if reason.is_empty() { format!("closed ({code})") } else { reason });
                }
                Err(Ended::Dropped) => return Exit::Dropped("the connection dropped".into()),
            },
            cmd = cmds.recv() => match cmd {
                None => {
                    conn.close().await;
                    return Exit::Stop;
                }
                Some(Cmd::Perform { op, change }) => { let _ = perform_tx.send(Work::Change(op, change)); }
                Some(Cmd::Call { id, call }) => { let _ = perform_tx.send(Work::Call(id, call)); }
                Some(Cmd::Reload) => {
                    match load(client, ws, updates).await {
                        Ok(h) => *cursor = Some(h),
                        Err(e) => return dropped(e),
                    }
                    if let Err(e) = conn.resume(cursor.unwrap_or(0)).await {
                        return dropped(e);
                    }
                }
                Some(Cmd::FetchBundle(project)) => {
                    match client.get::<ProjectBundle>(&format!("/projects/{project}/snapshot")).await {
                        Ok(bundle) => { let _ = updates.send(Update::Bundle(Box::new(bundle))); }
                        // Access went again before the bundle came: the revoke event follows.
                        Err(e) if e.status() == Some(404) => {}
                        Err(e) => return dropped(e),
                    }
                }
                Some(Cmd::FetchChannel(channel)) => {
                    match client.get::<ChannelBundle>(&format!("/channels/{channel}")).await {
                        Ok(bundle) => { let _ = updates.send(Update::ChannelBundle(Box::new(bundle))); }
                        Err(e) if e.status() == Some(404) => {}
                        Err(e) => return dropped(e),
                    }
                }
                // Read here, between frames, so every event the store takes before the page
                // was written before the page was read (see `chat::Thread`).
                Some(Cmd::FetchMessages { channel, before }) => {
                    let mut path = format!("/channels/{channel}/messages?limit={MESSAGE_PAGE}");
                    if let Some(b) = before {
                        path.push_str(&format!("&before={b}"));
                    }
                    let result = client.get::<Vec<MessageRecord>>(&path).await;
                    // Only a failure to reach the server ends the connection.
                    let failed = match &result {
                        Err(e @ (SdkError::Network(_) | SdkError::Tls(_))) => Some(e.clone()),
                        _ => None,
                    };
                    let _ = updates.send(Update::Messages { channel, before, result });
                    if let Some(e) = failed {
                        return dropped(e);
                    }
                }
                Some(Cmd::Live(live)) => {
                    if let Err(e) = conn.send(&live.to_client_frame()).await {
                        return dropped(e);
                    }
                }
            },
        }
    }
}

/// What the performer sends.
enum Work {
    Change(u64, Op),
    Call(CallId, Call),
}

/// Sends changes and calls one at a time, in order, so two quick moves of one card land in
/// order, and an invite naming a new project comes after the project.
async fn performer(client: Client, ws: Uuid, mut rx: UnboundedReceiver<Work>, updates: UnboundedSender<Update>) {
    while let Some(work) = rx.recv().await {
        let update = match work {
            Work::Change(op, change) => {
                let req = change.request_in(ws);
                let body = req.body.map(|b| serde_json::to_vec(&b).expect("bodies serialize"));
                let result = client.send_change(req.method, &req.path, body).await.map(|(_, _, seq)| seq);
                Update::Done { op, result }
            }
            Work::Call(id, call) => {
                let req = call.request_in(ws);
                let body = req.body.map(|b| serde_json::to_vec(&b).expect("bodies serialize"));
                let result = client.send_raw(req.method, &req.path, body).await.map(|(_, value)| value);
                Update::Answer { id, result }
            }
        };
        if updates.send(update).is_err() {
            return;
        }
    }
}
