//! Pages in the client: who may do what, the tree, and this person's editing: the text sent live,
//! autosave, the lease, and conflicts that keep both texts.
use chrono::{DateTime, Duration, Utc};
use ob_sdk::SdkError;
use ob_shared::access::Level;
use ob_shared::records::{DocLease, Snapshot};
use ob_shared::wire::Live;
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::docs::{self, SaveState, Settle};
use crate::ops::{NewDoc, Op};
use crate::store::{Cmd, Conn, Notice, Store, Update};

fn live(me: u128) -> Store {
    let mut s = Store::new();
    s.receive(Update::Snapshot(Box::new(docs_world(me))), t0());
    s.receive(Update::Status(Conn::Live), t0());
    s
}

fn ms(n: i64) -> DateTime<Utc> {
    t0() + Duration::milliseconds(n)
}

fn api_error(status: u16, code: &str, message: &str, details: serde_json::Value) -> SdkError {
    SdkError::from_status(status, &json!({"error": {"code": code, "message": message, "details": details}}).to_string())
}

/// The frames and saves among commands, in words.
fn sent(cmds: &[Cmd]) -> Vec<String> {
    cmds.iter()
        .map(|c| match c {
            Cmd::Live(Live::DocFrame { content, .. }) => format!("frame {content}"),
            Cmd::Live(Live::DocEdit { editing, .. }) => format!("edit {editing}"),
            Cmd::Perform { change: Op::SaveDoc { base_version, content, .. }, .. } => {
                format!("save v{base_version} {content}")
            }
            other => format!("{other:?}"),
        })
        .collect()
}

fn save_op(cmds: &[Cmd]) -> u64 {
    cmds.iter()
        .find_map(|c| match c {
            Cmd::Perform { op, change: Op::SaveDoc { .. } } => Some(*op),
            _ => None,
        })
        .expect("a save")
}

fn shown(s: &Store) -> &Snapshot {
    s.shown().unwrap()
}

fn level(s: &Store, n: u128) -> Level {
    docs::level(shown(s), &shown(s).docs[&uid(n)])
}

#[test]
fn guests_never_see_workspace_pages_and_project_pages_follow_the_project() {
    let owner = live(OWNER);
    assert_eq!(level(&owner, HANDBOOK), Level::Edit);
    assert_eq!(level(&owner, SPEC), Level::Edit, "managing edits");
    let guest = live(GUEST);
    assert!(!shown(&guest).docs.contains_key(&uid(HANDBOOK)));
    assert_eq!(level(&guest, PLAN), Level::Edit, "an editor on WEB");
    let viewer = live(VIEWER);
    assert_eq!(level(&viewer, PLAN), Level::View);
    assert_eq!(level(&viewer, HANDBOOK), Level::Edit, "a member edits workspace pages");

    // Making pages: guests not in the workspace; viewers not in the project.
    assert!(!docs::can_create(shown(&guest), None, None));
    assert!(docs::can_create(shown(&guest), Some(uid(WEB)), None));
    assert!(docs::can_create(shown(&viewer), None, Some(uid(HANDBOOK))));
    assert!(!docs::can_create(shown(&viewer), Some(uid(WEB)), None));
    assert!(!docs::can_create(shown(&owner), Some(uid(WEB)), Some(uid(HANDBOOK))), "a parent of another place");
    let mut viewer = viewer;
    let new = NewDoc { id: uid(9), project_id: Some(uid(WEB)), parent_id: None, title: "X".into(), content: "".into() };
    assert!(viewer.begin(Op::CreateDoc(new), t0()).is_err());
    assert!(viewer.begin(Op::SaveDoc { id: uid(PLAN), base_version: 1, content: "x".into() }, t0()).is_err());
}

