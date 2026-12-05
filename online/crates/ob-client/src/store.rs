//! The client's state: the replica the server's events keep current, the person's changes that
//! are on their way, and what the window shows (the replica with those changes on top).
//!
//! Pure: no I/O and no clock. The live session ([`crate::session`]) feeds it [`Update`]s and
//! carries out the [`Cmd`]s it returns.
//!
//! A change's life: [`Store::begin`] shows it at once and returns the request to send. If the
//! server refuses, it is taken back and the refusal is kept as a [`Notice`]. If the server
//! accepts, its answer names the seq of the event it wrote, and the change stays shown until the
//! replica has reached that seq (the event may arrive before or after the answer), so the window
//! never flickers back to the old state.
use chrono::{DateTime, Duration, Utc};
use ob_sdk::SdkError;
use ob_shared::access::Level;
use ob_shared::records::{ChannelBundle, ProjectBundle, Snapshot};
use ob_shared::replica::{Applied, add_bundle, add_channel_bundle, apply};
use ob_shared::wire::EventEnvelope;
use uuid::Uuid;

use crate::calls::{Call, CallId};
use crate::ops::Op;
use crate::query;

/// How long an accepted change waits for its event before it is dropped anyway.
pub const ACK_WAIT: Duration = Duration::seconds(15);

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Conn {
    /// Loading the snapshot or opening the live connection.
    #[default]
    Connecting,
    Live,
    /// The connection dropped; the window shows what it had, read-only, and retries.
    Offline {
        reason: String,
        retry_in_secs: u64,
    },
    /// The session's token stopped working (signed out elsewhere, deactivated).
    SignedOut,
}

pub type OpId = u64;

/// From the live session to the store.
#[derive(Debug)]
pub enum Update {
    Status(Conn),
    Snapshot(Box<Snapshot>),
    Event(Box<EventEnvelope>),
    Bundle(Box<ProjectBundle>),
    /// A private channel or direct message this person was let into.
    ChannelBundle(Box<ChannelBundle>),
    /// The server's answer to a change: the seq of the event it wrote, if it wrote one.
    Done {
        op: OpId,
        result: Result<Option<i64>, SdkError>,
    },
    /// The server's answer to a call (the window handles it; the store has nothing to do).
    Answer {
        id: CallId,
        result: Result<serde_json::Value, SdkError>,
    },
}

/// From the store to the live session.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Reload,
    FetchBundle(Uuid),
    FetchChannel(Uuid),
    Perform { op: OpId, change: Op },
    Call { id: CallId, call: Call },
}

/// Something to tell the person.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// A change was refused; it has been taken back.
    Refused { message: String },
    /// Someone saved the notes while this person's save was on its way. Both texts are kept.
    NotesConflict { task: Uuid, mine: String, theirs: String, theirs_version: i64 },
}

/// Why a change was not even sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotLoaded,
    Offline,
    NotAllowed,
}

impl Refusal {
    pub fn message(&self) -> &'static str {
        match self {
            Refusal::NotLoaded => "Still loading.",
            Refusal::Offline => "Offline: nothing can be changed until the connection is back.",
            Refusal::NotAllowed => "You can view this, not change it.",
        }
    }
}

