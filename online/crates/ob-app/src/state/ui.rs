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

    /// Time passes: old toasts go, and accepted changes whose event never came are dropped.
    pub fn tick(&mut self, now: DateTime<Utc>) {
        self.toasts.retain(|t| now - t.at < TOAST_FOR);
        self.store.tick(now);
    }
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
}