#[test]
fn archived_pages_and_the_pages_of_archived_projects_are_read_only() {
    let mut s = live(OWNER);
    s.begin(Op::ArchiveDoc { id: uid(HANDBOOK) }, t0()).unwrap();
    assert!(shown(&s).docs[&uid(ONBOARDING)].archived_at.is_some(), "the pages under it too");
    assert_eq!(level(&s, HANDBOOK), Level::View);
    assert!(!s.start_editing(uid(HANDBOOK), t0()));
    assert!(s.begin(Op::RestoreDoc { id: uid(HANDBOOK) }, t0()).is_ok());
    assert!(shown(&s).docs[&uid(ONBOARDING)].archived_at.is_none());
    s.begin(Op::ArchiveProject { id: uid(WEB) }, t0()).unwrap();
    assert_eq!(level(&s, PLAN), Level::View);
    assert!(s.begin(Op::RestoreDoc { id: uid(PLAN) }, t0()).is_err());
    // Its managers keep managing it (to unarchive it), but no page is made in it.
    assert!(!docs::can_create(shown(&s), Some(uid(WEB)), None), "no page made in it, by its managers neither");
    let new = NewDoc { id: uid(9), project_id: Some(uid(WEB)), parent_id: None, title: "X".into(), content: "".into() };
    assert!(s.begin(Op::CreateDoc(new), t0()).is_err());
}

#[test]
fn the_tree_puts_children_under_their_parent_and_a_page_never_moves_below_itself() {
    let mut s = live(OWNER);
    let new =
        NewDoc { id: uid(9), project_id: None, parent_id: None, title: "  Team\nnotes ".into(), content: "".into() };
    s.begin(Op::CreateDoc(new), t0()).unwrap();
    let tree: Vec<(usize, String)> =
        docs::tree(shown(&s), None).into_iter().map(|(depth, d)| (depth, d.title.clone())).collect();
    assert_eq!(tree, vec![(0, "Handbook".into()), (1, "Onboarding".into()), (0, "Team notes".into())]);
    let handbook = shown(&s).docs[&uid(HANDBOOK)].clone();
    let parents: Vec<String> =
        docs::parents_for(shown(&s), &handbook).into_iter().map(|(_, d)| d.title.clone()).collect();
    assert_eq!(parents, vec!["Team notes"], "not itself, not the page under it");
    assert!(
        s.begin(Op::MoveDoc { id: uid(HANDBOOK), parent_id: Some(uid(ONBOARDING)), after: None, before: None }, t0())
            .is_err()
    );
    s.begin(Op::MoveDoc { id: uid(HANDBOOK), parent_id: Some(uid(9)), after: None, before: None }, t0()).unwrap();
    assert_eq!(docs::crumbs(shown(&s), &shown(&s).docs[&uid(ONBOARDING)]), vec!["Workspace", "Team notes", "Handbook"]);
    assert_eq!(docs::crumbs(shown(&s), &shown(&s).docs[&uid(PLAN)]), vec!["Website"]);
}

#[test]
fn typing_goes_out_at_most_every_250_ms_and_is_saved_700_ms_after_the_last_key() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    assert!(s.start_editing(doc, t0()));
    assert_eq!(s.doc_editing(doc).unwrap().state(true), SaveState::Unchanged);
    assert_eq!(sent(&s.type_doc(doc, "a".into(), ms(0))), vec!["frame a"], "the first key goes at once");
    // The first frame takes the page.
    assert_eq!(docs::editor(shown(&s), doc, ms(0)), Some(uid(MEMBER)));
    assert!(s.type_doc(doc, "ab".into(), ms(100)).is_empty(), "too soon after the last frame");
    assert!(s.tick(ms(200)).is_empty());
    assert_eq!(sent(&s.tick(ms(250))), vec!["frame ab"]);
    assert!(s.type_doc(doc, "abc".into(), ms(400)).is_empty());
    assert_eq!(sent(&s.tick(ms(500))), vec!["frame abc"]);
    assert!(s.tick(ms(1000)).is_empty(), "700 ms after the last key, not before");
    assert_eq!(s.doc_editing(doc).unwrap().state(true), SaveState::Saving);
    let cmds = s.tick(ms(1100));
    assert_eq!(sent(&cmds), vec!["save v1 abc"]);
    assert_eq!(shown(&s).docs[&doc].content, "abc", "shown at once");
    // One save at a time: typing on goes out, its save waits for the first one's answer.
    assert_eq!(sent(&s.type_doc(doc, "abcd".into(), ms(1200))), vec!["frame abcd"]);
    assert!(s.tick(ms(2000)).is_empty());
    let more = s.receive(Update::Done { op: save_op(&cmds), result: Ok(Some(11)) }, ms(2100));
    assert_eq!(sent(&more), vec!["save v2 abcd"], "based on the version the first save made");
    s.receive(Update::Done { op: save_op(&more), result: Ok(Some(12)) }, ms(2200));
    assert_eq!(s.doc_editing(doc).unwrap().state(true), SaveState::Saved(3));
}

