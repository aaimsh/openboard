//! Pages as the window shows them, and this person's editing of them.
//!
//! The tree and the saved text come from the replica (the snapshot and its events). Who edits a
//! page is live state beside it: the snapshot's leases, then `doc.lease` and `doc.frame` frames;
//! a lease past its time is over. The text someone else is typing comes in frames and shows until
//! their lease ends; the saved text shows then (the server sends a save's event before the end of
//! the lease that follows it).
//!
//! Editing: typing sends the whole text in a frame at most every 250 ms (the first frame takes the
//! page when nobody holds it), and saves it 700 ms after the last key, one save at a time, each
//! naming the version its text was based on. Leaving the page saves what is left, then lets the
//! page go. A save refused because someone saved meanwhile keeps both texts
//! ([`Notice::DocConflict`]); one refused for any other reason keeps the typed text
//! ([`Notice::DocUnsaved`]). Nothing typed is dropped.
use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Duration, Utc};
use ob_sdk::SdkError;
use ob_shared::access::{DocFacts, Level, can_create_workspace_doc, doc_level};
use ob_shared::chat::{Mention, scan};
use ob_shared::docs::{FRAME_EVERY_MS, LEASE_SECONDS, holder, would_cycle};
use ob_shared::records::{DocLease, DocRecord, Snapshot, TaskRecord};
use ob_shared::wire::{EventKind, Live};
use uuid::Uuid;

use crate::ops::Op;
use crate::query;
use crate::store::{Cmd, Conn, Notice, OpId, Store};

/// The least time between two frames of the text being typed.
pub const FRAME_EVERY: Duration = Duration::milliseconds(FRAME_EVERY_MS as i64);
/// How long after the last key the text is saved.
pub const AUTOSAVE_AFTER: Duration = Duration::milliseconds(700);
/// How long after a save that didn't reach the server it is tried again.
pub const RETRY_AFTER: Duration = Duration::seconds(2);

// --- What the window shows ---

/// What this person may do with a page now: nothing (hidden), read it, or edit it.
pub fn level(snap: &Snapshot, doc: &DocRecord) -> Level {
    level_as(snap, doc, doc.archived_at.is_some())
}

/// The level the page would have if it weren't archived (for restoring it).
pub fn level_unarchived(snap: &Snapshot, doc: &DocRecord) -> Level {
    level_as(snap, doc, false)
}

fn level_as(snap: &Snapshot, doc: &DocRecord, archived: bool) -> Level {
    let Some(me) = query::me(snap) else { return Level::None };
    let project = doc.project_id.map(|p| query::level(snap, p));
    let project_archived = doc.project_id.and_then(|p| snap.projects.get(&p)).is_some_and(|p| p.archived_at.is_some());
    doc_level(me.role, me.deactivated, DocFacts { project, project_archived, archived })
}

/// Whether this person can change the page now.
pub fn can_edit(snap: &Snapshot, doc: Uuid) -> bool {
    snap.docs.get(&doc).is_some_and(|d| level(snap, d) >= Level::Edit)
}

/// Whether this person can make a page in the workspace (`project` none) or a project, under
/// `parent` (a page there they can edit) or at the top.
pub fn can_create(snap: &Snapshot, project: Option<Uuid>, parent: Option<Uuid>) -> bool {
    let place = match project {
        None => query::me(snap).is_some_and(|p| !p.deactivated && can_create_workspace_doc(p.role)),
        // An archived project's managers keep its Manage level (to unarchive it); its pages are
        // read-only all the same, and none is made in it.
        Some(p) => {
            query::level(snap, p) >= Level::Edit && snap.projects.get(&p).is_some_and(|p| p.archived_at.is_none())
        }
    };
    place
        && parent.is_none_or(|parent| {
            snap.docs.get(&parent).is_some_and(|d| d.project_id == project && level(snap, d) >= Level::Edit)
        })
}

