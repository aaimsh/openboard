use chrono::Duration;
use ob_sdk::SdkError;
use ob_shared::records::{AccessChange, Snapshot};
use serde_json::json;

use super::*;
use crate::ops::{NewTask, Op, TaskPatch};
use crate::store::{Cmd, Conn, Notice, Refusal, Store, Update};

fn live(me: u128) -> Store {
    let mut s = Store::new();
    s.receive(Update::Snapshot(Box::new(world(me))), t0());
    s.receive(Update::Status(Conn::Live), t0());
    s
}

fn rename(id: u128, title: &str) -> Op {
    Op::UpdateTask { id: uid(id), patch: TaskPatch { title: Some(title.into()), ..Default::default() } }
}

fn op_id(cmd: &Cmd) -> u64 {
    match cmd {
        Cmd::Perform { op, .. } => *op,
        other => panic!("expected a perform, got {other:?}"),
    }
}

fn title(s: &Store, id: u128) -> String {
    s.shown().unwrap().tasks[&uid(id)].title.clone()
}

fn server_copy(s: &Store, id: u128, title: &str) -> ob_shared::records::TaskRecord {
    let mut t = s.replica().unwrap().tasks[&uid(id)].clone();
    t.title = title.into();
    t
}

fn api_error(status: u16, code: &str, details: serde_json::Value) -> SdkError {
    SdkError::from_status(status, &json!({"error": {"code": code, "message": "No.", "details": details}}).to_string())
}

#[test]
fn a_change_shows_at_once_and_stays_until_its_event_arrives() {
    let mut s = live(OWNER);
    let cmd = s.begin(rename(11, "Header v2"), t0()).unwrap();
    assert_eq!(title(&s, 11), "Header v2", "shown before the server answers");
    assert_eq!(s.replica().unwrap().tasks[&uid(11)].title, "Header", "the replica is the server's");
    s.receive(Update::Done { op: op_id(&cmd), result: Ok(Some(11)) }, t0());
    assert_eq!(title(&s, 11), "Header v2", "accepted but its event is still on the way: no flicker back");
    let ev = event(11, OWNER, "task.updated", server_copy(&s, 11, "Header v2"));
    s.receive(Update::Event(Box::new(ev)), t0());
    assert_eq!(s.pending_count(), 0);
    assert_eq!(s.shown(), s.replica());
}

#[test]
fn an_event_that_beats_the_answer_also_settles_the_change() {
    let mut s = live(OWNER);
    let cmd = s.begin(rename(11, "Header v2"), t0()).unwrap();
    let ev = event(11, OWNER, "task.updated", server_copy(&s, 11, "Header v2"));
    s.receive(Update::Event(Box::new(ev)), t0());
    assert_eq!(s.pending_count(), 1, "kept until the answer comes");
    s.receive(Update::Done { op: op_id(&cmd), result: Ok(Some(11)) }, t0());
    assert_eq!(s.pending_count(), 0);
    assert_eq!(title(&s, 11), "Header v2");
}

#[test]
fn a_change_that_wrote_no_event_settles_with_its_answer() {
    let mut s = live(OWNER);
    let cmd = s.begin(rename(11, "Header"), t0()).unwrap();
    s.receive(Update::Done { op: op_id(&cmd), result: Ok(None) }, t0());
    assert_eq!(s.pending_count(), 0);
}

#[test]
fn only_the_changes_own_event_settles_it() {
    let mut s = live(OWNER);
    // Someone else's older event about the same task does not undo my accepted change.
    let mine = s.begin(rename(11, "Mine"), t0()).unwrap();
    s.receive(Update::Done { op: op_id(&mine), result: Ok(Some(12)) }, t0());
    let theirs = event(11, MEMBER, "task.updated", server_copy(&s, 11, "Theirs"));
    s.receive(Update::Event(Box::new(theirs)), t0());
    assert_eq!(title(&s, 11), "Mine", "my change is newer than theirs");
    // My earlier change's event does not settle my later change to the same task.
    let later = s.begin(rename(11, "Mine again"), t0()).unwrap();
    let ev = event(12, OWNER, "task.updated", server_copy(&s, 11, "Mine"));
    s.receive(Update::Event(Box::new(ev)), t0());
    assert_eq!(s.pending_count(), 1);
    s.receive(Update::Done { op: op_id(&later), result: Ok(Some(13)) }, t0());
    assert_eq!(title(&s, 11), "Mine again", "its own event (13) has not come yet");
    let ev = event(13, OWNER, "task.updated", server_copy(&s, 11, "Mine again"));
    s.receive(Update::Event(Box::new(ev)), t0());
    assert_eq!(s.pending_count(), 0);
    assert_eq!(title(&s, 11), "Mine again");
}