#[test]
fn leaving_a_page_saves_what_is_left_then_lets_it_go() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    s.type_doc(doc, "draft".into(), ms(0));
    let cmds = s.stop_editing(doc, ms(10));
    assert_eq!(sent(&cmds), vec!["save v1 draft"], "at once, not after the pause");
    assert!(s.doc_editing(doc).is_none(), "the window is done with it");
    assert!(s.editing_any(), "the save is still on its way");
    let after = s.receive(Update::Done { op: save_op(&cmds), result: Ok(Some(11)) }, ms(50));
    assert_eq!(sent(&after), vec!["edit false"], "let go once saved");
    assert!(!s.editing_any());
    assert_eq!(docs::editor(shown(&s), doc, ms(60)), None);
    // Nothing typed: let go at once.
    s.start_editing(doc, ms(100));
    assert!(s.stop_editing(doc, ms(110)).is_empty(), "never held: nothing to let go");
    assert!(!s.editing_any());
}

#[test]
fn a_save_refused_because_someone_saved_meanwhile_keeps_both_texts() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    s.type_doc(doc, "mine".into(), ms(0));
    let cmds = s.tick(ms(700));
    let details = json!({ "content": "theirs", "version": 2, "user_id": uid(OWNER) });
    let err = api_error(409, "conflict", "Someone saved this page while your change was on its way.", details);
    s.receive(Update::Done { op: save_op(&cmds), result: Err(err) }, ms(800));
    let notices = s.take_notices();
    assert_eq!(
        notices,
        vec![Notice::DocConflict {
            doc,
            mine: "mine".into(),
            theirs: "theirs".into(),
            theirs_version: 2,
            by: Some(uid(OWNER))
        }]
    );
    assert!(s.tick(ms(5000)).is_empty(), "nothing is saved until the person settles it");
    let cmds = s.settle_conflict(doc, Settle::Both, "mine", "theirs", 2, ms(6000));
    assert_eq!(sent(&cmds), vec!["save v2 theirs\n\nmine"]);
    assert_eq!(s.doc_editing(doc).unwrap().text, "theirs\n\nmine");
    assert!(s.doc_editing(doc).unwrap().replaced > 0, "the editor shows it");

    // Keeping theirs drops this person's text and saves nothing.
    let mut s = live(MEMBER);
    s.start_editing(doc, t0());
    s.type_doc(doc, "mine".into(), ms(0));
    let cmds = s.tick(ms(700));
    let details = json!({ "content": "theirs", "version": 2, "user_id": uid(OWNER) });
    s.receive(Update::Done { op: save_op(&cmds), result: Err(api_error(409, "conflict", "x", details)) }, ms(800));
    assert!(s.settle_conflict(doc, Settle::Theirs, "mine", "theirs", 2, ms(900)).is_empty());
    let e = s.doc_editing(doc).unwrap();
    assert_eq!((e.text.as_str(), e.base, e.dirty()), ("theirs", 2, false));
}

#[test]
fn a_save_whose_answer_was_lost_is_not_a_conflict_with_itself() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    s.type_doc(doc, "mine".into(), ms(0));
    let first = s.tick(ms(700));
    // The answer never came.
    let lost = SdkError::Network("reset".into());
    assert!(s.receive(Update::Done { op: save_op(&first), result: Err(lost) }, ms(800)).is_empty());
    assert!(s.take_notices().is_empty(), "kept, to be saved again");
    assert!(s.tick(ms(900)).is_empty(), "not again at once");
    let again = s.tick(ms(2800));
    assert_eq!(sent(&again), vec!["save v1 mine"]);
    let details = json!({ "content": "mine", "version": 2, "user_id": uid(MEMBER) });
    s.receive(Update::Done { op: save_op(&again), result: Err(api_error(409, "conflict", "x", details)) }, ms(950));
    assert!(s.take_notices().is_empty());
    assert_eq!(s.doc_editing(doc).unwrap().state(true), SaveState::Saved(2));
}

