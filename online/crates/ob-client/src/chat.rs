//! Chat as the window shows it: channels in sidebar order, who is in them, who can post, unread
//! counts; and the messages of the channels the person has opened, page by page, kept current by
//! the server's events (they are not in the snapshot).
use std::collections::{BTreeSet, HashMap};

use chrono::{DateTime, Duration, Utc};
use ob_shared::access::{Level, can_post as rule_can_post};
use ob_shared::chat::{Mention, Named, scan};
use ob_shared::fold::fold;
use ob_shared::model::{ChannelKind, TaskStatus, WorkspaceRole};
use ob_shared::records::{ChannelRecord, DocRecord, MessageRecord, PersonRecord, Snapshot, TaskRecord};
use ob_shared::wire::{EventEnvelope, EventKind, Live};
use uuid::Uuid;

use crate::query;

/// Messages one page asks for.
pub const MESSAGE_PAGE: i64 = 50;
/// How long "is typing" shows after the last word that someone is.
pub const TYPING_SHOWS: Duration = Duration::seconds(6);
/// How often this client says it is typing, while it is.
pub const TYPING_EVERY: Duration = Duration::seconds(3);

// --- Channels ---

/// The sidebar's two lists: channels (public and private in the order they were made, then each
/// project's channel in project order, archived projects last) and direct messages (in the order
/// they were made).
pub fn sidebar(snap: &Snapshot) -> (Vec<&ChannelRecord>, Vec<&ChannelRecord>) {
    let mut made: Vec<&ChannelRecord> =
        snap.channels.values().filter(|c| matches!(c.kind, ChannelKind::Public | ChannelKind::Private)).collect();
    made.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    let (active, archived) = query::projects(snap);
    let mut named = made;
    for project in active.into_iter().chain(archived) {
        if let Some(c) = snap.channels.values().find(|c| c.project_id == Some(project.id)) {
            named.push(c);
        }
    }
    let mut dms: Vec<&ChannelRecord> = snap.channels.values().filter(|c| c.kind == ChannelKind::Dm).collect();
    dms.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    (named, dms)
}

/// The people in a private channel or direct message (none for the others: they follow roles
/// and project access).
pub fn members(snap: &Snapshot, channel: Uuid) -> Vec<Uuid> {
    snap.channel_members.iter().filter(|m| m.channel_id == channel).map(|m| m.user_id).collect()
}

/// The direct message between this person and `user`.
pub fn dm_with(snap: &Snapshot, user: Uuid) -> Option<&ChannelRecord> {
    snap.channels.values().filter(|c| c.kind == ChannelKind::Dm).find(|c| {
        let people = members(snap, c.id);
        people.len() == 2 && people.contains(&user) && people.contains(&snap.me)
    })
}

/// The other person in a direct message.
pub fn dm_other(snap: &Snapshot, channel: Uuid) -> Option<&PersonRecord> {
    let other = members(snap, channel).into_iter().find(|u| *u != snap.me)?;
    snap.people.get(&other)
}

/// What a channel is called: its name, or the other person's in a direct message.
pub fn title(snap: &Snapshot, channel: &ChannelRecord) -> String {
    match channel.kind {
        ChannelKind::Dm => dm_other(snap, channel.id).map_or_else(|| "Direct message".into(), |p| p.name.clone()),
        _ => channel.name.clone(),
    }
}

/// What kind of channel it is, in words, for its header.
pub fn kind_text(snap: &Snapshot, channel: &ChannelRecord) -> String {
    match channel.kind {
        ChannelKind::Public => "Public: every member (not guests) can read and join".into(),
        ChannelKind::Private => "Private: members only".into(),
        ChannelKind::Project => {
            let name = channel.project_id.and_then(|p| snap.projects.get(&p)).map_or("", |p| p.name.as_str());
            format!("Project channel: follows access to {name}")
        }
        ChannelKind::Dm => "Direct message".into(),
    }
}

fn project_archived(snap: &Snapshot, channel: &ChannelRecord) -> bool {
    channel.project_id.and_then(|p| snap.projects.get(&p)).is_some_and(|p| p.archived_at.is_some())
}

