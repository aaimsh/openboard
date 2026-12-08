//! M7 in the client: the API token calls, and knowing when everything typed has reached the
//! server (leaving waits for it).
use chrono::Duration;
use ob_sdk::SdkError;
use ob_shared::model::TokenScope;
use serde_json::json;

use super::*;
use crate::calls::Call;
use crate::ops::{Op, TaskPatch};
use crate::store::{Cmd, Conn, Store, Update};

fn live(snap: ob_shared::records::Snapshot) -> Store {
    let mut s = Store::new();
    s.receive(Update::Snapshot(Box::new(snap)), t0());
    s.receive(Update::Status(Conn::Live), t0());
    s
}

fn op_id(cmd: &Cmd) -> u64 {
    match cmd {
        Cmd::Perform { op, .. } => *op,
        other => panic!("not a change: {other:?}"),
    }
}

fn rename(id: u128, title: &str) -> Op {
    Op::UpdateTask { id: uid(id), patch: TaskPatch { title: Some(title.into()), ..Default::default() } }
}

#[test]
fn api_token_calls_ask_the_workspace_and_a_missing_expiry_means_never() {
    let ws = uid(9);
    let cases: Vec<(Call, &str, String, Option<serde_json::Value>)> = vec![
        (Call::ApiTokens, "GET", format!("/workspaces/{ws}/api-tokens"), None),
        (
            Call::MakeApiToken {
                name: "Claude on my laptop".into(),
                scope: TokenScope::Write,
                expires_in_days: Some(90),
            },
            "POST",
            format!("/workspaces/{ws}/api-tokens"),
            Some(json!({ "name": "Claude on my laptop", "scope": "write", "expires_in_days": 90 })),
        ),
        (
            Call::MakeApiToken { name: "Reports".into(), scope: TokenScope::Read, expires_in_days: None },
            "POST",
            format!("/workspaces/{ws}/api-tokens"),
            // The server reads null as "never"; leaving it out would mean its default, 90 days.
            Some(json!({ "name": "Reports", "scope": "read", "expires_in_days": null })),
        ),
        (Call::RevokeApiToken { id: uid(5) }, "DELETE", format!("/workspaces/{ws}/api-tokens/{}", uid(5)), None),
    ];
    for (call, method, path, body) in cases {
        let req = call.request_in(ws);
        assert_eq!((req.method.as_str(), req.path.clone(), req.body), (method, path, body), "{call:?}");
    }
}

#[test]
fn everything_is_saved_once_each_change_is_answered_and_no_page_text_waits() {
    let mut s = live(world(MEMBER));
    assert!(s.all_saved(), "nothing changed yet");
    let cmd = s.begin(rename(11, "Header v2"), t0()).unwrap();
    assert!(!s.all_saved(), "on its way");
    s.receive(Update::Done { op: op_id(&cmd), result: Ok(Some(11)) }, t0());
    assert!(s.all_saved(), "the server took it: saved, though its event hasn't come yet");

    // A refusal is an answer too: the change was taken back and the person told.
    let cmd = s.begin(rename(12, "Footer v2"), t0()).unwrap();
    let refusal =
        SdkError::from_status(403, &json!({ "error": { "code": "forbidden", "message": "No." } }).to_string());
    s.receive(Update::Done { op: op_id(&cmd), result: Err(refusal) }, t0());
    assert!(s.all_saved());

    // A page: typed text waits for its autosave, then for the save's answer.
    let mut s = live(docs_world(MEMBER));
    assert!(s.start_editing(uid(HANDBOOK), t0()));
    assert!(s.all_saved(), "editing, nothing typed");
    s.type_doc(uid(HANDBOOK), "# Handbook\n\nHow we work. Now.".into(), t0());
    assert!(!s.all_saved(), "typed, not saved");
    let cmds = s.stop_editing(uid(HANDBOOK), t0());
    let save = cmds.iter().find(|c| matches!(c, Cmd::Perform { change: Op::SaveDoc { .. }, .. })).expect("saved now");
    assert!(!s.all_saved(), "the save is on its way");
    s.receive(Update::Done { op: op_id(save), result: Ok(Some(11)) }, t0());
    assert!(s.all_saved());

    // Offline, typed page text is kept to save once back: not saved.
    let mut s = live(docs_world(MEMBER));
    s.start_editing(uid(HANDBOOK), t0());
    s.type_doc(uid(HANDBOOK), "Offline words".into(), t0());
    s.receive(Update::Status(Conn::Offline { reason: "gone".into(), retry_in_secs: 1 }), t0());
    s.tick(t0() + Duration::seconds(5));
    assert!(!s.all_saved());
}

#[test]
fn saving_now_saves_each_pages_typed_text_without_waiting_for_the_pause() {
    let mut s = live(docs_world(MEMBER));
    s.start_editing(uid(HANDBOOK), t0());
    s.type_doc(uid(HANDBOOK), "Now.".into(), t0());
    let cmds = s.save_all_now(t0());
    let saves: Vec<&Op> = cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Perform { change, .. } => Some(change),
            _ => None,
        })
        .collect();
    assert_eq!(saves, [&Op::SaveDoc { id: uid(HANDBOOK), base_version: 1, content: "Now.".into() }]);
    assert!(s.save_all_now(t0()).is_empty(), "the save is on its way: not twice");
    assert!(s.doc_editing(uid(HANDBOOK)).is_none(), "the page is let go once saved");
}

#[test]
fn a_page_left_offline_is_edited_again_when_the_person_stays_its_typed_text_kept() {
    let mut s = live(docs_world(MEMBER));
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    s.type_doc(doc, "Offline words".into(), t0());
    s.receive(Update::Status(Conn::Offline { reason: "gone".into(), retry_in_secs: 1 }), t0());
    assert!(s.save_all_now(t0()).is_empty(), "nothing goes while offline");
    assert!(s.doc_editing(doc).is_none(), "being left, its text kept to save once back");
    assert!(s.start_editing(doc, t0()), "the person stayed: edited again, offline too");
    let e = s.doc_editing(doc).expect("edited");
    assert_eq!((e.text.as_str(), e.dirty()), ("Offline words", true));
    assert!(!s.start_editing(uid(ONBOARDING), t0()), "a page not being edited isn't taken up offline");
}