/// Who holds a page now, if anyone: a lease past its time is over.
pub fn editor(snap: &Snapshot, doc: Uuid, now: DateTime<Utc>) -> Option<Uuid> {
    holder(snap.leases.get(&doc), now)
}

/// The live pages of a place (the workspace when `project` is none) as a tree, with their depth.
pub fn tree(snap: &Snapshot, project: Option<Uuid>) -> Vec<(usize, &DocRecord)> {
    ob_shared::docs::tree(&snap.docs, project, false).into_iter().map(|(depth, id)| (depth, &snap.docs[&id])).collect()
}

/// The archived pages of a place, newest archived first.
pub fn archived(snap: &Snapshot, project: Option<Uuid>) -> Vec<&DocRecord> {
    let mut v: Vec<&DocRecord> =
        snap.docs.values().filter(|d| d.project_id == project && d.archived_at.is_some()).collect();
    v.sort_by(|a, b| b.archived_at.cmp(&a.archived_at).then(a.title.cmp(&b.title)).then(a.id.cmp(&b.id)));
    v
}

/// Where a page is, for its header: its project (or "Workspace"), then the pages above it.
pub fn crumbs(snap: &Snapshot, doc: &DocRecord) -> Vec<String> {
    let mut above = Vec::new();
    let mut at = doc.parent_id;
    // A page can't be deeper than the pages there are.
    for _ in 0..snap.docs.len() {
        let Some(parent) = at.and_then(|p| snap.docs.get(&p)) else { break };
        above.push(parent.title.clone());
        at = parent.parent_id;
    }
    above.reverse();
    let place = match doc.project_id {
        None => "Workspace".to_string(),
        Some(p) => snap.projects.get(&p).map_or_else(|| "Project".to_string(), |p| p.name.clone()),
    };
    std::iter::once(place).chain(above).collect()
}

/// The pages `doc` can move under: the live pages of its place this person can edit, not the
/// page itself or a page below it, in tree order with their depth.
pub fn parents_for<'a>(snap: &'a Snapshot, doc: &DocRecord) -> Vec<(usize, &'a DocRecord)> {
    let parent_of = |id: Uuid| snap.docs.get(&id).and_then(|d| d.parent_id);
    tree(snap, doc.project_id)
        .into_iter()
        .filter(|(_, d)| !would_cycle(doc.id, Some(d.id), parent_of) && level(snap, d) >= Level::Edit)
        .collect()
}

/// The pages and work items whose text mentions a page, of those this person can see (part of
/// its "Mentioned in" list; messages come from the server). Not archived ones.
pub fn mentioning_doc(snap: &Snapshot, doc: Uuid) -> (Vec<&DocRecord>, Vec<&TaskRecord>) {
    let names = |text: &str| scan(text).iter().any(|f| matches!(&f.mention, Mention::Doc { id, .. } if *id == doc));
    let mut pages: Vec<&DocRecord> =
        snap.docs.values().filter(|d| d.id != doc && d.archived_at.is_none() && names(&d.content)).collect();
    pages.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
    let mut tasks: Vec<&TaskRecord> = snap
        .tasks
        .values()
        .filter(|t| t.archived_at.is_none() && snap.projects.contains_key(&t.project_id) && names(&t.notes))
        .collect();
    tasks.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
    (pages, tasks)
}

/// The pages whose text mentions a work item (not archived): part of its "Mentioned in" list.
pub fn pages_mentioning_task<'a>(snap: &'a Snapshot, task: &TaskRecord) -> Vec<&'a DocRecord> {
    let Some(project) = snap.projects.get(&task.project_id) else { return vec![] };
    let mut pages: Vec<&DocRecord> = snap
        .docs
        .values()
        .filter(|d| d.archived_at.is_none())
        .filter(|d| {
            scan(&d.content).iter().any(|f| {
                matches!(&f.mention, Mention::Task { key, number } if *key == project.key && *number == task.number)
            })
        })
        .collect();
    pages.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
    pages
}

// --- Live state and editing ---

/// Text someone else is typing in a page, not saved yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveText {
    pub user: Uuid,
    pub content: String,
}

