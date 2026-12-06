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
//!
//! Chat messages are not in the replica: the store keeps the open channels' messages beside it
//! ([`crate::chat::Chat`]), with who is online and typing. Pages' live state (who edits them, the
//! text being typed) and this person's editing are beside it too ([`crate::docs::Docs`]).
use chrono::{DateTime, Duration, Utc};
use ob_sdk::SdkError;
use ob_shared::access::Level;
use ob_shared::records::{ChannelBundle, MessageRecord, ProjectBundle, Snapshot};
use ob_shared::replica::{Applied, add_bundle, add_channel_bundle, apply};
use ob_shared::wire::{EventEnvelope, Live};
use uuid::Uuid;

use crate::calls::{Call, CallId};
use crate::chat::{self, Chat, ShownMessage, TYPING_EVERY};
use crate::docs::{self as pages, Docs};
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
    /// A page of a channel's messages: the newest, or the ones before a seq.
    Messages {
        channel: Uuid,
        before: Option<i64>,
        result: Result<Vec<MessageRecord>, SdkError>,
    },
    /// Who is online, or typing.
    Live(Live),
}

/// From the store to the live session.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Reload,
    FetchBundle(Uuid),
    FetchChannel(Uuid),
    Perform {
        op: OpId,
        change: Op,
    },
    Call {
        id: CallId,
        call: Call,
    },
    /// A page of a channel's messages: the newest, or the ones before a seq.
    FetchMessages {
        channel: Uuid,
        before: Option<i64>,
    },
    /// A live frame to send: this person is typing (in a channel, or a page's text), or stops
    /// editing a page.
    Live(Live),
}

/// Something to tell the person.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    /// A change was refused; it has been taken back.
    Refused { message: String },
    /// Someone saved the notes while this person's save was on its way. Both texts are kept.
    NotesConflict { task: Uuid, mine: String, theirs: String, theirs_version: i64 },
    /// Someone (`by`) saved a page while this person's save was on its way. Both texts are kept;
    /// the page waits for the person to settle it ([`Store::settle_conflict`]).
    DocConflict { doc: Uuid, mine: String, theirs: String, theirs_version: i64, by: Option<Uuid> },
    /// Text typed in a page couldn't be saved (someone else is editing it, it became read-only);
    /// here it is, so nothing is lost.
    DocUnsaved { doc: Uuid, mine: String, why: String },
    /// A page's lease ran out: this person's (`mine`: they stopped typing for 30 s), or someone
    /// else's.
    LeaseEnded { doc: Uuid, mine: bool },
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
    /// When it was made.
    at: DateTime<Utc>,
    /// The server accepted it, at this time.
    acked_at: Option<DateTime<Utc>>,
    /// The seq of the event the server wrote for it.
    seq: Option<i64>,
}

#[derive(Debug, Default)]
pub struct Store {
    pub(crate) replica: Option<Snapshot>,
    pub(crate) shown: Option<Snapshot>,
    pending: Vec<Pending>,
    conn: Conn,
    pub(crate) notices: Vec<Notice>,
    next_op: OpId,
    chat: Chat,
    pub(crate) docs: Docs,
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

    /// Everything this person changed has reached the server: every change has its answer (one
    /// the server took is saved even before its event comes; a refused one was taken back and the
    /// person told), and no page has typed text waiting to be saved. Quit, Sign Out and closing
    /// the window wait for this.
    pub fn all_saved(&self) -> bool {
        self.pending.iter().all(|p| p.acked_at.is_some()) && self.docs.editing.values().all(pages::Editing::saved)
    }

    pub fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// The notices not taken yet.
    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    /// Shows `op` at once and returns the command that sends it.
    pub fn begin(&mut self, op: Op, now: DateTime<Utc>) -> Result<Cmd, Refusal> {
        let Some(shown) = &self.shown else { return Err(Refusal::NotLoaded) };
        if self.conn != Conn::Live {
            return Err(Refusal::Offline);
        }
        if !allowed(shown, &op) || !self.chat_allows(shown, &op) {
            return Err(Refusal::NotAllowed);
        }
        if let Op::PostMessage { channel_id, .. } = &op {
            // Their message ends what others see of this person typing; the next words show again.
            self.chat.typing_sent.remove(channel_id);
        }
        self.next_op += 1;
        let id = self.next_op;
        self.pending.push(Pending { id, op: op.clone(), at: now, acked_at: None, seq: None });
        self.recompute(now);
        Ok(Cmd::Perform { op: id, change: op })
    }