#[test]
fn a_refused_change_is_taken_back_with_a_notice() {
    let mut s = live(OWNER);
    let cmd = s.begin(rename(11, "Nope"), t0()).unwrap();
    s.receive(Update::Done { op: op_id(&cmd), result: Err(api_error(422, "invalid", json!(null))) }, t0());
    assert_eq!(title(&s, 11), "Header");
    assert_eq!(s.take_notices(), vec![Notice::Refused { message: "No.".into() }]);
    assert!(s.take_notices().is_empty(), "each notice is told once");
}

#[test]
fn a_notes_conflict_keeps_both_texts() {
    let mut s = live(OWNER);
    let patch = TaskPatch { notes: Some("my text".into()), notes_version: Some(0), ..Default::default() };
    let cmd = s.begin(Op::UpdateTask { id: uid(11), patch }, t0()).unwrap();
    let err = api_error(409, "notes_conflict", json!({"notes": "their text", "notes_version": 3}));
    s.receive(Update::Done { op: op_id(&cmd), result: Err(err) }, t0());
    assert_eq!(
        s.take_notices(),
        vec![Notice::NotesConflict {
            task: uid(11),
            mine: "my text".into(),
            theirs: "their text".into(),
            theirs_version: 3
        }]
    );
}

#[test]
fn nothing_can_be_changed_offline_or_before_loading() {
    let mut s = Store::new();
    assert_eq!(s.begin(rename(11, "x"), t0()), Err(Refusal::NotLoaded));
    s.receive(Update::Snapshot(Box::new(world(OWNER))), t0());
    assert_eq!(s.begin(rename(11, "x"), t0()), Err(Refusal::Offline), "connecting is not live yet");
    s.receive(Update::Status(Conn::Live), t0());
    s.receive(Update::Status(Conn::Offline { reason: "dropped".into(), retry_in_secs: 2 }), t0());
    assert!(!s.writable());
    assert_eq!(s.begin(rename(11, "x"), t0()), Err(Refusal::Offline));
    assert_eq!(title(&s, 11), "Header", "the last state stays shown, read-only");
}

#[test]
fn a_viewer_is_refused_before_anything_is_sent() {
    let mut s = live(VIEWER);
    assert_eq!(s.begin(rename(11, "x"), t0()), Err(Refusal::NotAllowed));
    let pin = Op::Pin { project_id: uid(WEB), kind: ob_shared::model::PinKind::Task, item_id: uid(11) };
    assert!(s.begin(pin, t0()).is_ok(), "anyone who can view a project can pin from it");
    let mut s = live(GUEST);
    let project = Op::CreateProject(crate::ops::NewProject {
        id: uid(500),
        name: "Mine".into(),
        key: String::new(),
        visibility: Visibility::Open,
        color: "blue".into(),
    });
    assert_eq!(s.begin(project, t0()), Err(Refusal::NotAllowed), "guests don't create projects");
    let mut s = live(MEMBER);
    assert_eq!(s.begin(Op::ArchiveProject { id: uid(WEB) }, t0()), Err(Refusal::NotAllowed), "editors don't archive");
}

#[test]
fn an_accepted_change_whose_event_never_comes_is_dropped_later() {
    let mut s = live(OWNER);
    let cmd = s.begin(rename(11, "Header v2"), t0()).unwrap();
    s.receive(Update::Done { op: op_id(&cmd), result: Ok(Some(50)) }, t0());
    s.tick(t0() + Duration::seconds(5));
    assert_eq!(s.pending_count(), 1);
    s.tick(t0() + Duration::seconds(16));
    assert_eq!(s.pending_count(), 0);
}