/// Posting, editing and deleting: in any channel one can see, but a project's channel is
/// read-only while the project is archived.
pub fn can_post(snap: &Snapshot, channel: Uuid) -> bool {
    snap.channels.get(&channel).is_some_and(|c| rule_can_post(true, c.kind, project_archived(snap, c)))
}

/// Making channels: not guests.
pub fn can_create_channel(snap: &Snapshot) -> bool {
    query::my_role(snap).is_some_and(ob_shared::access::can_create_channel)
}

/// Renaming and the topic: the maker, the owner and admins, for public and private channels.
pub fn can_edit_channel(snap: &Snapshot, channel: Uuid) -> bool {
    snap.channels.get(&channel).is_some_and(|c| {
        matches!(c.kind, ChannelKind::Public | ChannelKind::Private)
            && (c.created_by == Some(snap.me) || query::my_role(snap).is_some_and(WorkspaceRole::is_staff))
    })
}

/// Letting people into a private channel: anyone in it who isn't a guest.
pub fn can_add_members(snap: &Snapshot, channel: Uuid) -> bool {
    snap.channels.get(&channel).is_some_and(|c| c.kind == ChannelKind::Private)
        && query::my_role(snap).is_some_and(|r| r != WorkspaceRole::Guest)
}

/// Taking someone out: oneself (leaving), or anyone for the maker, the owner and admins.
pub fn can_remove_member(snap: &Snapshot, channel: Uuid, user: Uuid) -> bool {
    snap.channels.get(&channel).is_some_and(|c| {
        c.kind == ChannelKind::Private
            && (user == snap.me
                || c.created_by == Some(snap.me)
                || query::my_role(snap).is_some_and(WorkspaceRole::is_staff))
    })
}

/// The people who can be let into a private channel: active, not in it yet.
pub fn addable(snap: &Snapshot, channel: Uuid) -> Vec<&PersonRecord> {
    let inside = members(snap, channel);
    query::members(snap).into_iter().filter(|p| !p.deactivated && !inside.contains(&p.id)).collect()
}

/// The people one can start a direct message with: everyone one can see, active, but oneself.
pub fn dm_candidates(snap: &Snapshot) -> Vec<&PersonRecord> {
    query::members(snap).into_iter().filter(|p| !p.deactivated && p.id != snap.me).collect()
}

/// Who can read a channel, of the people this person can see.
pub fn readers<'a>(snap: &'a Snapshot, channel: &ChannelRecord) -> Vec<&'a PersonRecord> {
    let inside = members(snap, channel.id);
    query::members(snap)
        .into_iter()
        .filter(|p| !p.deactivated)
        .filter(|p| match channel.kind {
            ChannelKind::Public => p.role != WorkspaceRole::Guest,
            ChannelKind::Project => {
                channel.project_id.is_some_and(|project| query::level_of(snap, p.id, project) != Level::None)
            }
            ChannelKind::Private | ChannelKind::Dm => inside.contains(&p.id),
        })
        .collect()
}

/// The people the composer suggests after `@`: who can read the channel, not oneself.
pub fn mention_people<'a>(snap: &'a Snapshot, channel: &ChannelRecord) -> Vec<&'a PersonRecord> {
    readers(snap, channel).into_iter().filter(|p| p.id != snap.me).collect()
}

/// Unread messages and, of those, the ones that mention this person.
pub fn unread(snap: &Snapshot, channel: Uuid) -> (i64, usize) {
    snap.reads.get(&channel).map_or((0, 0), |r| (r.unread, r.mentions.len()))
}

// --- Messages ---

/// A message as the window shows it: from the server, or one of this person's on its way.
#[derive(Clone, Debug, PartialEq)]
pub struct ShownMessage {
    pub record: MessageRecord,
    /// Sent, not accepted yet.
    pub sending: bool,
}

/// One channel's messages that this client has: a run up to the newest, oldest first.
///
/// Pages and events meet without gaps or stale copies because the session reads the server's
/// frames and fetches pages in one loop: every event the store takes between asking for the
/// newest page and receiving it was written before the page was read, so the page has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Thread {
    pub messages: Vec<MessageRecord>,
    /// The newest page has come since the replica was last loaded. Until then the messages
    /// shown, if any, are from before and may have a gap.
    pub loaded: bool,
    pub loading: bool,
    pub loading_older: bool,
    /// The server refused the page (the channel went away): not asked again until the next
    /// reload or connection.
    pub refused: bool,
}