#[derive(Clone, Debug)]
struct Pending {
    id: OpId,
    op: Op,
    /// The server accepted it, at this time.
    acked_at: Option<DateTime<Utc>>,
    /// The seq of the event the server wrote for it.
    seq: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Store {
    replica: Option<Snapshot>,
    shown: Option<Snapshot>,
    pending: Vec<Pending>,
    conn: Conn,
    notices: Vec<Notice>,
    next_op: OpId,
    /// Bumped on every change to what is shown, so views can tell they are current.
    pub revision: u64,
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// What the window shows: the replica with the changes on their way.
    pub fn shown(&self) -> Option<&Snapshot> {
        self.shown.as_ref()
    }

    /// The server's state as this client last heard it.
    pub fn replica(&self) -> Option<&Snapshot> {
        self.replica.as_ref()
    }

    pub fn conn(&self) -> &Conn {
        &self.conn
    }

    /// Changes can be made only while live.
    pub fn writable(&self) -> bool {
        self.conn == Conn::Live && self.replica.is_some()
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// Shows `op` at once and returns the command that sends it.
    pub fn begin(&mut self, op: Op, now: DateTime<Utc>) -> Result<Cmd, Refusal> {
        let Some(shown) = &self.shown else { return Err(Refusal::NotLoaded) };
        if self.conn != Conn::Live {
            return Err(Refusal::Offline);
        }
        if !allowed(shown, &op) {
            return Err(Refusal::NotAllowed);
        }
        self.next_op += 1;
        let id = self.next_op;
        self.pending.push(Pending { id, op: op.clone(), acked_at: None, seq: None });
        self.recompute(now);
        Ok(Cmd::Perform { op: id, change: op })
    }

    /// Takes one update from the session. Returns what the session should do next.
    pub fn receive(&mut self, update: Update, now: DateTime<Utc>) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        match update {
            Update::Status(conn) => {
                self.conn = conn;
                self.revision += 1;
            }
            Update::Snapshot(snap) => {
                self.replica = Some(*snap);
                self.settle();
                self.recompute(now);
            }
            Update::Bundle(bundle) => {
                if let Some(replica) = &mut self.replica {
                    add_bundle(replica, *bundle);
                    self.recompute(now);
                }
            }
            Update::ChannelBundle(bundle) => {
                if let Some(replica) = &mut self.replica {
                    add_channel_bundle(replica, *bundle);
                    self.recompute(now);
                }
            }
            Update::Event(ev) => {
                let Some(replica) = &mut self.replica else { return cmds };
                match apply(replica, &ev) {
                    Applied::Done => {}
                    Applied::Ignored => return cmds,
                    Applied::NeedsProject(project) => cmds.push(Cmd::FetchBundle(project)),
                    Applied::NeedsChannel(channel) => cmds.push(Cmd::FetchChannel(channel)),
                    Applied::NeedsResync | Applied::Malformed(_) => cmds.push(Cmd::Reload),
                }
                self.settle();
                self.recompute(now);
            }
            Update::Done { op, result } => {
                let Some(i) = self.pending.iter().position(|p| p.id == op) else { return cmds };
                match result {
                    Ok(seq) => {
                        self.pending[i].acked_at = Some(now);
                        self.pending[i].seq = seq;
                        self.settle();
                    }
                    Err(e) => {
                        let p = self.pending.remove(i);
                        self.notices.push(refusal_notice(&p.op, &e));
                    }
                }
                self.recompute(now);
            }
            Update::Answer { .. } => {}
        }
        cmds
    }

    /// Drops accepted changes whose event never came (it may have been filtered away).
    pub fn tick(&mut self, now: DateTime<Utc>) {
        let before = self.pending.len();
        self.pending.retain(|p| p.acked_at.is_none_or(|at| now - at < ACK_WAIT));
        if self.pending.len() != before {
            self.recompute(now);
        }
    }

    /// Drops accepted changes the replica already shows: it has reached the seq of their event,
    /// or they wrote none.
    fn settle(&mut self) {
        let head = self.replica.as_ref().map_or(0, |r| r.head_seq);
        self.pending.retain(|p| p.acked_at.is_none() || p.seq.is_some_and(|seq| seq > head));
    }

    fn recompute(&mut self, now: DateTime<Utc>) {
        self.shown = self.replica.as_ref().map(|r| {
            let mut s = r.clone();
            for p in &self.pending {
                p.op.apply(&mut s, now);
            }
            s
        });
        self.revision += 1;
    }
}

/// The access check the server will make, so a viewer's click is refused here first.
fn allowed(snap: &Snapshot, op: &Op) -> bool {
    use ob_shared::model::{ProjectRole, WorkspaceRole as W};
    let me = query::my_role(snap);
    let staff = me.is_some_and(W::is_staff);
    let role_of = |user: &uuid::Uuid| snap.people.get(user).map(|p| p.role);
    // Nobody does this to their own account, and only the owner to the owner's.
    let can_touch = |user: &uuid::Uuid| staff && *user != snap.me && role_of(user).is_some_and(|r| r != W::Owner);
    match op {
        Op::CreateProject(_) => me.is_some_and(|r| r != W::Guest),
        Op::Pin { .. } | Op::Unpin { .. } => op.project(snap).is_some_and(|p| query::level(snap, p) >= Level::View),
        Op::ArchiveProject { .. } | Op::UnarchiveProject { .. } | Op::UpdateProject { .. } => {
            op.project(snap).is_some_and(|p| query::level(snap, p) >= Level::Manage)
        }
        Op::SetRole { user, role } => {
            can_touch(user)
                && *role != W::Owner
                // Only the owner makes admins.
                && (*role != W::Admin || me == Some(W::Owner) || role_of(user) == Some(W::Admin))
        }
        Op::Deactivate { user } | Op::Reactivate { user } => can_touch(user),
        Op::SetProjectMember { project_id, user, role } => {
            query::level(snap, *project_id) >= Level::Manage
                && role_of(user).is_some_and(|r| !(r == W::Guest && *role == ProjectRole::Manager))
        }
        Op::RemoveProjectMember { project_id, user } => {
            query::level(snap, *project_id) >= Level::Manage
                && snap.project_members.iter().any(|m| m.project_id == *project_id && m.user_id == *user)
        }
        Op::Rename { name } => !name.trim().is_empty(),
        Op::RevokeInvite { id } => staff && snap.invites.get(id).is_some_and(|i| i.revoked_at.is_none()),
        _ => op.project(snap).is_some_and(|p| query::level(snap, p) >= Level::Edit),
    }
}

fn refusal_notice(op: &Op, e: &SdkError) -> Notice {
    if let (Op::UpdateTask { id, patch }, Some("notes_conflict")) = (op, e.code())
        && let (Some(mine), Some(details)) = (&patch.notes, e.details())
    {
        return Notice::NotesConflict {
            task: *id,
            mine: mine.clone(),
            theirs: details["notes"].as_str().unwrap_or_default().to_string(),
            theirs_version: details["notes_version"].as_i64().unwrap_or_default(),
        };
    }
    let message = match e {
        SdkError::Api(_) => e.to_string(),
        SdkError::Network(_) => "The server could not be reached; the change was not saved.".to_string(),
        SdkError::Decode(_) => "The server's answer was not understood; the change may not be saved.".to_string(),
        SdkError::Tls(_) => {
            "The server's certificate can't be checked on this computer; the change was not saved.".to_string()
        }
    };
    Notice::Refused { message }
}

/// A call's failure in words: the server's own message for a refusal.
pub fn error_text(e: &SdkError) -> String {
    match e {
        SdkError::Api(_) => e.to_string(),
        SdkError::Network(_) => "The server could not be reached. Try again when the connection is back.".to_string(),
        SdkError::Decode(_) => "The server's answer was not understood.".to_string(),
        SdkError::Tls(_) => "The server's certificate can't be checked on this computer.".to_string(),
    }
}
