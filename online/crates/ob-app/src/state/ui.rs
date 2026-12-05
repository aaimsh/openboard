//! The window's state: the client store, where the window is, what is open over it, the
//! board filters and the toasts. No GPUI here, so its rules are tested as plain functions; the
//! views hold it in an entity and re-render when it changes.
use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ob_client::calls::{AUDIT_PAGE, AuditRow, Call, CallId, MadeLink, SessionRow, invite_link, reset_link};
use ob_client::ops::Op;
use ob_client::query::Filter;
use ob_client::store::{Cmd, Notice, Store, Update, error_text};
use ob_sdk::SdkError;
use ob_shared::records::MessageRecord;
use serde::de::DeserializeOwned;
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

use super::nav::View;
use super::overlay::{Overlay, Overlays};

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
    task_mentions: Option<TaskMentions>,
}

/// The messages that mention a work item, read from the server while its sheet is open (the
/// window keeps only the messages of channels it opened), and read again when messages change.
#[derive(Debug)]
struct TaskMentions {
    task: Uuid,
    /// None until the first answer.
    messages: Option<Vec<MessageRecord>>,
    /// The store's message event count when last asked.
    asked_at: u64,
    asking: bool,
}

impl Ui {
    pub fn new() -> Self {
        Self::default()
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
        for cmd in self.store.receive(update, now) {
            self.send(cmd);
        }
        for notice in self.store.take_notices() {
            match notice {
                Notice::Refused { message } => self.toast(message, now),
                Notice::NotesConflict { task, mine, theirs, theirs_version } => {
                    self.overlays.open(Overlay::NotesConflict { task, mine, theirs, theirs_version })
                }
            }
        }
        self.follow_chat(now);
        self.follow_mentions();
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
        self.task_mentions = Some(TaskMentions { task, messages: None, asked_at: 0, asking: false });
        self.ask_task_mentions();
    }

    /// The messages that mention `task`, once read; newest first.
    pub fn task_mentions(&self, task: Uuid) -> Option<&[MessageRecord]> {
        self.task_mentions.as_ref().filter(|m| m.task == task)?.messages.as_deref()
    }

    fn ask_task_mentions(&mut self) {
        let events = self.store.message_events();
        let Some(m) = &mut self.task_mentions else { return };
        m.asked_at = events;
        let task = m.task;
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
        let Some(m) = &self.task_mentions else { return };
        if self.overlays.current() != Some(&Overlay::Task(m.task)) {
            self.task_mentions = None;
        } else if !m.asking && m.asked_at != self.store.message_events() {
            self.ask_task_mentions();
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
        self.view = view;
        self.overlays.close();
        match self.view() {
            View::Audit => self.load_audit(false),
            View::Account => {
                self.password_error = None;
                self.call(Call::Sessions);
            }
            View::Channel(channel) => self.open_channel(channel, Utc::now()),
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
            Call::TaskMentions { task } => {
                let Some(m) = self.task_mentions.as_mut().filter(|m| m.task == task) else { return };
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
    /// that stopped goes, and the open channel is read once it shows again (an overlay closed).
    pub fn tick(&mut self, now: DateTime<Utc>) {
        self.toasts.retain(|t| now - t.at < TOAST_FOR);
        self.store.tick(now);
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
    use ob_client::fixtures::{MEMBER, OWNER, t0, uid, world};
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
}
