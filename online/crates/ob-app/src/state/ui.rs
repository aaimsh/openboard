//! The window's state: the client store, where the window is, what is open over it, the
//! board filters and the toasts. No GPUI here, so its rules are tested as plain functions; the
//! views hold it in an entity and re-render when it changes.
use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ob_client::calls::{
    AUDIT_PAGE, AuditRow, Call, CallId, ImportMode, MadeLink, SessionRow, import_text, invite_link, reset_link,
};
use ob_client::docs::Settle;
use ob_client::ops::{NewDoc, Op};
use ob_client::query::Filter;
use ob_client::store::{Cmd, Notice, OpId, Store, Update, error_text};
use ob_sdk::SdkError;
use ob_shared::model::Visibility;
use ob_shared::records::{MessageRecord, ProjectRecord, RevisionRecord, Theme};
use ob_shared::wire::ImportSummary;
use serde::de::DeserializeOwned;
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

use super::nav::{Tab, View};
use super::overlay::{Overlay, Overlays};
use super::settings::{Launch, Settings};

/// How long a toast stays.
pub const TOAST_FOR: Duration = Duration::seconds(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub at: DateTime<Utc>,
}

/// The audit log as read so far, newest first.
#[derive(Debug, Default)]
pub struct AuditLog {
    pub rows: Vec<AuditRow>,
    pub loading: bool,
    /// Older rows may exist.
    pub more: bool,
}

#[derive(Default)]
pub struct Ui {
    pub store: Store,
    cmds: Option<UnboundedSender<Cmd>>,
    view: View,
    pub overlays: Overlays,
    filters: HashMap<Uuid, Filter>,
    toasts: Vec<Toast>,
    next_toast: u64,
    /// Today in the person's time zone (Home's "overdue" and "this week").
    pub today: Option<NaiveDate>,
    /// The server's address, for the invite and reset links made here.
    pub server: String,
    calls: HashMap<CallId, Call>,
    next_call: CallId,
    pub audit: AuditLog,
    /// The person's sessions, once read.
    pub sessions: Option<Vec<SessionRow>>,
    /// Why the invite dialog's link wasn't made.
    pub invite_error: Option<String>,
    /// Why the password wasn't changed.
    pub password_error: Option<String>,
    /// Counts password changes, so the Account screen clears its fields after one.
    pub password_changes: u64,
    /// The open channel's read mark when it was opened, or when this person last posted in it:
    /// the messages by others after it show under a "New" line.
    pub new_since: Option<(Uuid, i64)>,
    /// The window is not the active one: what it shows doesn't count as read.
    pub inactive: bool,
    /// A direct message started here and not confirmed yet: the person it is with, and the id
    /// made for it. The server may answer with one that already existed (the other person started
    /// one at the same moment); the window then moves to that one.
    opening_dm: Option<(Uuid, Uuid)>,
    /// The palette's message search: the words asked for, and the messages found for them.
    pub message_search: Option<(String, Vec<MessageRecord>)>,
    /// The open work item's "Mentioned in" messages.
    task_mentions: Option<Mentions>,
    /// The page in view's "Mentioned in" messages.
    doc_mentions: Option<Mentions>,
    /// The page in view is shown to read, though the person could edit it: they picked View.
    pub doc_reading: bool,
    /// A page made here a moment ago: its title is selected for typing when it opens.
    pub new_page: Option<Uuid>,
    /// The open History's revisions.
    revisions: Option<Revisions>,
    /// A revision being restored: the change's id, and the page.
    restoring: Option<(OpId, Uuid)>,
    /// Page conflicts waiting for the person to pick.
    conflicts: Vec<Conflict>,
    /// How the app looks and works on this computer (Settings, the Display options).
    pub settings: Settings,
    /// Where the settings are kept; `None` keeps nothing (tests).
    settings_dir: Option<PathBuf>,
    /// The workspace has arrived once, and the view to open at launch was picked.
    launched: bool,
    /// The time, when a test fixes it (the done window counts back from it).
    pub now: Option<DateTime<Utc>>,
    /// The theme editor's draft, shown on the window while it is open.
    pub theme_preview: Option<(Uuid, Theme)>,
    /// The export file being imported (the Import sheet), until it is done or put away.
    pub import: Option<Import>,
}

/// An export file being imported: what the person picked, and where the import is.
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    /// The file's name, as picked.
    pub name: String,
    pub file: serde_json::Value,
    /// Who sees the projects it makes.
    pub visibility: Visibility,
    pub step: ImportStep,
    /// Why the server refused it.
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportStep {
    /// Merge or Replace All.
    Choose,
    /// Replace All, asked again: it deletes every project in the workspace.
    ConfirmReplace,
    /// On its way to the server.
    Sending,
    /// What came in, in words.
    Done(String),
}

/// A page save that conflicted: both texts, until the person settles it.
#[derive(Debug)]
struct Conflict {
    doc: Uuid,
    mine: String,
    theirs: String,
    theirs_version: i64,
}

/// The messages that mention a work item or a page, read from the server while it is open (the
/// window keeps only the messages of channels it opened), and read again when messages change.
#[derive(Debug)]
struct Mentions {
    id: Uuid,
    /// None until the first answer.
    messages: Option<Vec<MessageRecord>>,
    /// The store's message event count when last asked.
    asked_at: u64,
    asking: bool,
}

impl Mentions {
    fn new(id: Uuid) -> Self {
        Self { id, messages: None, asked_at: 0, asking: false }
    }
}

/// A page's revisions, read from the server while its History is open, and again when the page
/// gets a new version.
#[derive(Debug)]
struct Revisions {
    doc: Uuid,
    /// None until the first answer.
    list: Option<Vec<RevisionRecord>>,
    /// The page's version when last asked.
    asked_at: i64,
    asking: bool,
}

impl Ui {
    pub fn new() -> Self {
        Self::default()
    }

    /// A window with this computer's settings, kept in `dir`.
    pub fn with_settings(settings: Settings, dir: Option<PathBuf>) -> Self {
        Self { settings, settings_dir: dir, ..Self::default() }
    }