/// How this person's text in a page stands, for the page's header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveState {
    /// Nothing typed since editing began.
    Unchanged,
    /// Typed: being saved, or about to be.
    Saving,
    /// Everything typed is saved, at this version.
    Saved(i64),
    /// Typed, and can't be saved now (offline); it is kept and saved once back.
    Waiting,
}

/// This person's editing of a page.
#[derive(Clone, Debug)]
pub struct Editing {
    pub doc: Uuid,
    /// Which start of editing this is (each start gets a new one), so an editor can tell a new
    /// start from the one it shows.
    pub run: u64,
    /// The text in the editor.
    pub text: String,
    /// The version `saved` is; the next save names it.
    pub base: i64,
    /// The text at `base`.
    saved: String,
    typed_at: Option<DateTime<Utc>>,
    frame_at: Option<DateTime<Utc>>,
    /// Newer text than the last frame is waiting to go.
    frame_due: bool,
    /// The save on its way, with the text it carries.
    saving: Option<(OpId, String)>,
    /// A save didn't reach the server: tried again from then.
    retry_at: Option<DateTime<Utc>>,
    saved_any: bool,
    /// The person left the page (or someone else took it): no more frames; once what's typed is
    /// saved, the page is let go.
    leaving: bool,
    /// A conflict is waiting for the person: no saves until it is settled.
    held: bool,
    /// Bumped when the text is replaced other than by typing (someone else's save followed, a
    /// conflict settled), so the editor shows it.
    pub replaced: u64,
}

impl Editing {
    fn new(doc: &DocRecord, run: u64) -> Self {
        Self {
            doc: doc.id,
            run,
            text: doc.content.clone(),
            base: doc.version,
            saved: doc.content.clone(),
            typed_at: None,
            frame_at: None,
            frame_due: false,
            saving: None,
            retry_at: None,
            saved_any: false,
            leaving: false,
            held: false,
            replaced: 0,
        }
    }

    /// Typed text not saved yet.
    pub fn dirty(&self) -> bool {
        self.text != self.saved
    }

    /// Everything typed is saved: nothing new, and no save on its way.
    pub fn saved(&self) -> bool {
        !self.dirty() && self.saving.is_none()
    }

    pub fn state(&self, live: bool) -> SaveState {
        if self.dirty() || self.saving.is_some() {
            if live { SaveState::Saving } else { SaveState::Waiting }
        } else if self.saved_any {
            SaveState::Saved(self.base)
        } else {
            SaveState::Unchanged
        }
    }

    /// Takes `text` as the page's text at `version` (followed, or a conflict settled). It is not
    /// this person's save, so the page shows its version until they save again.
    fn replace(&mut self, text: String, version: i64) {
        self.saved = text.clone();
        self.text = text;
        self.base = version;
        self.saved_any = false;
        self.replaced += 1;
    }
}

/// How a conflict is settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Settle {
    /// Their text stays; what this person typed goes.
    Theirs,
    /// Both: their text, then this person's below it.
    Both,
}

/// The pages' live state.
#[derive(Debug, Default)]
pub struct Docs {
    /// Text others are typing, by page.
    pub live: HashMap<Uuid, LiveText>,
    /// Pages this person is editing in this window, and pages left with text still to save.
    pub editing: BTreeMap<Uuid, Editing>,
    /// How many times editing started.
    runs: u64,
}

/// Both texts, for a conflict: theirs, then a blank line, then this person's.
pub fn both(theirs: &str, mine: &str) -> String {
    let theirs = theirs.trim_end_matches('\n');
    if theirs.is_empty() { mine.to_string() } else { format!("{theirs}\n\n{mine}") }
}

impl Store {
    /// The page this person is editing here, if they are (not one they left).
    pub fn doc_editing(&self, doc: Uuid) -> Option<&Editing> {
        self.docs.editing.get(&doc).filter(|e| !e.leaving)
    }