    /// Takes one update from the session. Returns what the session should do next.
    pub fn receive(&mut self, update: Update, now: DateTime<Utc>) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        match update {
            Update::Status(conn) => {
                if conn != Conn::Live {
                    self.chat.offline();
                    self.docs_offline();
                }
                let back = conn == Conn::Live && self.conn != Conn::Live;
                self.conn = conn;
                self.revision += 1;
                if back {
                    // Typed text kept while offline is saved now.
                    cmds.extend(self.tick_docs(now));
                }
            }
            Update::Snapshot(snap) => {
                self.replica = Some(*snap);
                self.chat.reloaded();
                self.settle();
                self.recompute(now);
                cmds.extend(self.follow_docs(now));
            }
            Update::Bundle(bundle) => {
                if let Some(replica) = &mut self.replica {
                    add_bundle(replica, *bundle);
                    self.recompute(now);
                    cmds.extend(self.follow_docs(now));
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
                let messages_changed = self.chat.on_event(&ev);
                match apply(replica, &ev) {
                    Applied::Done => {}
                    Applied::Ignored => {
                        if messages_changed {
                            self.revision += 1;
                        }
                        return cmds;
                    }
                    Applied::NeedsProject(project) => cmds.push(Cmd::FetchBundle(project)),
                    Applied::NeedsChannel(channel) => cmds.push(Cmd::FetchChannel(channel)),
                    Applied::NeedsResync | Applied::Malformed(_) => cmds.push(Cmd::Reload),
                }
                self.settle();
                self.recompute(now);
                if Self::about_docs(ev.event_kind()) || !self.docs.editing.is_empty() {
                    cmds.extend(self.follow_docs(now));
                }
            }
            Update::Done { op, result } => {
                let Some(i) = self.pending.iter().position(|p| p.id == op) else { return cmds };
                // A page's save answers to the page's editing, which keeps what was typed.
                let doc_save = self.is_doc_save(op);
                match &result {
                    Ok(seq) => {
                        self.pending[i].acked_at = Some(now);
                        self.pending[i].seq = *seq;
                        self.settle();
                    }
                    Err(e) => {
                        let p = self.pending.remove(i);
                        if !doc_save {
                            self.notices.push(refusal_notice(&p.op, e));
                        }
                    }
                }
                self.recompute(now);
                if doc_save {
                    cmds.extend(self.doc_saved(op, result.as_ref().map(|_| ()), now));
                }
            }
            Update::Answer { .. } => {}
            Update::Messages { channel, before, result } => {
                let Some(thread) = self.chat.threads.get_mut(&channel) else { return cmds };
                match (before, result) {
                    (None, Ok(page)) => thread.take_newest(page),
                    (Some(_), Ok(page)) => thread.take_older(page),
                    (_, Err(e)) => {
                        thread.loading = false;
                        thread.loading_older = false;
                        // A network failure drops the connection, and the page is asked for
                        // again once back; a refusal means the channel went (its event is on the
                        // way), and an answer not understood won't be understood next time.
                        thread.refused = !matches!(e, SdkError::Network(_) | SdkError::Tls(_));
                    }
                }
                self.revision += 1;
            }
            Update::Live(live) => {
                let me = self.replica.as_ref().map_or(Uuid::nil(), |r| r.me);
                if matches!(live, Live::DocLease { .. } | Live::DocFrame { .. }) {
                    cmds.extend(self.on_doc_live(&live, now));
                } else if self.chat.on_live(&live, me, now) {
                    self.revision += 1;
                }
            }
        }
        cmds
    }

    // --- Chat ---