#[test]
fn a_reload_settles_accepted_changes_it_contains_and_keeps_unanswered_ones() {
    let mut s = live(OWNER);
    let a = s.begin(rename(11, "A"), t0()).unwrap();
    s.begin(rename(12, "B"), t0()).unwrap();
    s.receive(Update::Done { op: op_id(&a), result: Ok(Some(15)) }, t0());
    let mut snap: Snapshot = world(OWNER);
    snap.tasks.get_mut(&uid(11)).unwrap().title = "A".into();
    snap.head_seq = 40;
    s.receive(Update::Snapshot(Box::new(snap)), t0());
    assert_eq!(s.pending_count(), 1);
    assert_eq!(title(&s, 11), "A");
    assert_eq!(title(&s, 12), "B", "still on its way");
}

#[test]
fn a_new_task_shows_on_top_of_its_lane_without_a_number() {
    let mut s = live(MEMBER);
    let new = NewTask {
        id: uid(77),
        project_id: uid(WEB),
        lane_id: uid(TODO),
        title: "  Contact form ".into(),
        notes: String::new(),
        kind: TaskKind::Feature,
        priority: Priority::High,
        due_date: None,
        module_id: None,
        label_ids: vec![],
        assignee_id: Some(uid(MEMBER)),
        on_top: true,
    };
    let cmd = s.begin(Op::CreateTask(new), t0()).unwrap();
    let shown = s.shown().unwrap();
    let board = crate::query::board(shown, uid(WEB), &Default::default(), None);
    let todo: Vec<&str> = board[1].cards.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(todo, ["Contact form", "Header", "Footer"]);
    assert_eq!(crate::query::task_ref(shown, &shown.tasks[&uid(77)]), "WEB-…");
    let Cmd::Perform { change, .. } = cmd else { panic!() };
    let req = change.request_in(uid(9));
    assert_eq!(req.path, format!("/projects/{}/tasks", uid(WEB)));
    let body = req.body.unwrap();
    assert_eq!(body["id"], json!(uid(77)), "the client makes the id, so a retry can't create it twice");
    assert!(body.get("project_id").is_none());
}

#[test]
fn a_move_lands_between_its_anchors_and_sends_anchors_not_indexes() {
    let mut s = live(OWNER);
    let op = Op::MoveTask { id: uid(14), lane_id: uid(TODO), after: Some(uid(11)), before: Some(uid(12)) };
    let Cmd::Perform { change, .. } = s.begin(op, t0()).unwrap() else { panic!() };
    let board = crate::query::board(s.shown().unwrap(), uid(WEB), &Default::default(), None);
    let todo: Vec<&str> = board[1].cards.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(todo, ["Header", "Logo", "Footer"]);
    assert!(board[3].cards.is_empty());
    let body = change.request().body.unwrap();
    assert_eq!(body, json!({"lane_id": uid(TODO), "after": uid(11), "before": uid(12)}));
}

#[test]
fn granted_access_asks_for_the_bundle_and_an_import_asks_for_a_reload() {
    let mut s = live(GUEST);
    let grant =
        event(11, OWNER, "access.project_granted", AccessChange { user_id: uid(GUEST), project_id: uid(SECRET) });
    assert_eq!(s.receive(Update::Event(Box::new(grant)), t0()), vec![Cmd::FetchBundle(uid(SECRET))]);
    let import = event(12, OWNER, "import.done", json!({}));
    assert_eq!(s.receive(Update::Event(Box::new(import)), t0()), vec![Cmd::Reload]);
    let old = event(5, OWNER, "task.deleted", json!({"id": uid(11)}));
    assert!(s.receive(Update::Event(Box::new(old)), t0()).is_empty());
    assert!(s.shown().unwrap().tasks.contains_key(&uid(11)), "an event already applied is ignored");
}