    /// Changes the settings and keeps them on this computer.
    pub fn set_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        change(&mut self.settings);
        if self.settings != before
            && let Some(dir) = &self.settings_dir
        {
            let _ = self.settings.save_to(dir);
        }
    }

    /// A project's theme as the window shows it: the editor's draft while it is open.
    pub fn theme_of(&self, p: &ProjectRecord) -> Theme {
        match &self.theme_preview {
            Some((id, theme)) if *id == p.id => theme.clone(),
            _ => p.theme.clone(),
        }
    }

    /// The project whose theme tints the window: the one in view, on its tabs or one of its pages.
    pub fn tinting_project(&self) -> Option<&ProjectRecord> {
        let snap = self.store.shown()?;
        let id = match self.view() {
            View::Project { id, .. } => id,
            View::Doc(doc) => snap.docs.get(&doc)?.project_id?,
            _ => return None,
        };
        snap.projects.get(&id)
    }

    /// Now, or the time a test fixed.
    pub fn now(&self) -> DateTime<Utc> {
        self.now.unwrap_or_else(Utc::now)
    }

    /// The first time the workspace arrives: the last viewed project, if the person asked for it
    /// at launch and can still see it.
    fn open_at_launch(&mut self, now: DateTime<Utc>) {
        if self.launched {
            return;
        }
        let Some(snap) = self.store.shown() else { return };
        self.launched = true;
        let last = self.settings.last_project.filter(|p| {
            snap.projects.get(p).is_some_and(|x| x.archived_at.is_none())
                && ob_client::query::level(snap, *p) > ob_shared::access::Level::None
        });
        if self.settings.launch == Launch::LastProject
            && self.view == View::Home
            && let Some(id) = last
        {
            self.go_at(View::Project { id, tab: Tab::Board }, now);
        }
    }

    /// Where the store's commands go (the live session, or a test's channel).
    pub fn attach(&mut self, cmds: UnboundedSender<Cmd>) {
        self.cmds = Some(cmds);
    }

    fn send(&self, cmd: Cmd) {
        if let Some(tx) = &self.cmds {
            let _ = tx.send(cmd);
        }
    }

    pub fn receive(&mut self, update: Update, now: DateTime<Utc>) {
        if let Update::Answer { id, result } = update {
            self.answer(id, result, now);
            return;
        }
        if let Update::Done { op, result } = &update
            && let Some((restoring, doc)) = self.restoring
            && restoring == *op
        {
            self.restoring = None;
            if result.is_ok() {
                self.toast(
                    "Restored as a new version. Nothing is lost: the current text stays in history.".into(),
                    now,
                );
                self.ask_revisions(doc);
            }
        }
        for cmd in self.store.receive(update, now) {
            self.send(cmd);
        }
        self.open_at_launch(now);
        self.take_notices(now);
        self.follow_chat(now);
        self.follow_mentions();
        self.follow_doc(now);
        self.follow_revisions();
    }

    /// What the store has to tell the person: refusals as toasts, conflicts and unsaved text in a
    /// dialog, and the end of a lease on the page in view as a toast.
    fn take_notices(&mut self, now: DateTime<Utc>) {
        for notice in self.store.take_notices() {
            match notice {
                Notice::Refused { message } => self.toast(message, now),
                Notice::NotesConflict { task, mine, theirs, theirs_version } => {
                    self.overlays.open(Overlay::NotesConflict { task, mine, theirs, theirs_version })
                }
                Notice::DocConflict { doc, mine, theirs, theirs_version, by } => {
                    self.conflicts.retain(|c| c.doc != doc);
                    self.conflicts.push(Conflict { doc, mine: mine.clone(), theirs: theirs.clone(), theirs_version });
                    self.overlays.open(Overlay::DocConflict { doc, mine, theirs, theirs_version, by })
                }
                Notice::DocUnsaved { doc, mine, why } => self.overlays.open(Overlay::DocUnsaved { doc, mine, why }),
                Notice::LeaseEnded { doc, mine } if self.view() == View::Doc(doc) => {
                    let text = if mine {
                        "You stopped typing for 30 s, so your edit lease was released."
                    } else {
                        "The edit lease expired. You can edit this page now."
                    };
                    self.toast(text.into(), now);
                }
                Notice::LeaseEnded { .. } => {}
            }
        }
    }

    // --- Pages ---

    /// The page in view is edited unless the person picked View: editing starts when it opens,
    /// and again once someone else stops editing it.
    fn follow_doc(&mut self, now: DateTime<Utc>) {
        let View::Doc(doc) = self.view() else { return };
        if self.doc_reading || self.store.doc_editing(doc).is_some() {
            return;
        }
        // Refused while someone else is editing or the person may only read; tried again later.
        self.store.start_editing(doc, now);
    }

    /// The person typed in the page they are editing: the editor's whole text, as stored.
    pub fn type_doc(&mut self, doc: Uuid, text: String, now: DateTime<Utc>) {
        for cmd in self.store.type_doc(doc, text, now) {
            self.send(cmd);
        }
    }

    /// Shows the page in view to read (`true`: what was typed is saved, and the page let go) or
    /// to edit.
    pub fn read_doc(&mut self, reading: bool, now: DateTime<Utc>) {
        let View::Doc(doc) = self.view() else { return };
        self.doc_reading = reading;
        if reading {
            for cmd in self.store.stop_editing(doc, now) {
                self.send(cmd);
            }
        } else {
            self.follow_doc(now);
        }
    }

    /// Archives a page, with the pages under it. What was typed in it is saved first: changes go
    /// out in order, so the save lands before the page turns read-only.
    pub fn archive_doc(&mut self, doc: Uuid, now: DateTime<Utc>) -> bool {
        for cmd in self.store.stop_editing(doc, now) {
            self.send(cmd);
        }
        self.change(Op::ArchiveDoc { id: doc }, now)
    }

    /// Restores an archived page; the page in view can be edited again at once.
    pub fn restore_doc(&mut self, doc: Uuid, now: DateTime<Utc>) -> bool {
        let restored = self.change(Op::RestoreDoc { id: doc }, now);
        self.follow_doc(now);
        restored
    }

    /// Makes an "Untitled" page at the top of the workspace (`project` none) or a project, and
    /// opens it to edit, its title selected. Returns whether it was made.
    pub fn new_page(&mut self, project: Option<Uuid>, now: DateTime<Utc>) -> bool {
        let id = Uuid::new_v4();
        let page =
            NewDoc { id, project_id: project, parent_id: None, title: "Untitled".into(), content: String::new() };
        if !self.change(Op::CreateDoc(page), now) {
            return false;
        }
        self.new_page = Some(id);
        self.go_at(View::Doc(id), now);
        true
    }

    /// Settles the conflict the window shows: their text stays, or both are kept, theirs first.
    pub fn settle_conflict(&mut self, how: Settle, now: DateTime<Utc>) {
        let Some(Overlay::DocConflict { doc, mine, theirs, theirs_version, .. }) = self.overlays.current().cloned()
        else {
            return;
        };
        self.overlays.close();
        self.conflicts.retain(|c| c.doc != doc);
        for cmd in self.store.settle_conflict(doc, how, &mine, &theirs, theirs_version, now) {
            self.send(cmd);
        }
    }

    /// A conflict whose dialog went without an answer (closed, or another dialog took its place)
    /// keeps both texts: nothing typed is dropped.
    fn follow_conflicts(&mut self, now: DateTime<Utc>) {
        let open = match self.overlays.current() {
            Some(Overlay::DocConflict { doc, .. }) => Some(*doc),
            _ => None,
        };
        let (waiting, unanswered): (Vec<Conflict>, Vec<Conflict>) =
            std::mem::take(&mut self.conflicts).into_iter().partition(|c| Some(c.doc) == open);
        self.conflicts = waiting;
        for c in unanswered {
            for cmd in self.store.settle_conflict(c.doc, Settle::Both, &c.mine, &c.theirs, c.theirs_version, now) {
                self.send(cmd);
            }
        }
    }

    /// The seconds left on someone else's lease of the page in view, for its banner's countdown.
    pub fn countdown(&self, now: DateTime<Utc>) -> Option<i64> {
        let View::Doc(doc) = self.view() else { return None };
        let snap = self.store.shown()?;
        let lease = snap.leases.get(&doc).filter(|l| l.until > now && l.user_id != snap.me)?;
        Some((lease.until - now).num_seconds())
    }

    /// Opens a page's History and reads its revisions.
    pub fn open_history(&mut self, doc: Uuid) {
        self.overlays.open(Overlay::History(doc));
        self.revisions = Some(Revisions { doc, list: None, asked_at: 0, asking: false });
        self.ask_revisions(doc);
    }

    /// The revisions of the page whose History is open, once read; newest first.
    pub fn revisions(&self, doc: Uuid) -> Option<&[RevisionRecord]> {
        self.revisions.as_ref().filter(|r| r.doc == doc)?.list.as_deref()
    }

    fn ask_revisions(&mut self, doc: Uuid) {
        let version = self.store.shown().and_then(|s| s.docs.get(&doc)).map_or(0, |d| d.version);
        let Some(r) = self.revisions.as_mut().filter(|r| r.doc == doc) else { return };
        r.asked_at = version;
        // A page made here and not on the server yet has only its first revision, not readable yet.
        if !self.store.replica().is_some_and(|s| s.docs.contains_key(&doc)) {
            r.list.get_or_insert_with(Vec::new);
            return;
        }
        r.asking = true;
        self.call(Call::DocRevisions { doc });
    }

    /// Keeps the open History current: forgotten once it closes, read again when the page has a
    /// new version (after the answer on its way, if one is).
    fn follow_revisions(&mut self) {
        let Some(r) = &self.revisions else { return };
        let doc = r.doc;
        if self.overlays.current() != Some(&Overlay::History(doc)) {
            self.revisions = None;
            return;
        }
        let version = self.store.shown().and_then(|s| s.docs.get(&doc)).map_or(0, |d| d.version);
        if !r.asking && r.asked_at != version {
            self.ask_revisions(doc);
        }
    }

    /// Saves an earlier revision's text as the page's new version. The toast says so once the
    /// server took it; a refusal says why instead.
    pub fn restore_revision(&mut self, doc: Uuid, revision: Uuid, now: DateTime<Utc>) {
        let Some(content) =
            self.revisions(doc).and_then(|l| l.iter().find(|r| r.id == revision)).map(|r| r.content.clone())
        else {
            return;
        };
        let Some(base_version) = self.store.shown().and_then(|s| s.docs.get(&doc)).map(|d| d.version) else { return };
        match self.store.begin(Op::RestoreRevision { id: doc, revision, base_version, content }, now) {
            Ok(cmd) => {
                if let Cmd::Perform { op, .. } = &cmd {
                    self.restoring = Some((*op, doc));
                }
                self.send(cmd);
            }
            Err(refusal) => self.toast(refusal.message().to_string(), now),
        }
    }

    /// Reads which messages mention the page in view; while it stays in view they are read again
    /// whenever messages change.
    fn read_doc_mentions(&mut self, doc: Uuid) {
        self.doc_mentions = Some(Mentions::new(doc));
        self.ask_doc_mentions();
    }

    /// The messages that mention `doc`, once read; newest first.
    pub fn doc_mentions(&self, doc: Uuid) -> Option<&[MessageRecord]> {
        self.doc_mentions.as_ref().filter(|m| m.id == doc)?.messages.as_deref()
    }

    fn ask_doc_mentions(&mut self) {
        let events = self.store.message_events();
        let on_server = |ui: &Self, doc: Uuid| ui.store.replica().is_some_and(|s| s.docs.contains_key(&doc));
        let Some(doc) = self.doc_mentions.as_ref().map(|m| m.id) else { return };
        let here = on_server(self, doc);
        let Some(m) = &mut self.doc_mentions else { return };
        m.asked_at = events;
        // A page made here and not on the server yet: nothing can mention it.
        if !here {
            m.messages.get_or_insert_with(Vec::new);
            return;
        }
        m.asking = true;
        self.call(Call::DocMentions { doc });
    }

    /// After anything changed: a direct message being opened is shown once it is there, the open
    /// channel's messages are asked for when they aren't here (opened, reconnected, reloaded), and
    /// what it shows is read.
    fn follow_chat(&mut self, now: DateTime<Utc>) {
        if let Some((user, made)) = self.opening_dm
            && let Some(shown) = self.store.shown()
        {
            let dm = ob_client::chat::dm_with(shown, user).map(|c| c.id);
            let confirmed = self.store.replica().is_some_and(|r| r.channels.contains_key(&made));
            let here = self.view == View::Channel(made);
            match dm {
                Some(dm) if dm != made => {
                    self.opening_dm = None;
                    if here {
                        self.go(View::Channel(dm));
                        return;
                    }
                }
                Some(_) if confirmed => self.opening_dm = None,
                Some(_) => {}
                // Refused (the toast says why): back Home rather than "Not found".
                None => {
                    self.opening_dm = None;
                    if here {
                        self.go(View::Home);
                        return;
                    }
                }
            }
        }
        if let View::Channel(channel) = self.view() {
            if let Some(cmd) = self.store.load_messages(channel) {
                self.send(cmd);
            }
            self.mark_read(now);
        }
    }

    /// Reads the open channel up to its newest message, when the person can see it: the window is
    /// active and nothing is open over it.
    pub fn mark_read(&mut self, now: DateTime<Utc>) {
        let View::Channel(channel) = self.view() else { return };
        if self.inactive || self.overlays.current().is_some() || !self.store.writable() {
            return;
        }
        let Some(read) = self.store.shown().and_then(|s| s.reads.get(&channel)) else { return };
        let Some(thread) = self.store.thread(channel).filter(|t| t.loaded) else { return };
        let newest = thread.messages.last().map_or(0, |m| m.seq);
        if newest > read.last_read_seq
            && let Ok(cmd) = self.store.begin(Op::MarkRead { channel_id: channel, seq: newest }, now)
        {
            self.send(cmd);
        }
    }

    /// Opens a channel: its messages are asked for, and the ones after the read mark show as new.
    fn open_channel(&mut self, channel: Uuid, now: DateTime<Utc>) {
        let mark = self.store.shown().and_then(|s| s.reads.get(&channel)).map_or(0, |r| r.last_read_seq);
        self.new_since = Some((channel, mark));
        self.follow_chat(now);
    }

    /// Opens the direct message with `user`, starting it if there is none.
    pub fn open_dm(&mut self, user: Uuid, now: DateTime<Utc>) {
        let existing = self.store.shown().and_then(|s| ob_client::chat::dm_with(s, user)).map(|c| c.id);
        match existing {
            Some(dm) => self.go(View::Channel(dm)),
            None => {
                let id = Uuid::new_v4();
                if self.change(Op::OpenDm { id, user }, now) {
                    self.opening_dm = Some((user, id));
                    self.go(View::Channel(id));
                }
            }
        }
    }

    /// Sends a message to the open channel, as the server stores it (trailing space trimmed).
    /// One it would refuse (too long) is refused here, so the composer keeps it. Returns whether
    /// it was sent.
    pub fn post(&mut self, channel: Uuid, body: String, now: DateTime<Utc>) -> bool {
        let body = match ob_shared::chat::message_body(&body) {
            Ok(body) => body,
            Err(e) => {
                self.toast(e.message, now);
                return false;
            }
        };
        let sent = self.change(Op::PostMessage { id: Uuid::new_v4(), channel_id: channel, body }, now);
        if sent {
            // What others write after this is new.
            let newest = self.store.thread(channel).and_then(|t| t.messages.last()).map_or(0, |m| m.seq);
            self.new_since = Some((channel, newest));
        }
        sent
    }

    /// This person is typing in `channel`: the others are told, every few seconds.
    pub fn typing(&mut self, channel: Uuid, now: DateTime<Utc>) {
        if let Some(cmd) = self.store.typing(channel, now) {
            self.send(cmd);
        }
    }

    /// Asks for the messages before the first one shown.
    pub fn load_older(&mut self, channel: Uuid) {
        if let Some(cmd) = self.store.load_older(channel) {
            self.send(cmd);
        }
    }

    /// Reads which messages mention `task`, for its sheet; while the sheet stays open they are
    /// read again whenever messages change.
    pub fn read_task_mentions(&mut self, task: Uuid) {
        self.task_mentions = Some(Mentions::new(task));
        self.ask_task_mentions();
    }

    /// The messages that mention `task`, once read; newest first.
    pub fn task_mentions(&self, task: Uuid) -> Option<&[MessageRecord]> {
        self.task_mentions.as_ref().filter(|m| m.id == task)?.messages.as_deref()
    }

    fn ask_task_mentions(&mut self) {
        let events = self.store.message_events();
        let Some(m) = &mut self.task_mentions else { return };
        m.asked_at = events;
        let task = m.id;
        // A work item made here and not on the server yet: nothing can mention it.
        let on_server = self.store.shown().and_then(|s| s.tasks.get(&task)).is_some_and(|t| t.number > 0);
        if !on_server {
            m.messages.get_or_insert_with(Vec::new);
            return;
        }
        m.asking = true;
        self.call(Call::TaskMentions { task });
    }

    /// Keeps the open sheet's mentions current: forgotten once the sheet closes, read again when
    /// messages changed since they were asked for (after the answer on its way, if one is).
    fn follow_mentions(&mut self) {
        if let Some(m) = &self.task_mentions {
            if self.overlays.current() != Some(&Overlay::Task(m.id)) {
                self.task_mentions = None;
            } else if !m.asking && m.asked_at != self.store.message_events() {
                self.ask_task_mentions();
            }
        }
        if let Some(m) = &self.doc_mentions {
            if self.view() != View::Doc(m.id) {
                self.doc_mentions = None;
            } else if !m.asking && m.asked_at != self.store.message_events() {
                self.ask_doc_mentions();
            }
        }
    }

    /// Searches messages for the command bar, unless the same words were asked for last.
    pub fn search_messages(&mut self, q: &str) {
        let q = q.trim().to_string();
        if q.chars().count() < 2 {
            self.message_search = None;
            return;
        }
        if self.message_search.as_ref().is_some_and(|(asked, _)| *asked == q) {
            return;
        }
        self.message_search = Some((q.clone(), Vec::new()));
        self.call(Call::Search { q });
    }

    /// Makes a change: shown at once and sent, or refused here with a toast. Returns whether it
    /// was sent.
    pub fn change(&mut self, op: Op, now: DateTime<Utc>) -> bool {
        match self.store.begin(op, now) {
            Ok(cmd) => {
                self.send(cmd);
                true
            }
            Err(refusal) => {
                self.toast(refusal.message().to_string(), now);
                false
            }
        }
    }

    /// The view to show, resolved against what the person can see.
    pub fn view(&self) -> View {
        match self.store.shown() {
            Some(s) => self.view.resolve(s),
            None => self.view,
        }
    }

    /// Goes to `view`, closing whatever was open over the window. The audit log and the
    /// sessions are read again each time their screen opens.
    pub fn go(&mut self, view: View) {
        self.go_at(view, Utc::now());
    }

    /// [`Ui::go`] at a given time.
    pub fn go_at(&mut self, view: View, now: DateTime<Utc>) {
        let before = self.view();
        self.view = view;
        self.overlays.close();
        if let View::Project { id, .. } = self.view() {
            self.set_settings(|s| s.last_project = Some(id));
        }
        if before != self.view() {
            // Leaving a page: what was typed is saved, then the page is let go.
            if let View::Doc(left) = before {
                for cmd in self.store.stop_editing(left, now) {
                    self.send(cmd);
                }
            }
            self.doc_reading = false;
        }
        match self.view() {
            View::Audit => self.load_audit(false),
            View::Account => {
                self.password_error = None;
                self.call(Call::Sessions);
            }
            View::Channel(channel) => self.open_channel(channel, now),
            View::Doc(doc) => {
                if self.doc_mentions.as_ref().is_none_or(|m| m.id != doc) {
                    self.read_doc_mentions(doc);
                }
                self.follow_doc(now);
            }
            _ => {}
        }
    }

    /// Asks the server for something whose answer the window needs. Returns the call's id.
    pub fn call(&mut self, call: Call) -> CallId {
        self.next_call += 1;
        let id = self.next_call;
        self.calls.insert(id, call.clone());
        self.send(Cmd::Call { id, call });
        id
    }

    /// Whether a call of this kind is on its way (to show "Working…" and not ask twice).
    pub fn calling(&self, what: impl Fn(&Call) -> bool) -> bool {
        self.calls.values().any(what)
    }

    /// Opens the Import sheet for a picked export file.
    pub fn begin_import(&mut self, name: String, file: serde_json::Value) {
        self.import = Some(Import { name, file, visibility: Visibility::Open, step: ImportStep::Choose, error: None });
        self.overlays.open(Overlay::Import);
    }

    /// Sends the picked file, merged or replacing every project (once asked again).
    pub fn send_import(&mut self, mode: ImportMode) {
        let Some(import) = self.import.as_mut().filter(|i| i.step != ImportStep::Sending) else { return };
        import.step = ImportStep::Sending;
        import.error = None;
        let call = Call::Import { mode, visibility: import.visibility, file: import.file.clone() };
        self.call(call);
    }

    /// Reads the newest audit rows, or the next older page.
    pub fn load_audit(&mut self, older: bool) {
        if self.audit.loading {
            return;
        }
        let before = if older { self.audit.rows.last().map(|r| r.id) } else { None };
        if older && before.is_none() {
            return;
        }
        self.audit.loading = true;
        self.call(Call::Audit { before });
    }

    fn answer(&mut self, id: CallId, result: Result<serde_json::Value, SdkError>, now: DateTime<Utc>) {
        let Some(call) = self.calls.remove(&id) else { return };
        fn decode<T: DeserializeOwned>(v: serde_json::Value) -> Result<T, SdkError> {
            serde_json::from_value(v).map_err(|e| SdkError::Decode(e.to_string()))
        }
        match call {
            Call::CreateInvite { .. } => match result.and_then(decode::<MadeLink>) {
                Ok(made) => {
                    self.invite_error = None;
                    self.overlays.open(Overlay::InviteReady { link: invite_link(&self.server, &made.token) });
                }
                Err(e) if self.overlays.current() == Some(&Overlay::Invite) => self.invite_error = Some(error_text(&e)),
                Err(e) => self.toast(error_text(&e), now),
            },
            Call::ResetLink { user } => match result.and_then(decode::<MadeLink>) {
                Ok(made) => {
                    self.overlays.open(Overlay::ResetReady { user, link: reset_link(&self.server, &made.token) })
                }
                Err(e) => self.toast(error_text(&e), now),
            },
            Call::Audit { before } => {
                self.audit.loading = false;
                match result.and_then(decode::<Vec<AuditRow>>) {
                    Ok(rows) => {
                        self.audit.more = rows.len() as i64 == AUDIT_PAGE;
                        if before.is_none() {
                            self.audit.rows = rows;
                        } else {
                            self.audit.rows.extend(rows);
                        }
                    }
                    Err(e) => self.toast(error_text(&e), now),
                }
            }
            Call::Sessions => match result.and_then(decode::<Vec<SessionRow>>) {
                Ok(rows) => self.sessions = Some(rows),
                Err(e) => self.toast(error_text(&e), now),
            },
            Call::EndSession { id } => match result {
                Ok(_) => {
                    if let Some(list) = &mut self.sessions {
                        list.retain(|s| s.id != id);
                    }
                    self.toast("Session revoked. That computer is signed out at its next request.".into(), now);
                }
                Err(e) => self.toast(error_text(&e), now),
            },
            Call::Search { q } => {
                let found = result.and_then(decode::<SearchAnswer>);
                if let Some((asked, messages)) = &mut self.message_search
                    && *asked == q
                {
                    match found {
                        Ok(a) => *messages = a.messages,
                        Err(e) => self.toast(error_text(&e), now),
                    }
                }
            }
            Call::DocRevisions { doc } => {
                let Some(r) = self.revisions.as_mut().filter(|r| r.doc == doc) else { return };
                r.asking = false;
                match result.and_then(decode::<Vec<RevisionRecord>>) {
                    Ok(list) => r.list = Some(list),
                    Err(e) => {
                        r.list.get_or_insert_with(Vec::new);
                        self.toast(error_text(&e), now);
                    }
                }
                self.follow_revisions();
            }
            // In its sheet; once the sheet is closed, as a toast.
            Call::Import { .. } => {
                let shown = self.overlays.current() == Some(&Overlay::Import);
                let (step, text) = match result.and_then(decode::<ImportSummary>) {
                    Ok(summary) => (ImportStep::Done(import_text(&summary)), None),
                    Err(e) => (ImportStep::Choose, Some(error_text(&e))),
                };
                if shown && let Some(import) = self.import.as_mut() {
                    import.step = step;
                    import.error = text;
                } else {
                    self.import = None;
                    let toast = match step {
                        ImportStep::Done(done) => done,
                        _ => text.unwrap_or_default(),
                    };
                    self.toast(toast, now);
                }
            }
            Call::DocMentions { doc } => {
                let Some(m) = self.doc_mentions.as_mut().filter(|m| m.id == doc) else { return };
                m.asking = false;
                match result.and_then(decode::<Vec<MessageRecord>>) {
                    Ok(list) => m.messages = Some(list),
                    // Out of reach or offline: the last list stays.
                    Err(_) => {
                        m.messages.get_or_insert_with(Vec::new);
                    }
                }
                self.follow_mentions();
            }
            Call::TaskMentions { task } => {
                let Some(m) = self.task_mentions.as_mut().filter(|m| m.id == task) else { return };
                m.asking = false;
                match result.and_then(decode::<Vec<MessageRecord>>) {
                    Ok(list) => m.messages = Some(list),
                    // Out of reach or offline: the sheet says so itself; the last list stays.
                    Err(_) => {
                        m.messages.get_or_insert_with(Vec::new);
                    }
                }
                self.follow_mentions();
            }
            Call::ChangePassword { .. } => match result {
                Ok(_) => {
                    self.password_error = None;
                    self.password_changes += 1;
                    self.toast("Password changed. Your other sessions are signed out.".into(), now);
                    self.call(Call::Sessions);
                }
                Err(e) => self.password_error = Some(error_text(&e)),
            },
        }
    }

    pub fn filter(&self, project: Uuid) -> Filter {
        self.filters.get(&project).cloned().unwrap_or_default()
    }

    pub fn set_filter(&mut self, project: Uuid, filter: Filter) {
        self.filters.insert(project, filter);
    }

    pub fn toast(&mut self, text: String, now: DateTime<Utc>) {
        self.next_toast += 1;
        self.toasts.push(Toast { id: self.next_toast, text, at: now });
        // At most four at once, newest last.
        let excess = self.toasts.len().saturating_sub(4);
        self.toasts.drain(..excess);
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    pub fn dismiss(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
    }

    /// Time passes: old toasts go, accepted changes whose event never came are dropped, typing
    /// that stopped goes, typed page text goes out and is saved, leases past their time end, and
    /// the open channel is read once it shows again (an overlay closed).
    pub fn tick(&mut self, now: DateTime<Utc>) {
        self.toasts.retain(|t| now - t.at < TOAST_FOR);
        for cmd in self.store.tick(now) {
            self.send(cmd);
        }
        self.take_notices(now);
        self.follow_conflicts(now);
        self.follow_doc(now);
        self.follow_revisions();
        self.mark_read(now);
    }
}