    /// A channel's messages as shown: the ones here, with this person's on their way. None until
    /// the first page has come.
    pub fn messages(&self, channel: Uuid) -> Option<Vec<ShownMessage>> {
        let thread = self.chat.threads.get(&channel)?;
        if !thread.loaded && thread.messages.is_empty() {
            return None;
        }
        let me = self.replica.as_ref()?.me;
        let mut out: Vec<ShownMessage> =
            thread.messages.iter().map(|record| ShownMessage { record: record.clone(), sending: false }).collect();
        for p in &self.pending {
            let sending = p.acked_at.is_none();
            match &p.op {
                Op::PostMessage { id, channel_id, body } if *channel_id == channel => {
                    if !out.iter().any(|m| m.record.id == *id) {
                        let record = MessageRecord {
                            id: *id,
                            channel_id: channel,
                            seq: 0,
                            author_id: me,
                            body: body.trim().to_string(),
                            mentions: ob_shared::chat::mentioned_people(body),
                            created_at: p.at,
                            edited_at: None,
                            deleted_at: None,
                        };
                        out.push(ShownMessage { record, sending });
                    }
                }
                Op::EditMessage { id, channel_id, body } if *channel_id == channel => {
                    if let Some(m) = out.iter_mut().find(|m| m.record.id == *id && m.record.deleted_at.is_none()) {
                        m.record.body = body.trim().to_string();
                        m.record.mentions = ob_shared::chat::mentioned_people(body);
                        m.record.edited_at = Some(p.at);
                        m.sending |= sending;
                    }
                }
                Op::DeleteMessage { id, channel_id } if *channel_id == channel => {
                    if let Some(m) = out.iter_mut().find(|m| m.record.id == *id) {
                        m.record.body.clear();
                        m.record.mentions.clear();
                        m.record.deleted_at.get_or_insert(p.at);
                        m.sending |= sending;
                    }
                }
                _ => {}
            }
        }
        Some(out)
    }

    /// The thread of a channel, if any page of it was asked for.
    pub fn thread(&self, channel: Uuid) -> Option<&chat::Thread> {
        self.chat.threads.get(&channel)
    }

    /// Asks for a channel's newest messages, unless they are here or on their way.
    pub fn load_messages(&mut self, channel: Uuid) -> Option<Cmd> {
        if !self.shown.as_ref()?.channels.contains_key(&channel) {
            return None;
        }
        let known = self.replica.as_ref().is_some_and(|r| r.channels.contains_key(&channel));
        let live = self.conn == Conn::Live;
        let thread = self.chat.threads.entry(channel).or_default();
        if thread.loaded || thread.loading || thread.refused {
            return None;
        }
        if !known {
            // Being made by this person: nothing said yet, and the server doesn't have it yet.
            thread.loaded = true;
            self.revision += 1;
            return None;
        }
        if !live {
            return None;
        }
        thread.loading = true;
        self.revision += 1;
        Some(Cmd::FetchMessages { channel, before: None })
    }

    /// Asks for the page before the first message here.
    pub fn load_older(&mut self, channel: Uuid) -> Option<Cmd> {
        if self.conn != Conn::Live {
            return None;
        }
        let thread = self.chat.threads.get_mut(&channel)?;
        if !thread.loaded || thread.loading_older || !thread.has_older() {
            return None;
        }
        let before = thread.messages.first()?.seq;
        thread.loading_older = true;
        self.revision += 1;
        Some(Cmd::FetchMessages { channel, before: Some(before) })
    }

    /// Counts message events anywhere and reloads (see [`chat::Chat::message_events`]).
    pub fn message_events(&self) -> u64 {
        self.chat.message_events
    }

    /// Who is online now, of the people this person can see (not known while offline).
    pub fn is_online(&self, user: Uuid) -> bool {
        self.chat.online.contains(&user)
    }

    /// The people typing in a channel now, not this person.
    pub fn typing_in(&self, channel: Uuid, now: DateTime<Utc>) -> Vec<Uuid> {
        self.chat.typing_in(channel, now)
    }

    /// This person is typing in a channel: the frame that says so, at most every few seconds.
    pub fn typing(&mut self, channel: Uuid, now: DateTime<Utc>) -> Option<Cmd> {
        if self.conn != Conn::Live || !self.replica.as_ref()?.channels.contains_key(&channel) {
            return None;
        }
        let shown = self.shown.as_ref()?;
        if !chat::can_post(shown, channel) {
            return None;
        }
        if self.chat.typing_sent.get(&channel).is_some_and(|at| now - *at < TYPING_EVERY) {
            return None;
        }
        self.chat.typing_sent.insert(channel, now);
        Some(Cmd::Live(Live::Typing { channel_id: channel, user_id: shown.me }))
    }