impl Thread {
    /// There are messages before the first one here (messages are never removed, only
    /// emptied, so the first has seq 1).
    pub fn has_older(&self) -> bool {
        self.messages.first().is_some_and(|m| m.seq > 1)
    }

    /// The newest page replaces what was here.
    pub fn take_newest(&mut self, mut page: Vec<MessageRecord>) {
        page.sort_by_key(|m| m.seq);
        self.messages = page;
        self.loaded = true;
        self.loading = false;
    }

    /// An older page joins the front if it reaches the first message here; one that doesn't
    /// (the thread was replaced while it was on its way) is dropped.
    pub fn take_older(&mut self, mut page: Vec<MessageRecord>) {
        self.loading_older = false;
        page.sort_by_key(|m| m.seq);
        let reaches = match (page.last(), self.messages.first()) {
            (Some(last), Some(first)) => last.seq + 1 >= first.seq,
            _ => false,
        };
        if reaches {
            self.merge(page);
        }
    }

    /// Takes in messages: a message changes only forward (edited later, then deleted), so an
    /// older copy never replaces a newer one.
    fn merge(&mut self, records: impl IntoIterator<Item = MessageRecord>) {
        for record in records {
            match self.messages.binary_search_by_key(&record.seq, |m| m.seq) {
                Ok(i) => {
                    if is_newer(&record, &self.messages[i]) {
                        self.messages[i] = record;
                    }
                }
                Err(i) => self.messages.insert(i, record),
            }
        }
    }

    /// A new message: the newest.
    fn created(&mut self, record: MessageRecord) {
        self.merge([record]);
    }

    /// An edited or deleted message, if it is here. One before the first here is left for its
    /// page, which will bring it as it is now; adding it would leave a gap.
    fn changed(&mut self, record: MessageRecord) -> bool {
        match self.messages.binary_search_by_key(&record.seq, |m| m.seq) {
            Ok(i) if is_newer(&record, &self.messages[i]) => {
                self.messages[i] = record;
                true
            }
            _ => false,
        }
    }
}

fn is_newer(a: &MessageRecord, b: &MessageRecord) -> bool {
    match (a.deleted_at.is_some(), b.deleted_at.is_some()) {
        (true, false) => true,
        (false, true) => false,
        _ => a.edited_at > b.edited_at,
    }
}

/// Someone typing in a channel, until a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Typing {
    pub channel: Uuid,
    pub user: Uuid,
    pub until: DateTime<Utc>,
}

/// What the store keeps of chat beside the replica.
#[derive(Clone, Debug, Default)]
pub struct Chat {
    pub threads: HashMap<Uuid, Thread>,
    pub online: BTreeSet<Uuid>,
    pub typing: Vec<Typing>,
    /// When this client last said it was typing, per channel.
    pub typing_sent: HashMap<Uuid, DateTime<Utc>>,
    /// Counts message events in any channel, open or not, and reloads: lists read from the
    /// server (a work item's "Mentioned in") are read again when it moves.
    pub message_events: u64,
}

impl Chat {
    /// Takes a message event into the thread it belongs to, if that thread is here. Returns
    /// whether anything shown changed.
    pub fn on_event(&mut self, ev: &EventEnvelope) -> bool {
        match ev.event_kind() {
            EventKind::MessageCreated | EventKind::MessageUpdated | EventKind::MessageDeleted => {
                self.message_events += 1;
                let Ok(m) = serde_json::from_value::<MessageRecord>(ev.data.clone()) else { return false };
                let mut changed = false;
                if ev.event_kind() == EventKind::MessageCreated {
                    // Their message is here: they stopped typing.
                    let before = self.typing.len();
                    self.typing.retain(|t| !(t.channel == m.channel_id && t.user == m.author_id));
                    changed = before != self.typing.len();
                }
                if let Some(thread) = self.threads.get_mut(&m.channel_id) {
                    if ev.event_kind() == EventKind::MessageCreated {
                        thread.created(m);
                        changed = true;
                    } else {
                        changed |= thread.changed(m);
                    }
                }
                changed
            }
            _ => false,
        }
    }