/// The part of a search answer the command bar takes from the server: messages, which the
/// window doesn't keep.
#[derive(serde::Deserialize)]
struct SearchAnswer {
    #[serde(default)]
    messages: Vec<MessageRecord>,
}

#[cfg(test)]
mod tests {
    use ob_client::fixtures::{GUEST, MEMBER, OWNER, t0, uid, world};
    use ob_client::store::Conn;
    use serde_json::json;
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::*;

    fn ui(me: u128) -> (Ui, UnboundedReceiver<Cmd>) {
        let (tx, rx) = unbounded_channel();
        let mut ui = Ui::new();
        ui.attach(tx);
        ui.server = "https://board.acme.test".into();
        ui.receive(Update::Snapshot(Box::new(world(me))), t0());
        ui.receive(Update::Status(Conn::Live), t0());
        (ui, rx)
    }

    fn sent_call(rx: &mut UnboundedReceiver<Cmd>) -> (CallId, Call) {
        match rx.try_recv() {
            Ok(Cmd::Call { id, call }) => (id, call),
            other => panic!("expected a call, got {other:?}"),
        }
    }

    #[test]
    fn an_imports_answer_shows_in_its_sheet_or_as_a_toast_once_the_sheet_is_closed() {
        let (mut ui, mut rx) = ui(OWNER);
        ui.begin_import("Export.json".into(), json!({ "projects": [] }));
        assert_eq!(ui.overlays.current(), Some(&Overlay::Import));
        ui.send_import(ImportMode::Merge);
        let (id, call) = sent_call(&mut rx);
        assert!(matches!(call, Call::Import { mode: ImportMode::Merge, visibility: Visibility::Open, .. }));
        ui.send_import(ImportMode::Merge);
        assert!(rx.try_recv().is_err(), "not twice while on its way");
        let summary = json!({ "projects": 1, "lanes": 4, "labels": 0, "modules": 0, "tasks": 2, "history": 2,
                              "pins": 0, "skipped_cycles": 0, "skipped_pins": 0, "renumbered": 0 });
        ui.receive(Update::Answer { id, result: Ok(summary.clone()) }, t0());
        let done = "Imported 1 project and 2 work items.".to_string();
        assert_eq!(ui.import.as_ref().map(|i| i.step.clone()), Some(ImportStep::Done(done.clone())));
        // The sheet put away while the file was on its way: a toast says what came in.
        ui.begin_import("Export.json".into(), json!({}));
        ui.send_import(ImportMode::Replace);
        let (id, _) = sent_call(&mut rx);
        ui.overlays.close();
        ui.receive(Update::Answer { id, result: Ok(summary) }, t0());
        assert_eq!(ui.import, None);
        assert_eq!(ui.toasts().last().map(|t| t.text.clone()), Some(done));
    }