#[test]
fn someone_else_taking_the_page_stops_this_person_and_keeps_what_they_typed() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    s.type_doc(doc, "mine".into(), ms(0));
    // The owner got there first: the frame didn't count.
    let until = ms(30_000);
    let cmds =
        s.receive(Update::Live(Live::DocLease { doc_id: doc, user_id: Some(uid(OWNER)), until: Some(until) }), ms(50));
    assert!(s.doc_editing(doc).is_none(), "out of the editor");
    // What was typed is still tried; the server decides.
    assert_eq!(sent(&cmds), vec!["save v1 mine"]);
    let err = api_error(409, "editing", "Maya Owner is editing this page.", json!({ "user_id": uid(OWNER) }));
    s.receive(Update::Done { op: save_op(&cmds), result: Err(err) }, ms(100));
    assert_eq!(
        s.take_notices(),
        vec![Notice::DocUnsaved {
            doc,
            mine: "mine".into(),
            why: "Maya Owner is editing this page. Your change wasn't saved.".into()
        }]
    );
    assert!(!s.editing_any());
    assert!(!s.start_editing(doc, ms(200)), "not while the owner edits");

    // Nothing typed: just out of the editor.
    let mut s = live(MEMBER);
    s.start_editing(doc, t0());
    let cmds =
        s.receive(Update::Live(Live::DocLease { doc_id: doc, user_id: Some(uid(OWNER)), until: Some(until) }), ms(50));
    assert!(cmds.is_empty());
    assert!(!s.editing_any());
}

#[test]
fn others_typing_shows_until_their_lease_ends() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    let frame =
        Live::DocFrame { doc_id: doc, user_id: uid(OWNER), content: "Live text".into(), until: Some(ms(30_000)) };
    s.receive(Update::Live(frame), ms(0));
    assert_eq!(s.live_text(doc, ms(10)).unwrap().content, "Live text");
    assert_eq!(docs::editor(shown(&s), doc, ms(10)), Some(uid(OWNER)));
    assert!(!s.start_editing(doc, ms(10)));
    // Their lease ends: the saved text shows again.
    s.receive(Update::Live(Live::DocLease { doc_id: doc, user_id: None, until: None }), ms(20));
    assert!(s.live_text(doc, ms(20)).is_none());
    assert!(s.start_editing(doc, ms(30)));
    s.stop_editing(doc, ms(40));
    // Or it runs out.
    let frame = Live::DocFrame { doc_id: doc, user_id: uid(OWNER), content: "More".into(), until: Some(ms(30_000)) };
    s.receive(Update::Live(frame), ms(50));
    s.take_notices();
    s.tick(ms(29_999));
    assert!(s.take_notices().is_empty());
    s.tick(ms(30_000));
    assert_eq!(s.take_notices(), vec![Notice::LeaseEnded { doc, mine: false }]);
    assert!(s.live_text(doc, ms(30_001)).is_none());
    assert_eq!(docs::editor(shown(&s), doc, ms(30_001)), None);
}

#[test]
fn this_persons_lease_runs_out_30_s_after_their_last_frame() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    let cmds = s.type_doc(doc, "a".into(), ms(0));
    assert_eq!(sent(&cmds), vec!["frame a"]);
    let save = s.tick(ms(700));
    s.receive(Update::Done { op: save_op(&save), result: Ok(Some(11)) }, ms(800));
    s.tick(ms(29_999));
    assert!(s.take_notices().is_empty());
    s.tick(ms(30_000));
    assert_eq!(s.take_notices(), vec![Notice::LeaseEnded { doc, mine: true }]);
    // Typing again takes it again.
    assert_eq!(sent(&s.type_doc(doc, "ab".into(), ms(31_000))), vec!["frame ab"]);
    assert_eq!(docs::editor(shown(&s), doc, ms(31_000)), Some(uid(MEMBER)));
}

#[test]
fn offline_typed_text_is_kept_and_saved_once_back() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    s.type_doc(doc, "a".into(), ms(0));
    s.receive(Update::Status(Conn::Offline { reason: "gone".into(), retry_in_secs: 1 }), ms(100));
    assert!(s.tick(ms(2000)).is_empty(), "nothing goes while offline");
    assert_eq!(s.doc_editing(doc).unwrap().state(false), SaveState::Waiting);
    assert_eq!(docs::editor(shown(&s), doc, ms(2000)), None, "who holds what is unknown offline");
    let cmds = s.receive(Update::Status(Conn::Live), ms(3000));
    assert_eq!(sent(&cmds), vec!["save v1 a"]);
}