    /// Forgets the messages of channels the person can no longer see.
    pub fn keep_only(&mut self, snap: &Snapshot) {
        self.threads.retain(|c, _| snap.channels.contains_key(c));
        self.typing.retain(|t| snap.channels.contains_key(&t.channel));
    }

    /// The replica was loaded again, so events may have been missed: threads keep their messages
    /// for the moment and ask for their newest page again.
    pub fn reloaded(&mut self) {
        self.message_events += 1;
        for thread in self.threads.values_mut() {
            thread.loaded = false;
            thread.loading = false;
            thread.loading_older = false;
            thread.refused = false;
        }
    }

    /// The connection is not live: who is online and typing is not known, and pages on their way
    /// are lost.
    pub fn offline(&mut self) {
        self.online.clear();
        self.typing.clear();
        self.typing_sent.clear();
        for thread in self.threads.values_mut() {
            thread.loading = false;
            thread.loading_older = false;
            thread.refused = false;
        }
    }

    /// Takes a live frame. Returns whether anything shown changed.
    pub fn on_live(&mut self, live: &Live, me: Uuid, now: DateTime<Utc>) -> bool {
        match live {
            Live::Online { users } => {
                let online: BTreeSet<Uuid> = users.iter().copied().collect();
                let changed = online != self.online;
                self.online = online;
                changed
            }
            Live::Presence { user_id, online: true } => self.online.insert(*user_id),
            Live::Presence { user_id, online: false } => {
                let before = self.typing.len();
                self.typing.retain(|t| t.user != *user_id);
                self.online.remove(user_id) || before != self.typing.len()
            }
            Live::Typing { channel_id, user_id } => {
                if *user_id == me {
                    return false;
                }
                let until = now + TYPING_SHOWS;
                match self.typing.iter_mut().find(|t| t.channel == *channel_id && t.user == *user_id) {
                    Some(t) => t.until = until,
                    None => self.typing.push(Typing { channel: *channel_id, user: *user_id, until }),
                }
                true
            }
            // Pages' leases and text are the pages' state (`docs.rs`).
            Live::DocEdit { .. } | Live::DocLease { .. } | Live::DocFrame { .. } | Live::Unknown => false,
        }
    }

    /// Forgets typing that stopped. Returns whether any did.
    pub fn expire(&mut self, now: DateTime<Utc>) -> bool {
        let before = self.typing.len();
        self.typing.retain(|t| t.until > now);
        before != self.typing.len()
    }

    pub fn typing_in(&self, channel: Uuid, now: DateTime<Utc>) -> Vec<Uuid> {
        self.typing.iter().filter(|t| t.channel == channel && t.until > now).map(|t| t.user).collect()
    }
}

/// The names of the people typing, as a line: "Lina is typing…", "Lina and Omar are typing…",
/// "Several people are typing…".
pub fn typing_line(snap: &Snapshot, people: &[Uuid]) -> Option<String> {
    let names: Vec<&str> = people.iter().filter_map(|u| snap.people.get(u)).map(|p| p.name.as_str()).collect();
    match names.as_slice() {
        [] => None,
        [one] => Some(format!("{one} is typing…")),
        [a, b] => Some(format!("{a} and {b} are typing…")),
        _ => Some("Several people are typing…".into()),
    }
}

/// Where the "New" line goes: above the first message after `mark` by someone else.
pub fn first_new(messages: &[ShownMessage], mark: i64, me: Uuid) -> Option<Uuid> {
    messages.iter().find(|m| m.record.seq > mark && m.record.author_id != me).map(|m| m.record.id)
}

// --- Mentions ---

/// How many people, work items and pages `@` offers at most.
pub const SUGGEST_PEOPLE: usize = 4;
pub const SUGGEST_TASKS: usize = 4;
pub const SUGGEST_PAGES: usize = 3;

/// Something `@` offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suggestion {
    Person(Uuid),
    Task(Uuid),
    Doc(Uuid),
}