    #[test]
    fn the_last_viewed_project_opens_at_launch_when_asked_and_while_it_can_be_seen() {
        use crate::state::settings::{Launch, Settings};
        use ob_client::fixtures::{SECRET, WEB};
        let launch = |me: u128, launch: Launch, last: u128| {
            let mut ui = Ui::with_settings(Settings { launch, last_project: Some(uid(last)), ..Settings::new() }, None);
            ui.receive(Update::Snapshot(Box::new(world(me))), t0());
            ui.view()
        };
        assert_eq!(launch(OWNER, Launch::LastProject, WEB), View::Project { id: uid(WEB), tab: Tab::Board });
        assert_eq!(launch(OWNER, Launch::Home, WEB), View::Home, "Home unless asked");
        assert_eq!(launch(GUEST, Launch::LastProject, SECRET), View::Home, "a project they can't see any more");
        // Only when the workspace first arrives: a reload later leaves the window where it is.
        let mut ui = Ui::with_settings(
            Settings { launch: Launch::LastProject, last_project: Some(uid(WEB)), ..Settings::new() },
            None,
        );
        ui.receive(Update::Snapshot(Box::new(world(OWNER))), t0());
        ui.go(View::Assigned);
        ui.receive(Update::Snapshot(Box::new(world(OWNER))), t0());
        assert_eq!(ui.view(), View::Assigned);
    }