    /// The checks for chat changes that need the messages, which the snapshot doesn't have.
    fn chat_allows(&self, shown: &Snapshot, op: &Op) -> bool {
        match op {
            Op::EditMessage { id, channel_id, .. } | Op::DeleteMessage { id, channel_id } => {
                chat::can_post(shown, *channel_id)
                    && self.messages(*channel_id).is_some_and(|ms| {
                        ms.iter().any(|m| {
                            m.record.id == *id
                                && m.record.author_id == shown.me
                                && m.record.deleted_at.is_none()
                                && m.record.seq > 0
                        })
                    })
            }
            _ => true,
        }
    }

    /// Time passes: accepted changes whose event never came are dropped (it may have been
    /// filtered away), typing that stopped goes, and pages move on (text sent, saved, leases
    /// ended). Returns what to send.
    pub fn tick(&mut self, now: DateTime<Utc>) -> Vec<Cmd> {
        let before = self.pending.len();
        self.pending.retain(|p| p.acked_at.is_none_or(|at| now - at < ACK_WAIT));
        if self.pending.len() != before {
            self.recompute(now);
        }
        // Typing that stopped.
        if self.chat.expire(now) {
            self.revision += 1;
        }
        self.tick_docs(now)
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
        if let Some(shown) = &self.shown {
            self.chat.keep_only(shown);
        }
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
        Op::Pin { .. } | Op::Unpin { .. } | Op::MovePin { .. } => {
            op.project(snap).is_some_and(|p| query::level(snap, p) >= Level::View)
        }
        Op::ArchiveProject { .. }
        | Op::UnarchiveProject { .. }
        | Op::UpdateProject { .. }
        | Op::DeleteProject { .. } => op.project(snap).is_some_and(|p| query::level(snap, p) >= Level::Manage),
        // The workspace's order, which guests don't share; an archived project keeps its place.
        Op::MoveProject { id, .. } => {
            me.is_some_and(|r| r != W::Guest)
                && snap.projects.get(id).is_some_and(|p| p.archived_at.is_none())
                && query::level(snap, *id) >= Level::View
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
        Op::PostMessage { channel_id, .. } => chat::can_post(snap, *channel_id),
        // Checked with the messages (see `Store::chat_allows`).
        Op::EditMessage { .. } | Op::DeleteMessage { .. } => true,
        Op::MarkRead { channel_id, .. } => snap.channels.contains_key(channel_id),
        Op::CreateChannel(c) => {
            chat::can_create_channel(snap)
                && matches!(c.kind, ob_shared::model::ChannelKind::Public | ob_shared::model::ChannelKind::Private)
                && (c.kind == ob_shared::model::ChannelKind::Private || c.members.is_empty())
                && c.members.iter().all(|u| active_person(snap, u))
        }
        Op::UpdateChannel { id, .. } => chat::can_edit_channel(snap, *id),
        Op::OpenDm { user, .. } => *user != snap.me && active_person(snap, user),
        Op::AddChannelMember { channel_id, user } => {
            chat::can_add_members(snap, *channel_id)
                && active_person(snap, user)
                && !chat::members(snap, *channel_id).contains(user)
        }
        Op::RemoveChannelMember { channel_id, user } => {
            chat::can_remove_member(snap, *channel_id, *user) && chat::members(snap, *channel_id).contains(user)
        }
        Op::CreateDoc(d) => !snap.docs.contains_key(&d.id) && pages::can_create(snap, d.project_id, d.parent_id),
        Op::RenameDoc { id, title } => pages::can_edit(snap, *id) && ob_shared::docs::doc_title(title).is_ok(),
        Op::MoveDoc { id, parent_id, .. } => {
            let Some(doc) = snap.docs.get(id) else { return false };
            pages::can_edit(snap, *id)
                && parent_id.is_none_or(|p| pages::parents_for(snap, doc).iter().any(|(_, d)| d.id == p))
        }
        Op::ArchiveDoc { id } | Op::SaveDoc { id, .. } | Op::RestoreRevision { id, .. } => pages::can_edit(snap, *id),
        Op::RestoreDoc { id } => snap
            .docs
            .get(id)
            .is_some_and(|d| d.archived_at.is_some() && pages::level_unarchived(snap, d) >= Level::Edit),
        _ => op.project(snap).is_some_and(|p| query::level(snap, p) >= Level::Edit),
    }
}

/// Someone this person can see who isn't deactivated.
fn active_person(snap: &Snapshot, user: &Uuid) -> bool {
    snap.people.get(user).is_some_and(|p| !p.deactivated)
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