/// What `@query` offers, as the prototype's picker does: people from `pool` whose name or email
/// has it, then work items this person can see (not archived) whose id or title has it, those of
/// `near` first and open ones before done ones, then pages they can see (not archived) whose title
/// has it, those of `near` first.
pub fn suggestions(snap: &Snapshot, pool: &[&PersonRecord], near: Option<Uuid>, query: &str) -> Vec<Suggestion> {
    let q = fold(query.trim());
    let mut out: Vec<Suggestion> = pool
        .iter()
        .filter(|p| fold(&format!("{} {}", p.name, p.email)).contains(&q))
        .take(SUGGEST_PEOPLE)
        .map(|p| Suggestion::Person(p.id))
        .collect();
    let done = |t: &TaskRecord| query::status(snap, t) == TaskStatus::Done;
    let mut tasks: Vec<&TaskRecord> = snap
        .tasks
        .values()
        .filter(|t| t.archived_at.is_none() && t.number > 0 && snap.projects.contains_key(&t.project_id))
        .filter(|t| q.is_empty() || fold(&format!("{} {}", query::task_ref(snap, t), t.title)).contains(&q))
        .collect();
    tasks.sort_by(|a, b| {
        let near_a = Some(a.project_id) == near;
        let near_b = Some(b.project_id) == near;
        near_b.cmp(&near_a).then(done(a).cmp(&done(b))).then(b.updated_at.cmp(&a.updated_at)).then(a.id.cmp(&b.id))
    });
    out.extend(tasks.into_iter().take(SUGGEST_TASKS).map(|t| Suggestion::Task(t.id)));
    let mut pages: Vec<&DocRecord> = snap
        .docs
        .values()
        .filter(|d| d.archived_at.is_none() && crate::docs::level(snap, d) > Level::None)
        .filter(|d| q.is_empty() || fold(&d.title).contains(&q))
        .collect();
    pages.sort_by(|a, b| {
        let near_a = a.project_id.is_some() && a.project_id == near;
        let near_b = b.project_id.is_some() && b.project_id == near;
        near_b.cmp(&near_a).then(b.updated_at.cmp(&a.updated_at)).then(a.id.cmp(&b.id))
    });
    out.extend(pages.into_iter().take(SUGGEST_PAGES).map(|d| Suggestion::Doc(d.id)));
    out
}

/// What picking a suggestion writes, and for a person, the name it stands for.
pub fn insertion(snap: &Snapshot, s: Suggestion) -> Option<(String, Option<Named>)> {
    match s {
        Suggestion::Person(id) => {
            let n = Named::person(id, &snap.people.get(&id)?.name);
            Some((n.shown.clone(), Some(n)))
        }
        Suggestion::Task(id) => Some((format!("@{}", query::task_ref(snap, snap.tasks.get(&id)?)), None)),
        Suggestion::Doc(id) => {
            let n = Named::page(id, &snap.docs.get(&id)?.title);
            Some((n.shown.clone(), Some(n)))
        }
    }
}

/// The people `@` suggests in a work item's notes: everyone who can see its project, oneself too
/// (as the prototype's notes picker does).
pub fn note_people(snap: &Snapshot, project: Uuid) -> Vec<&PersonRecord> {
    query::members(snap)
        .into_iter()
        .filter(|p| !p.deactivated && query::level_of(snap, p.id, project) != Level::None)
        .collect()
}

/// The work item `KEY-N` names, if this person can see it.
pub fn task_by_ref<'a>(snap: &'a Snapshot, key: &str, number: i64) -> Option<&'a TaskRecord> {
    let project = snap.projects.values().find(|p| p.key == key)?;
    snap.tasks.values().find(|t| t.project_id == project.id && t.number == number)
}

/// The work items whose notes mention `task` (not archived, of projects this person can see):
/// part of its "Mentioned in" list.
pub fn mentioned_in_notes<'a>(snap: &'a Snapshot, task: &TaskRecord) -> Vec<&'a TaskRecord> {
    let Some(project) = snap.projects.get(&task.project_id) else { return vec![] };
    let mut out: Vec<&TaskRecord> = snap
        .tasks
        .values()
        .filter(|t| t.id != task.id && t.archived_at.is_none() && snap.projects.contains_key(&t.project_id))
        .filter(|t| {
            scan(&t.notes).iter().any(|f| {
                matches!(&f.mention, Mention::Task { key, number } if *key == project.key && *number == task.number)
            })
        })
        .collect();
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
    out
}