    #[test]
    fn going_to_a_project_remembers_it_and_settings_are_saved_when_they_change() {
        use crate::state::settings::Settings;
        use ob_client::fixtures::WEB;
        let dir = std::env::temp_dir().join(format!("ob-ui-settings-{}", Uuid::new_v4()));
        let mut ui = Ui::with_settings(Settings::new(), Some(dir.clone()));
        ui.receive(Update::Snapshot(Box::new(world(OWNER))), t0());
        assert!(!dir.join(crate::state::settings::FILE).exists(), "nothing changed, nothing written");
        ui.go(View::Project { id: uid(WEB), tab: Tab::Archive });
        assert_eq!(ui.settings.last_project, Some(uid(WEB)));
        assert_eq!(Settings::load_from(&dir).last_project, Some(uid(WEB)));
        ui.set_settings(|s| s.backlog_column = false);
        assert!(!Settings::load_from(&dir).backlog_column);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_new_invite_link_is_shown_once_with_the_servers_address() {
        let (mut ui, mut rx) = ui(OWNER);
        ui.overlays.open(Overlay::Invite);
        let id = ui.call(Call::CreateInvite {
            role: ob_shared::model::WorkspaceRole::Member,
            projects: vec![],
            max_uses: 1,
        });
        assert_eq!(sent_call(&mut rx).0, id);
        assert!(ui.calling(|c| matches!(c, Call::CreateInvite { .. })));
        ui.receive(
            Update::Answer { id, result: Ok(json!({ "id": uid(5), "token": "k3Fz9Q", "expires_at": t0() })) },
            t0(),
        );
        assert_eq!(
            ui.overlays.current(),
            Some(&Overlay::InviteReady { link: "https://board.acme.test/join#k3Fz9Q".into() })
        );
        assert!(!ui.calling(|_| true));
    }

    #[test]
    fn a_refused_invite_says_why_in_the_dialog() {
        let (mut ui, _rx) = ui(OWNER);
        ui.overlays.open(Overlay::Invite);
        let id =
            ui.call(Call::CreateInvite { role: ob_shared::model::WorkspaceRole::Guest, projects: vec![], max_uses: 1 });
        let refusal = SdkError::from_status(
            422,
            &json!({ "error": { "code": "invalid", "message": "A guest invite names at least one project." } })
                .to_string(),
        );
        ui.receive(Update::Answer { id, result: Err(refusal) }, t0());
        assert_eq!(ui.overlays.current(), Some(&Overlay::Invite), "the dialog stays");
        assert_eq!(ui.invite_error.as_deref(), Some("A guest invite names at least one project."));
    }

    #[test]
    fn a_reset_link_names_its_person() {
        let (mut ui, _rx) = ui(OWNER);
        let id = ui.call(Call::ResetLink { user: uid(MEMBER) });
        ui.receive(Update::Answer { id, result: Ok(json!({ "token": "abc", "expires_at": t0() })) }, t0());
        assert_eq!(
            ui.overlays.current(),
            Some(&Overlay::ResetReady { user: uid(MEMBER), link: "https://board.acme.test/join#reset-abc".into() })
        );
    }

    #[test]
    fn the_audit_log_loads_when_opened_and_pages_back() {
        let (mut ui, mut rx) = ui(OWNER);
        ui.go(View::Audit);
        let (id, call) = sent_call(&mut rx);
        assert_eq!(call, Call::Audit { before: None });
        let rows: Vec<serde_json::Value> = (0..AUDIT_PAGE)
            .map(|i| json!({ "id": 500 - i, "at": t0(), "actor_id": null, "action": "invite.revoked", "target": "", "data": {} }))
            .collect();
        ui.receive(Update::Answer { id, result: Ok(json!(rows)) }, t0());
        assert_eq!((ui.audit.rows.len(), ui.audit.more), (100, true));
        ui.load_audit(true);
        let (id, call) = sent_call(&mut rx);
        assert_eq!(call, Call::Audit { before: Some(401) });
        ui.load_audit(true);
        assert!(rx.try_recv().is_err(), "one page at a time");
        ui.receive(Update::Answer { id, result: Ok(json!([])) }, t0());
        assert_eq!((ui.audit.rows.len(), ui.audit.more), (100, false));
        // A member isn't shown the log and doesn't ask for it.
        let (mut member, mut rx) = super::tests::ui(MEMBER);
        member.go(View::Audit);
        assert!(rx.try_recv().is_err());
        assert_eq!(member.view(), View::NotFound);
    }

    #[test]
    fn the_account_screen_reads_sessions_and_a_password_change_reads_them_again() {
        let (mut ui, mut rx) = ui(MEMBER);
        ui.go(View::Account);
        let (id, call) = sent_call(&mut rx);
        assert_eq!(call, Call::Sessions);
        let session = json!({ "id": uid(70), "kind": "session", "label": "Mac · OpenBoard Online 0.1.0",
            "created_at": t0(), "last_used_at": null, "current": true });
        ui.receive(Update::Answer { id, result: Ok(json!([session])) }, t0());
        assert_eq!(ui.sessions.as_ref().map(Vec::len), Some(1));
        let id = ui.call(Call::ChangePassword { current: "wrong one!!".into(), new: "a new one 123".into() });
        sent_call(&mut rx);
        let refusal = SdkError::from_status(
            422,
            &json!({ "error": { "code": "invalid", "message": "The current password is wrong." } }).to_string(),
        );
        ui.receive(Update::Answer { id, result: Err(refusal) }, t0());
        assert_eq!(ui.password_error.as_deref(), Some("The current password is wrong."));
        let id = ui.call(Call::ChangePassword { current: "right one!!".into(), new: "a new one 123".into() });
        sent_call(&mut rx);
        ui.receive(Update::Answer { id, result: Ok(serde_json::Value::Null) }, t0());
        assert_eq!((ui.password_error.clone(), ui.password_changes), (None, 1));
        assert_eq!(sent_call(&mut rx).1, Call::Sessions, "the list is read again");
        assert_eq!(ui.toasts().last().unwrap().text, "Password changed. Your other sessions are signed out.");
    }

    #[test]
    fn a_work_items_mentions_are_read_while_its_sheet_is_open_and_again_when_messages_change() {
        use ob_client::fixtures::{GENERAL, chat_event, chat_world, message};
        let (tx, mut rx) = unbounded_channel();
        let mut ui = Ui::new();
        ui.attach(tx);
        ui.receive(Update::Snapshot(Box::new(chat_world(OWNER))), t0());
        ui.receive(Update::Status(Conn::Live), t0());
        let task = uid(11);
        let new = |seq: i64, body: &str| {
            Update::Event(Box::new(chat_event(
                seq,
                MEMBER,
                "message.created",
                GENERAL,
                message(GENERAL, seq, MEMBER, body),
            )))
        };

        ui.overlays.open(Overlay::Task(task));
        ui.read_task_mentions(task);
        let (id, call) = sent_call(&mut rx);
        assert_eq!(call, Call::TaskMentions { task });
        assert_eq!(ui.task_mentions(task), None, "not read yet");

        // A message while the answer is on its way: asked again after it, not twice at once.
        ui.receive(new(11, "see @WEB-1"), t0());
        assert!(rx.try_recv().is_err(), "one request at a time");
        ui.receive(Update::Answer { id, result: Ok(json!([])) }, t0());
        assert_eq!(ui.task_mentions(task), Some(&[][..]));
        let (id, call) = sent_call(&mut rx);
        assert_eq!(call, Call::TaskMentions { task });
        let found = message(GENERAL, 11, MEMBER, "see @WEB-1");
        ui.receive(Update::Answer { id, result: Ok(json!([found])) }, t0());
        assert_eq!(ui.task_mentions(task).map(|m| m.len()), Some(1));
        assert!(rx.try_recv().is_err(), "nothing changed since");

        // Refused (the item went out of reach): nothing listed, no toast, no retry.
        ui.receive(new(12, "more"), t0());
        let (id, _) = sent_call(&mut rx);
        ui.receive(Update::Answer { id, result: Err(ob_sdk::SdkError::from_status(404, "{}")) }, t0());
        assert_eq!(ui.task_mentions(task).map(|m| m.len()), Some(1), "the last list stays");
        assert!(ui.toasts().is_empty());
        assert!(rx.try_recv().is_err());

        // Another item's answer, or any after the sheet closed, is dropped; nothing is asked.
        ui.overlays.close();
        ui.receive(new(13, "again"), t0());
        assert!(rx.try_recv().is_err());
        assert_eq!(ui.task_mentions(task), None);
    }

    #[test]
    fn a_message_is_sent_as_the_server_stores_it_and_one_too_long_is_refused_here() {
        use ob_client::fixtures::{GENERAL, chat_world};
        use ob_shared::chat::MAX_MESSAGE;
        let (tx, mut rx) = unbounded_channel();
        let mut ui = Ui::new();
        ui.attach(tx);
        ui.receive(Update::Snapshot(Box::new(chat_world(OWNER))), t0());
        ui.receive(Update::Status(Conn::Live), t0());

        assert!(ui.post(uid(GENERAL), "  indented code   \n\n".into(), t0()));
        match rx.try_recv() {
            Ok(Cmd::Perform { change: Op::PostMessage { body, .. }, .. }) => assert_eq!(body, "  indented code"),
            other => panic!("expected a post, got {other:?}"),
        }
        // Refused before it shows, so the composer keeps the text.
        assert!(!ui.post(uid(GENERAL), "x".repeat(MAX_MESSAGE + 1), t0()));
        assert!(rx.try_recv().is_err());
        assert_eq!(
            ui.toasts().iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
            vec![format!("A message has at most {MAX_MESSAGE} characters.")]
        );
    }

    fn docs_ui(me: u128) -> (Ui, UnboundedReceiver<Cmd>) {
        use ob_client::fixtures::docs_world;
        let (tx, rx) = unbounded_channel();
        let mut ui = Ui::new();
        ui.attach(tx);
        ui.receive(Update::Snapshot(Box::new(docs_world(me))), t0());
        ui.receive(Update::Status(Conn::Live), t0());
        (ui, rx)
    }

    fn drain(rx: &mut UnboundedReceiver<Cmd>) -> Vec<Cmd> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    /// The page frames, lease changes and saves among commands, in words.
    fn page_cmds(cmds: &[Cmd]) -> Vec<String> {
        use ob_shared::wire::Live;
        cmds.iter()
            .filter_map(|c| match c {
                Cmd::Live(Live::DocFrame { content, .. }) => Some(format!("frame {content}")),
                Cmd::Live(Live::DocEdit { editing, .. }) => Some(format!("edit {editing}")),
                Cmd::Perform { change: Op::SaveDoc { base_version, content, .. }, .. } => {
                    Some(format!("save v{base_version} {content}"))
                }
                _ => None,
            })
            .collect()
    }

    fn ms(n: i64) -> DateTime<Utc> {
        t0() + Duration::milliseconds(n)
    }

    #[test]
    fn a_page_opens_to_edit_and_leaving_it_saves_what_was_typed_then_lets_it_go() {
        use ob_client::fixtures::HANDBOOK;
        let (mut ui, mut rx) = docs_ui(MEMBER);
        let doc = uid(HANDBOOK);
        ui.go_at(View::Doc(doc), ms(0));
        assert!(ui.store.doc_editing(doc).is_some(), "a page the person can edit opens to edit");
        drain(&mut rx);
        ui.type_doc(doc, "# Handbook\n\nHow we work, now.".into(), ms(0));
        assert_eq!(page_cmds(&drain(&mut rx)), ["frame # Handbook\n\nHow we work, now."]);
        // Away before the autosave: saved at once, then let go.
        ui.go_at(View::Home, ms(100));
        assert_eq!(page_cmds(&drain(&mut rx)), ["save v1 # Handbook\n\nHow we work, now."]);
        assert!(ui.store.doc_editing(doc).is_none());
        assert!(!ui.doc_reading);
    }

    #[test]
    fn archiving_a_page_being_edited_saves_what_was_typed_before_the_archive_and_restore_edits_again() {
        use ob_client::fixtures::HANDBOOK;
        let (mut ui, mut rx) = docs_ui(MEMBER);
        let doc = uid(HANDBOOK);
        ui.go_at(View::Doc(doc), ms(0));
        ui.type_doc(doc, "typed".into(), ms(0));
        drain(&mut rx);
        assert!(ui.archive_doc(doc, ms(100)));
        let cmds = drain(&mut rx);
        let order: Vec<&str> = cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Perform { change: Op::SaveDoc { .. }, .. } => Some("save"),
                Cmd::Perform { change: Op::ArchiveDoc { .. }, .. } => Some("archive"),
                _ => None,
            })
            .collect();
        assert_eq!(order, ["save", "archive"], "the typed text lands before the page turns read-only");
        assert!(ui.store.doc_editing(doc).is_none());
        ui.tick(ms(1_000));
        assert!(ui.store.doc_editing(doc).is_none(), "an archived page is not edited");
        assert!(ui.restore_doc(doc, ms(1_100)));
        assert!(ui.store.doc_editing(doc).is_some(), "restored: editable again at once");
    }

    #[test]
    fn picking_view_lets_the_page_go_and_edit_takes_it_back() {
        use ob_client::fixtures::HANDBOOK;
        let (mut ui, mut rx) = docs_ui(MEMBER);
        let doc = uid(HANDBOOK);
        ui.go_at(View::Doc(doc), ms(0));
        ui.type_doc(doc, "typed".into(), ms(0));
        drain(&mut rx);
        ui.read_doc(true, ms(100));
        assert_eq!(page_cmds(&drain(&mut rx)), ["save v1 typed"]);
        assert!(ui.store.doc_editing(doc).is_none());
        // Ticks don't start editing again while the person reads.
        ui.tick(ms(1_000));
        assert!(ui.store.doc_editing(doc).is_none());
        ui.read_doc(false, ms(1_100));
        assert!(ui.store.doc_editing(doc).is_some());
        // Reading is per page: another page opens to edit.
        ui.read_doc(true, ms(1_200));
        ui.go_at(View::Doc(uid(ob_client::fixtures::ONBOARDING)), ms(1_300));
        assert!(!ui.doc_reading);
    }

    #[test]
    fn a_page_someone_else_edits_opens_to_read_and_becomes_editable_when_their_lease_ends() {
        use ob_client::fixtures::{HANDBOOK, OWNER};
        use ob_shared::wire::Live;
        let (mut ui, _rx) = docs_ui(MEMBER);
        let doc = uid(HANDBOOK);
        ui.receive(
            Update::Live(Live::DocLease { doc_id: doc, user_id: Some(uid(OWNER)), until: Some(ms(30_000)) }),
            ms(0),
        );
        ui.go_at(View::Doc(doc), ms(0));
        assert!(ui.store.doc_editing(doc).is_none(), "someone else holds it");
        ui.tick(ms(29_000));
        assert!(ui.toasts().is_empty());
        ui.tick(ms(30_000));
        assert_eq!(ui.toasts().last().unwrap().text, "The edit lease expired. You can edit this page now.");
        assert!(ui.store.doc_editing(doc).is_some(), "the person can edit it now");
        // Away from the page, an ended lease says nothing.
        ui.go_at(View::Home, ms(30_500));
        ui.receive(
            Update::Live(Live::DocLease { doc_id: doc, user_id: Some(uid(OWNER)), until: Some(ms(60_000)) }),
            ms(31_000),
        );
        ui.dismiss(ui.toasts()[0].id);
        ui.tick(ms(61_000));
        assert!(ui.toasts().is_empty());
    }

    #[test]
    fn the_persons_own_lease_running_out_is_a_toast() {
        use ob_client::fixtures::HANDBOOK;
        let (mut ui, _rx) = docs_ui(MEMBER);
        let doc = uid(HANDBOOK);
        ui.go_at(View::Doc(doc), ms(0));
        ui.type_doc(doc, "typed".into(), ms(0));
        ui.tick(ms(29_000));
        assert!(ui.toasts().is_empty());
        ui.tick(ms(30_100));
        assert_eq!(ui.toasts().last().unwrap().text, "You stopped typing for 30 s, so your edit lease was released.");
    }

    fn conflict(ui: &mut Ui, rx: &mut UnboundedReceiver<Cmd>, doc: Uuid) {
        let cmds = drain(rx);
        let op = cmds
            .iter()
            .find_map(|c| match c {
                Cmd::Perform { op, change: Op::SaveDoc { .. } } => Some(*op),
                _ => None,
            })
            .expect("a save");
        let refusal = SdkError::from_status(
            409,
            &json!({ "error": { "code": "conflict", "message": "Someone saved this page while your change was on its way.",
                "details": { "content": "theirs", "version": 2, "user_id": uid(OWNER) } } })
            .to_string(),
        );
        ui.receive(Update::Done { op, result: Err(refusal) }, ms(1_000));
        assert_eq!(
            ui.overlays.current(),
            Some(&Overlay::DocConflict {
                doc,
                mine: "mine".into(),
                theirs: "theirs".into(),
                theirs_version: 2,
                by: Some(uid(OWNER))
            })
        );
    }

    #[test]
    fn a_page_conflict_is_settled_by_the_persons_pick_and_keeps_both_texts_when_left_unanswered() {
        use ob_client::fixtures::HANDBOOK;
        let (mut ui, mut rx) = docs_ui(MEMBER);
        let doc = uid(HANDBOOK);
        ui.go_at(View::Doc(doc), ms(0));
        ui.type_doc(doc, "mine".into(), ms(0));
        ui.tick(ms(700));
        conflict(&mut ui, &mut rx, doc);
        // Theirs: nothing is saved, and the editor shows their text.
        ui.settle_conflict(Settle::Theirs, ms(1_100));
        assert_eq!(ui.overlays.current(), None);
        assert!(page_cmds(&drain(&mut rx)).iter().all(|c| !c.starts_with("save")));
        assert_eq!(ui.store.doc_editing(doc).unwrap().text, "theirs");

        // Closed without a pick, or replaced by another dialog: both texts are kept.
        ui.type_doc(doc, "mine".into(), ms(2_000));
        ui.tick(ms(2_700));
        conflict(&mut ui, &mut rx, doc);
        ui.overlays.open(Overlay::Palette);
        ui.tick(ms(3_000));
        assert_eq!(page_cmds(&drain(&mut rx)), ["save v2 theirs\n\nmine"]);
    }

    #[test]
    fn a_new_page_is_untitled_and_opens_to_edit_and_a_restored_revision_says_so_once_taken() {
        let (mut ui, mut rx) = docs_ui(MEMBER);
        assert!(ui.new_page(None, t0()));
        let View::Doc(doc) = ui.view() else { panic!("{:?}", ui.view()) };
        let page = ui.store.shown().unwrap().docs[&doc].clone();
        assert_eq!((page.title.as_str(), page.content.as_str(), page.project_id), ("Untitled", "", None));
        assert_eq!(ui.new_page, Some(doc));
        assert!(ui.store.doc_editing(doc).is_some());
        // A guest can't make a workspace page: the toast says why, and nothing opens.
        let (mut guest, _rx) = docs_ui(GUEST);
        assert!(!guest.new_page(None, t0()));
        assert_eq!(guest.view(), View::Home);
        assert_eq!(guest.toasts().len(), 1);

        // History: read when opened; Restore sends the revision's text, and the toast waits for
        // the server.
        use ob_client::fixtures::HANDBOOK;
        let doc = uid(HANDBOOK);
        drain(&mut rx);
        ui.open_history(doc);
        let (id, call) = sent_call(&mut rx);
        assert_eq!(call, Call::DocRevisions { doc });
        let rev = |n: u128, version: i64, content: &str| {
            json!({ "id": uid(n), "doc_id": doc, "version": version, "content": content,
                "actor_id": uid(MEMBER), "note": "edited", "at": t0() })
        };
        ui.receive(Update::Answer { id, result: Ok(json!([rev(91, 1, "first")])) }, t0());
        assert_eq!(ui.revisions(doc).map(|r| r.len()), Some(1));
        ui.restore_revision(doc, uid(91), t0());
        let op = match rx.try_recv() {
            Ok(Cmd::Perform { op, change: Op::RestoreRevision { revision, base_version: 1, .. } }) => {
                assert_eq!(revision, uid(91));
                op
            }
            other => panic!("expected a restore, got {other:?}"),
        };
        assert!(ui.toasts().is_empty(), "not before the server took it");
        ui.receive(Update::Done { op, result: Ok(Some(5)) }, t0());
        assert_eq!(
            ui.toasts().last().unwrap().text,
            "Restored as a new version. Nothing is lost: the current text stays in history."
        );
        assert_eq!(sent_call(&mut rx).1, Call::DocRevisions { doc }, "the list is read again");
        // Closed: forgotten.
        ui.overlays.close();
        ui.tick(t0());
        assert_eq!(ui.revisions(doc), None);
    }

    #[test]
    fn the_messages_that_mention_the_page_in_view_are_read_while_it_is_in_view() {
        use ob_client::fixtures::HANDBOOK;
        let (mut ui, mut rx) = docs_ui(MEMBER);
        let doc = uid(HANDBOOK);
        ui.go_at(View::Doc(doc), ms(0));
        let calls: Vec<Call> = drain(&mut rx)
            .into_iter()
            .filter_map(|c| match c {
                Cmd::Call { call, .. } => Some(call),
                _ => None,
            })
            .collect();
        assert_eq!(calls, [Call::DocMentions { doc }]);
        assert_eq!(ui.doc_mentions(doc), None, "not read yet");
        ui.go_at(View::Home, ms(100));
        assert_eq!(ui.doc_mentions(doc), None);
    }
}