    /// Whether any page has editing under way (typing to send or save), so time should pass
    /// quickly.
    pub fn editing_any(&self) -> bool {
        !self.docs.editing.is_empty()
    }

    /// The text someone else is typing in a page, while they hold it.
    pub fn live_text(&self, doc: Uuid, now: DateTime<Utc>) -> Option<&LiveText> {
        let live = self.docs.live.get(&doc)?;
        let shown = self.shown()?;
        (editor(shown, doc, now) == Some(live.user) && live.user != shown.me).then_some(live)
    }

    /// The person starts editing a page, from its text as shown. Nothing is sent until they type.
    /// `false` when they can't: they may only read it, or someone else is editing it.
    pub fn start_editing(&mut self, doc: Uuid, now: DateTime<Utc>) -> bool {
        let Some(shown) = self.shown() else { return false };
        let Some(d) = shown.docs.get(&doc) else { return false };
        if level(shown, d) < Level::Edit || editor(shown, doc, now).is_some_and(|u| u != shown.me) {
            return false;
        }
        let editing = Editing::new(d, self.docs.runs + 1);
        // Back to a page being left (offline too: the person stayed rather than quit): its typed
        // text is still here.
        if let Some(e) = self.docs.editing.get_mut(&doc) {
            if !e.held {
                e.leaving = false;
            }
            self.revision += 1;
            return true;
        }
        if self.conn() != &Conn::Live {
            return false;
        }
        self.docs.runs += 1;
        self.docs.editing.insert(doc, editing);
        self.revision += 1;
        true
    }

    /// The person typed: the editor's whole text. It goes to the others at most every 250 ms
    /// and is saved 700 ms after the last key.
    pub fn type_doc(&mut self, doc: Uuid, text: String, now: DateTime<Utc>) -> Vec<Cmd> {
        let Some(e) = self.docs.editing.get_mut(&doc).filter(|e| !e.leaving) else { return Vec::new() };
        if e.text == text {
            return Vec::new();
        }
        e.text = text;
        e.typed_at = Some(now);
        e.frame_due = true;
        self.revision += 1;
        self.step_doc(doc, now)
    }

    /// The person leaves a page (views it, or goes elsewhere): what isn't saved is saved now,
    /// then the page is let go.
    pub fn stop_editing(&mut self, doc: Uuid, now: DateTime<Utc>) -> Vec<Cmd> {
        let Some(e) = self.docs.editing.get_mut(&doc) else { return Vec::new() };
        e.leaving = true;
        self.revision += 1;
        self.step_doc(doc, now)
    }

    /// Saves what is typed in every page now, without waiting for the pause, and lets each page
    /// go once saved (quitting, signing out, closing the window).
    pub fn save_all_now(&mut self, now: DateTime<Utc>) -> Vec<Cmd> {
        let docs: Vec<Uuid> = self.docs.editing.keys().copied().collect();
        docs.into_iter().flat_map(|doc| self.stop_editing(doc, now)).collect()
    }

    /// Settles a conflict the person was shown (see [`Notice::DocConflict`]).
    pub fn settle_conflict(
        &mut self,
        doc: Uuid,
        how: Settle,
        mine: &str,
        theirs: &str,
        theirs_version: i64,
        now: DateTime<Utc>,
    ) -> Vec<Cmd> {
        let run = self.docs.runs + 1;
        if !self.docs.editing.contains_key(&doc) {
            self.docs.runs = run;
        }
        let e = self.docs.editing.entry(doc).or_insert_with(|| Editing {
            doc,
            run,
            text: String::new(),
            base: theirs_version,
            saved: String::new(),
            typed_at: None,
            frame_at: None,
            frame_due: false,
            saving: None,
            retry_at: None,
            saved_any: false,
            // Not open in an editor any more: saved, then let go.
            leaving: true,
            held: false,
            replaced: 0,
        });
        e.held = false;
        e.replace(theirs.to_string(), theirs_version);
        if how == Settle::Both {
            e.text = both(theirs, mine);
            e.typed_at = Some(now - AUTOSAVE_AFTER);
        }
        self.revision += 1;
        self.step_doc(doc, now)
    }