#[test]
fn someone_elses_save_is_followed_when_nothing_typed_waits() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    let mut theirs = shown(&s).docs[&doc].clone();
    theirs.content = "Their text".into();
    theirs.version = 2;
    s.receive(Update::Event(Box::new(doc_event(11, OWNER, "doc.content", &theirs))), ms(10));
    let e = s.doc_editing(doc).unwrap();
    assert_eq!((e.text.as_str(), e.base, e.replaced), ("Their text", 2, 1));
    // With typed text waiting, it stays, and its save will conflict (keeping both).
    s.type_doc(doc, "Their text, mine".into(), ms(20));
    theirs.content = "Their newer text".into();
    theirs.version = 3;
    s.receive(Update::Event(Box::new(doc_event(12, OWNER, "doc.content", &theirs))), ms(30));
    let e = s.doc_editing(doc).unwrap();
    assert_eq!((e.text.as_str(), e.base), ("Their text, mine", 2));
    assert_eq!(sent(&s.tick(ms(800))), vec!["save v2 Their text, mine"]);
}

/// Someone else's newer text, taken after this person's own save, is not this person's save: the
/// page shows its version ("v3"), not "Saved · v3".
#[test]
fn after_someone_elses_save_the_state_is_their_version_not_saved_by_this_person() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    s.type_doc(doc, "Mine".into(), ms(0));
    let cmds = s.tick(ms(800));
    s.receive(Update::Done { op: save_op(&cmds), result: Ok(Some(11)) }, ms(900));
    assert_eq!(s.doc_editing(doc).unwrap().state(true), SaveState::Saved(2));
    let mut theirs = shown(&s).docs[&doc].clone();
    theirs.content = "Their text".into();
    theirs.version = 3;
    s.receive(Update::Event(Box::new(doc_event(12, OWNER, "doc.content", &theirs))), ms(40_000));
    let e = s.doc_editing(doc).unwrap();
    assert_eq!((e.text.as_str(), e.base), ("Their text", 3));
    assert_eq!(e.state(true), SaveState::Unchanged, "shown as the page's version");
    // Typing on and saving makes it this person's save again.
    s.type_doc(doc, "Their text, mine".into(), ms(41_000));
    let cmds = s.tick(ms(42_000));
    assert_eq!(sent(&cmds), vec!["save v3 Their text, mine"]);
    s.receive(Update::Done { op: save_op(&cmds), result: Ok(Some(13)) }, ms(42_100));
    assert_eq!(s.doc_editing(doc).unwrap().state(true), SaveState::Saved(4));
}

#[test]
fn a_page_archived_while_typing_stops_the_editor_and_keeps_the_text() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    s.start_editing(doc, t0());
    s.type_doc(doc, "unsaved".into(), ms(0));
    let mut archived = shown(&s).docs[&doc].clone();
    archived.archived_at = Some(ms(10));
    s.receive(Update::Event(Box::new(doc_event(11, OWNER, "doc.updated", &archived))), ms(10));
    assert!(!s.editing_any());
    assert_eq!(
        s.take_notices(),
        vec![Notice::DocUnsaved {
            doc,
            mine: "unsaved".into(),
            why: "This page was archived before your change was saved.".into()
        }]
    );
}

#[test]
fn pages_and_work_items_that_mention_a_page_are_found_here() {
    let mut snap = docs_world(MEMBER);
    let handbook = uid(HANDBOOK);
    let mention = ob_shared::chat::doc_mention(handbook, "Handbook");
    snap.docs.get_mut(&uid(PLAN)).unwrap().content = format!("See {mention}");
    snap.tasks.get_mut(&uid(11)).unwrap().notes = format!("Per {mention}");
    snap.tasks.get_mut(&uid(12)).unwrap().notes = format!("`{}`", handbook);
    let (pages, tasks) = docs::mentioning_doc(&snap, handbook);
    assert_eq!(pages.iter().map(|d| d.id).collect::<Vec<Uuid>>(), vec![uid(PLAN)]);
    assert_eq!(tasks.iter().map(|t| t.id).collect::<Vec<Uuid>>(), vec![uid(11)]);
    // And the pages that mention a work item.
    snap.docs.get_mut(&uid(ONBOARDING)).unwrap().content = "Start with @WEB-1".into();
    let header = snap.tasks[&uid(11)].clone();
    let pages: Vec<Uuid> = docs::pages_mentioning_task(&snap, &header).iter().map(|d| d.id).collect();
    assert_eq!(pages, vec![uid(ONBOARDING)]);
}

#[test]
fn both_texts_are_theirs_then_a_blank_line_then_mine() {
    assert_eq!(docs::both("theirs\n", "mine"), "theirs\n\nmine");
    assert_eq!(docs::both("", "mine"), "mine");
    let lease = DocLease { doc_id: uid(1), user_id: uid(2), until: ms(10) };
    assert_eq!(ob_shared::docs::holder(Some(&lease), ms(9)), Some(uid(2)));
}

#[test]
fn at_offers_pages_this_person_can_see_near_ones_first_after_people_and_work_items() {
    use crate::chat::{self, SUGGEST_PAGES, Suggestion};
    let mut snap = docs_world(MEMBER);
    let pages = |snap: &Snapshot, near: Option<u128>, q: &str| -> Vec<Suggestion> {
        chat::suggestions(snap, &[], near.map(uid), q).into_iter().filter(|s| matches!(s, Suggestion::Doc(_))).collect()
    };
    // Near the project first, then the newest; at most three.
    snap.docs.get_mut(&uid(ONBOARDING)).unwrap().updated_at = t0() + Duration::minutes(5);
    assert_eq!(
        pages(&snap, Some(WEB), ""),
        [Suggestion::Doc(uid(PLAN)), Suggestion::Doc(uid(ONBOARDING)), Suggestion::Doc(uid(HANDBOOK))]
    );
    assert_eq!(SUGGEST_PAGES, 3);
    // By title, folding case and Arabic forms; never by the text.
    assert_eq!(pages(&snap, None, "launch"), [Suggestion::Doc(uid(PLAN))]);
    assert!(pages(&snap, None, "how we work").is_empty());
    // Pages come after people and work items.
    let all = chat::suggestions(&snap, &[], None, "");
    let first_page = all.iter().position(|s| matches!(s, Suggestion::Doc(_))).unwrap();
    assert!(all[first_page..].iter().all(|s| matches!(s, Suggestion::Doc(_))));
    // Archived pages are not offered; a guest has only their projects' pages.
    snap.docs.get_mut(&uid(PLAN)).unwrap().archived_at = Some(t0());
    assert!(pages(&snap, None, "launch").is_empty());
    assert_eq!(pages(&docs_world(GUEST), None, ""), [Suggestion::Doc(uid(PLAN))]);

    // Picking writes the title, which stands for the page.
    let snap = docs_world(MEMBER);
    let (text, named) = chat::insertion(&snap, Suggestion::Doc(uid(PLAN))).unwrap();
    assert_eq!(text, "@Launch plan");
    assert_eq!(named.unwrap().stored, ob_shared::chat::doc_mention(uid(PLAN), "Launch plan"));
}

#[test]
fn a_pages_history_and_its_mentions_are_read_from_the_server() {
    use crate::calls::Call;
    let doc = uid(PLAN);
    let revisions = Call::DocRevisions { doc }.request_in(uid(1));
    assert_eq!(
        (revisions.method.as_str(), revisions.path.as_str()),
        ("GET", format!("/docs/{doc}/revisions").as_str())
    );
    let mentions = Call::DocMentions { doc }.request_in(uid(1));
    assert_eq!((mentions.method.as_str(), mentions.path.as_str()), ("GET", format!("/docs/{doc}/mentions").as_str()));
}

#[test]
fn each_start_of_editing_has_its_own_number() {
    let mut s = live(MEMBER);
    let doc = uid(HANDBOOK);
    assert!(s.start_editing(doc, t0()));
    let first = s.doc_editing(doc).unwrap().run;
    assert!(s.start_editing(doc, t0()), "starting again while editing keeps the same one");
    assert_eq!(s.doc_editing(doc).unwrap().run, first);
    s.stop_editing(doc, t0());
    assert!(s.doc_editing(doc).is_none());
    assert!(s.start_editing(doc, ms(10)));
    assert_ne!(s.doc_editing(doc).unwrap().run, first, "a new start");
}