    /// Time passes for the pages: text due goes out, typed text is saved, leases past their time
    /// end.
    pub(crate) fn tick_docs(&mut self, now: DateTime<Utc>) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        let docs: Vec<Uuid> = self.docs.editing.keys().copied().collect();
        for doc in docs {
            cmds.extend(self.step_doc(doc, now));
        }
        let me = self.replica().map(|r| r.me);
        let over: Vec<DocLease> =
            self.replica().map(|r| r.leases.values().filter(|l| l.until <= now).cloned().collect()).unwrap_or_default();
        for lease in over {
            self.set_lease(lease.doc_id, None);
            self.docs.live.remove(&lease.doc_id);
            let mine = Some(lease.user_id) == me;
            self.notices.push(Notice::LeaseEnded { doc: lease.doc_id, mine });
        }
        cmds
    }

    /// One page's editing moves on: a frame due goes out, typed text is saved once the person
    /// paused (or left), and a page left with everything saved is let go.
    fn step_doc(&mut self, doc: Uuid, now: DateTime<Utc>) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        let live = self.conn() == &Conn::Live;
        let Some(me) = self.replica().map(|r| r.me) else { return cmds };
        let Some(e) = self.docs.editing.get_mut(&doc) else { return cmds };
        if e.held {
            return cmds;
        }
        // The text, to the others: the first frame takes the page.
        if live && e.frame_due && !e.leaving && e.frame_at.is_none_or(|at| now - at >= FRAME_EVERY) {
            e.frame_at = Some(now);
            e.frame_due = false;
            cmds.push(Cmd::Live(Live::DocFrame { doc_id: doc, user_id: me, content: e.text.clone(), until: None }));
            let other = self.replica().and_then(|r| editor(r, doc, now)).filter(|u| *u != me);
            if other.is_none() {
                self.set_lease(
                    doc,
                    Some(DocLease { doc_id: doc, user_id: me, until: now + Duration::seconds(LEASE_SECONDS) }),
                );
            }
        }
        let Some(e) = self.docs.editing.get_mut(&doc) else { return cmds };
        let paused = e.typed_at.is_none_or(|at| now - at >= AUTOSAVE_AFTER);
        let retry = e.retry_at.is_none_or(|at| now >= at);
        if live && e.dirty() && e.saving.is_none() && retry && (e.leaving || paused) {
            let op = Op::SaveDoc { id: doc, base_version: e.base, content: e.text.clone() };
            let text = e.text.clone();
            match self.begin(op, now) {
                Ok(cmd) => {
                    if let (Cmd::Perform { op, .. }, Some(e)) = (&cmd, self.docs.editing.get_mut(&doc)) {
                        e.saving = Some((*op, text));
                    }
                    cmds.push(cmd);
                }
                // The page went read-only (or away) here first: what was typed is kept for the person.
                Err(_) => {
                    let why = self.unsaved_why(doc);
                    if let Some(e) = self.docs.editing.remove(&doc) {
                        self.notices.push(Notice::DocUnsaved { doc, mine: e.text, why });
                        cmds.extend(self.let_go(doc, me));
                    }
                    return cmds;
                }
            }
        }
        let Some(e) = self.docs.editing.get(&doc) else { return cmds };
        if e.leaving && !e.dirty() && e.saving.is_none() {
            self.docs.editing.remove(&doc);
            cmds.extend(self.let_go(doc, me));
            self.revision += 1;
        }
        cmds
    }

    /// Lets go of a page this person holds.
    fn let_go(&mut self, doc: Uuid, me: Uuid) -> Vec<Cmd> {
        let held = self.replica().is_some_and(|r| r.leases.get(&doc).is_some_and(|l| l.user_id == me));
        if !held {
            return Vec::new();
        }
        self.set_lease(doc, None);
        if self.conn() == &Conn::Live {
            vec![Cmd::Live(Live::DocEdit { doc_id: doc, editing: false })]
        } else {
            Vec::new()
        }
    }

    /// Why typed text can't be saved here, in words.
    fn unsaved_why(&self, doc: Uuid) -> String {
        let Some(shown) = self.shown() else { return "The page can't be saved now.".into() };
        let Some(d) = shown.docs.get(&doc) else { return "The page is no longer there for you.".into() };
        let archived_project =
            d.project_id.and_then(|p| shown.projects.get(&p)).is_some_and(|p| p.archived_at.is_some());
        if archived_project {
            "This project is archived, so its pages are read-only.".into()
        } else if d.archived_at.is_some() {
            "This page was archived before your change was saved.".into()
        } else {
            "You can no longer change this page.".into()
        }
    }

    /// Sets who holds a page, in the replica and in what is shown (leases are live state, not
    /// changed by the changes on their way).
    pub(crate) fn set_lease(&mut self, doc: Uuid, lease: Option<DocLease>) {
        for snap in [self.replica.as_mut(), self.shown.as_mut()].into_iter().flatten() {
            match &lease {
                Some(l) => {
                    snap.leases.insert(doc, l.clone());
                }
                None => {
                    snap.leases.remove(&doc);
                }
            }
        }
        self.revision += 1;
    }

    /// A live frame about a page. Returns whether anything shown changed.
    pub(crate) fn on_doc_live(&mut self, live: &Live, now: DateTime<Utc>) -> Vec<Cmd> {
        let Some(me) = self.replica().map(|r| r.me) else { return Vec::new() };
        match live {
            Live::DocLease { doc_id, user_id: Some(user), until: Some(until) } => {
                self.set_lease(*doc_id, Some(DocLease { doc_id: *doc_id, user_id: *user, until: *until }));
                if self.docs.live.get(doc_id).is_some_and(|l| l.user != *user) {
                    self.docs.live.remove(doc_id);
                }
                self.taken(*doc_id, *user, me, now)
            }
            Live::DocLease { doc_id, .. } => {
                self.set_lease(*doc_id, None);
                self.docs.live.remove(doc_id);
                Vec::new()
            }
            Live::DocFrame { doc_id, user_id, content, until } => {
                let until = until.unwrap_or(now + Duration::seconds(LEASE_SECONDS));
                self.set_lease(*doc_id, Some(DocLease { doc_id: *doc_id, user_id: *user_id, until }));
                if *user_id != me {
                    self.docs.live.insert(*doc_id, LiveText { user: *user_id, content: content.clone() });
                }
                self.taken(*doc_id, *user_id, me, now)
            }
            _ => Vec::new(),
        }
    }

    /// Someone holds a page this person may be editing: if it's someone else, this person stops
    /// (what they typed is still saved, if the server takes it).
    fn taken(&mut self, doc: Uuid, holder: Uuid, me: Uuid, now: DateTime<Utc>) -> Vec<Cmd> {
        if holder == me {
            return Vec::new();
        }
        let Some(e) = self.docs.editing.get_mut(&doc) else { return Vec::new() };
        e.leaving = true;
        e.frame_due = false;
        self.revision += 1;
        self.step_doc(doc, now)
    }

    /// The server answered a save of this person's.
    pub(crate) fn doc_saved(&mut self, op: OpId, result: Result<(), &SdkError>, now: DateTime<Utc>) -> Vec<Cmd> {
        let Some((doc, _)) = self.docs.editing.iter().find(|(_, e)| e.saving.as_ref().is_some_and(|(o, _)| *o == op))
        else {
            return Vec::new();
        };
        let doc = *doc;
        let me = self.replica().map_or(Uuid::nil(), |r| r.me);
        let e = self.docs.editing.get_mut(&doc).expect("found above");
        let (_, sent) = e.saving.take().expect("found above");
        match result {
            Ok(()) => {
                e.saved = sent;
                e.base += 1;
                e.saved_any = true;
            }
            Err(err) if err.code() == Some("conflict") => {
                let details = err.details().cloned().unwrap_or_default();
                let theirs = details["content"].as_str().unwrap_or_default().to_string();
                let version = details["version"].as_i64().unwrap_or(e.base);
                let by = details["user_id"].as_str().and_then(|s| s.parse().ok());
                if theirs == sent || theirs == e.text {
                    // Its own save landed before (its answer was lost), or nothing differs.
                    e.saved = theirs;
                    e.base = version;
                    e.saved_any = true;
                } else {
                    e.held = true;
                    self.notices.push(Notice::DocConflict {
                        doc,
                        mine: e.text.clone(),
                        theirs,
                        theirs_version: version,
                        by,
                    });
                }
            }
            // Not reached: kept, and tried again in a while (and once the connection is back).
            Err(SdkError::Network(_) | SdkError::Tls(_)) => e.retry_at = Some(now + RETRY_AFTER),
            Err(err) => {
                let why = match err.code() {
                    Some("editing") => format!("{} Your change wasn't saved.", err),
                    _ => err.to_string(),
                };
                let e = self.docs.editing.remove(&doc).expect("found above");
                self.notices.push(Notice::DocUnsaved { doc, mine: e.text, why });
                self.revision += 1;
                return self.let_go(doc, me);
            }
        }
        self.revision += 1;
        self.step_doc(doc, now)
    }

    /// After the replica changed: pages being edited follow saves by others when nothing typed
    /// is waiting, and stop when they can't be edited any more.
    pub(crate) fn follow_docs(&mut self, now: DateTime<Utc>) -> Vec<Cmd> {
        let mut cmds = Vec::new();
        let docs: Vec<Uuid> = self.docs.editing.keys().copied().collect();
        for doc in docs {
            let (record, editable) = match self.shown() {
                Some(shown) => match shown.docs.get(&doc) {
                    Some(d) => (Some(d.clone()), level(shown, d) >= Level::Edit),
                    None => (None, false),
                },
                None => continue,
            };
            let Some(e) = self.docs.editing.get_mut(&doc) else { continue };
            if !editable {
                // A save on its way answers for itself; typed text not sent is kept for the person.
                e.leaving = true;
                if e.saving.is_none() && !e.held {
                    let e = self.docs.editing.remove(&doc).expect("here");
                    if e.dirty() {
                        let why = self.unsaved_why(doc);
                        self.notices.push(Notice::DocUnsaved { doc, mine: e.text, why });
                    }
                    let me = self.replica().map_or(Uuid::nil(), |r| r.me);
                    cmds.extend(self.let_go(doc, me));
                    self.revision += 1;
                }
                continue;
            }
            let Some(d) = record else { continue };
            // Someone else's save (or a restore): taken as the text when nothing typed waits.
            if d.version > e.base && e.saving.is_none() && !e.dirty() && !e.held {
                e.replace(d.content, d.version);
                self.revision += 1;
            }
            cmds.extend(self.step_doc(doc, now));
        }
        cmds
    }

    /// The connection dropped: who holds what, and what others type, are unknown until it is
    /// back (the server says again after `resume`).
    pub(crate) fn docs_offline(&mut self) {
        self.docs.live.clear();
        for snap in [self.replica.as_mut(), self.shown.as_mut()].into_iter().flatten() {
            snap.leases.clear();
        }
        for e in self.docs.editing.values_mut() {
            // The text goes out again with the next key, and is saved once back.
            e.frame_at = None;
            e.retry_at = None;
        }
    }

    /// Whether a change is a page save this person's editing sent.
    pub(crate) fn is_doc_save(&self, op: OpId) -> bool {
        self.docs.editing.values().any(|e| e.saving.as_ref().is_some_and(|(o, _)| *o == op))
    }

    /// Whether an event is about a page (to follow pages being edited after it).
    pub(crate) fn about_docs(kind: EventKind) -> bool {
        matches!(kind, EventKind::DocCreated | EventKind::DocUpdated | EventKind::DocContent | EventKind::DocDeleted)
    }
}
