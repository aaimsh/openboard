//! The page screens, driven like a person would on a real window: the sidebar's pages, a project's
//! Docs tab, a page with its editor beside the formatted text, someone else editing it, New Page,
//! History and Restore, a save that conflicted, Move, archive and restore, `@` offering pages, page
//! chips, where a page is mentioned, and the command bar's pages and page commands. Quit and closing
//! the window save what is being typed first (M7).
mod common;

use chrono::{Duration, Utc};
use common::screen::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, FontWeight, point, px, size};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::ui::{Leave, Stuck};
use ob_app::text::field::{FIELD_ROOM, text_width};
use ob_app::views::actions::COMMANDS;
use ob_app::views::chat::Picker;
use ob_app::views::palette::{self, Item};
use ob_client::calls::Call;
use ob_client::chat::Suggestion;
use ob_client::fixtures::*;
use ob_client::ops::Op;
use ob_client::store::{Conn, Update};
use ob_sdk::SdkError;
use ob_shared::chat::doc_mention;
use ob_shared::records::Snapshot;
use ob_shared::wire::Live;
use serde_json::json;

fn page_at(me: u128, doc: u128) -> Screen {
    open(me, docs_world(me), View::Doc(uid(doc)))
}

/// The chat fixtures with the pages in them.
fn chat_and_docs(me: u128) -> Snapshot {
    let mut snap = chat_world(me);
    snap.docs = docs_world(me).docs;
    snap
}

fn editor_text(s: &mut Screen) -> String {
    s.shell.read_with(&s.cx, |sh, cx| {
        sh.page.as_ref().expect("a page is open").read(cx).editor.read(cx).value().to_string()
    })
}

fn title_text(s: &mut Screen) -> String {
    s.shell.read_with(&s.cx, |sh, cx| {
        sh.page.as_ref().expect("a page is open").read(cx).title.read(cx).value().to_string()
    })
}

fn picker(s: &mut Screen) -> Option<Picker> {
    s.shell.read_with(&s.cx, |sh, cx| sh.page.as_ref().expect("a page is open").read(cx).picker.clone())
}

fn left(s: &mut Screen, target: &str) -> f32 {
    let t = target.to_string();
    s.cx.update_window(s.window, move |_, w, _| f32::from(w.find(eid(&t)).bounds().origin.x)).unwrap()
}

fn frames(s: &mut Screen) -> Vec<String> {
    s.lives()
        .into_iter()
        .filter_map(|l| match l {
            Live::DocFrame { content, .. } => Some(content),
            _ => None,
        })
        .collect()
}

fn command_names(items: &[Item]) -> Vec<&'static str> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Command(n) => Some(COMMANDS[*n].name),
            _ => None,
        })
        .collect()
}

/// Types into the page's editor, as a person would after clicking in it.
fn type_in_editor(s: &mut Screen, text: &str) {
    s.click("page-editor");
    s.press(&format!("{SECONDARY}-end"));
    s.type_text(text);
}

#[test]
fn the_sidebar_lists_the_workspace_pages_as_a_tree_and_tells_guests_where_theirs_are() {
    let mut s = open(MEMBER, docs_world(MEMBER), View::Home);
    assert!(s.shows(&id("nav-page", HANDBOOK)) && s.shows(&id("nav-page", ONBOARDING)));
    assert!(left(&mut s, &id("nav-page", ONBOARDING)) == left(&mut s, &id("nav-page", HANDBOOK)), "rows line up");
    assert!(!s.shows(&id("nav-page", PLAN)), "project pages are in their project");
    assert!(s.shows("nav-new-page"));
    s.click(&id("nav-page", ONBOARDING));
    assert_eq!(s.view(), View::Doc(uid(ONBOARDING)));

    let mut guest = open(GUEST, docs_world(GUEST), View::Home);
    assert!(!guest.shows(&id("nav-page", HANDBOOK)));
    assert!(guest.shows("nav-pages-empty"));
    assert!(!guest.shows("nav-new-page"), "guests make no workspace pages");
}

#[test]
fn a_projects_docs_tab_lists_its_pages_with_who_is_editing_and_makes_new_ones() {
    let mut snap = docs_world(MEMBER);
    snap.leases.insert(
        uid(PLAN),
        ob_shared::records::DocLease {
            doc_id: uid(PLAN),
            user_id: uid(OWNER),
            until: Utc::now() + Duration::seconds(30),
        },
    );
    let mut s = open(MEMBER, snap, View::Project { id: uid(WEB), tab: Tab::Docs });
    assert!(s.shows("project-docs") && s.shows(&id("page", PLAN)));
    assert!(!s.shows(&id("page", HANDBOOK)), "workspace pages are not the project's");
    s.click("new-page");
    let sent = s.sent();
    let [Op::CreateDoc(made)] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!((made.project_id, made.parent_id, made.title.as_str()), (Some(uid(WEB)), None, "Untitled"));
    assert_eq!(s.view(), View::Doc(made.id));

    // A viewer reads the project's pages and is told why they can't make one.
    let mut viewer = open(VIEWER, docs_world(VIEWER), View::Project { id: uid(WEB), tab: Tab::Docs });
    viewer.click("new-page");
    assert!(viewer.sent().is_empty());
    assert_eq!(viewer.toasts(), ["You can view this project, not edit it."]);
    viewer.click(&id("page", PLAN));
    assert_eq!(viewer.view(), View::Doc(uid(PLAN)));
    assert!(viewer.shows("page-lease"), "the view-only line");
    assert!(!viewer.shows("page-editor") && !viewer.shows("page-edit"));
}

#[test]
fn a_page_opens_with_its_editor_beside_the_text_and_typing_is_sent_live_then_saved() {
    let mut s = page_at(MEMBER, HANDBOOK);
    assert!(s.shows("page-editor") && s.shows("page-preview") && s.shows("page-title"));
    assert!(s.shows("page-edit") && s.shows("page-view") && s.shows("page-history"));
    assert_eq!(editor_text(&mut s), "# Handbook\n\nHow we work.");
    assert!(left(&mut s, "page-editor") < left(&mut s, "page-preview"), "the editor on the left");
    type_in_editor(&mut s, " Today.");
    assert_eq!(frames(&mut s).last().map(String::as_str), Some("# Handbook\n\nHow we work. Today."));
    assert!(s.shows("page-lease"), "the person holds the page: the green line says so");
    // 700 ms after the last key it is saved, naming the version it was based on.
    s.tick(Utc::now() + Duration::seconds(1));
    let sent = s.sent_with_ids();
    let [(op, Op::SaveDoc { id, base_version: 1, content })] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!((*id, content.as_str()), (uid(HANDBOOK), "# Handbook\n\nHow we work. Today."));
    s.done(*op, Some(10));
    let state = s.ui.read_with(&s.cx, |ui, _| ui.store.doc_editing(uid(HANDBOOK)).map(|e| e.state(true)));
    assert_eq!(state, Some(ob_client::docs::SaveState::Saved(2)));

    // View: what was typed is saved, the page let go, and the editor goes.
    s.click("page-view");
    assert!(!s.shows("page-editor") && s.shows("page-preview"));
    s.click("page-edit");
    assert!(s.shows("page-editor"));
}

/// In a narrow window the title field keeps the room its title takes: the buttons beside it go
/// to a second row instead of the title being cut (the hand run found "Team handboo").
#[test]
fn in_a_narrow_window_the_title_field_keeps_room_for_the_whole_title() {
    let mut snap = docs_world(MEMBER);
    snap.docs.get_mut(&uid(HANDBOOK)).expect("the handbook").title = "How we use OpenBoard".into();
    let mut s = open_in(MEMBER, snap, View::Doc(uid(HANDBOOK)), size(px(850.), px(800.)));
    assert!(s.shows("page-editor"), "the page opens to edit");
    let (field, text, history, window) =
        s.cx.update_window(s.window, |_, w, _| {
            let text = text_width("How we use OpenBoard", px(20.), FontWeight::SEMIBOLD, w);
            (w.find(eid("page-title")).bounds(), text, w.find(eid("page-history")).bounds(), w.viewport_size())
        })
        .unwrap();
    assert!(text > px(100.), "the title was measured: {text:?}");
    assert!(field.size.width >= text + px(FIELD_ROOM), "{field:?} for a title {text:?} wide");
    assert!(history.right() <= window.width, "the buttons stay in the window: {history:?}");
}

#[test]
fn someone_else_editing_shows_their_text_live_and_no_editor_until_they_stop() {
    let mut s = page_at(MEMBER, HANDBOOK);
    let until = Utc::now() + Duration::seconds(30);
    s.receive(Update::Live(Live::DocFrame {
        doc_id: uid(HANDBOOK),
        user_id: uid(OWNER),
        content: "# Handbook\n\nOwner typing".into(),
        until: Some(until),
    }));
    assert!(s.shows("page-lease") && !s.shows("page-editor"));
    assert!(!s.shows("page-edit"), "no Edit while someone else edits");
    let live = s.ui.read_with(&s.cx, |ui, _| ui.store.live_text(uid(HANDBOOK), Utc::now()).map(|l| l.content.clone()));
    assert_eq!(live.as_deref(), Some("# Handbook\n\nOwner typing"));
    // Edit or View says why it can't.
    s.press(&format!("{SECONDARY}-shift-e"));
    assert_eq!(
        s.toasts().last().map(String::as_str),
        Some("Someone else is editing this page. You can edit it when they stop.")
    );
    // Archive waits for them too: it would make the page read-only under their typing.
    assert!(!s.shows("page-archive"), "no Archive while someone else edits");
    s.press(&format!("alt-{SECONDARY}-a"));
    assert_eq!(
        s.toasts().last().map(String::as_str),
        Some("Someone else is editing this page. You can archive it when they stop.")
    );
    assert!(s.sent().is_empty(), "nothing archived");
    // They stop: the editor is back, with the text they saved.
    let mut saved = docs_world(MEMBER).docs[&uid(HANDBOOK)].clone();
    saved.content = "# Handbook\n\nOwner typed".into();
    saved.version = 2;
    s.receive(Update::Event(Box::new(doc_event(11, OWNER, "doc.content", &saved))));
    s.receive(Update::Live(Live::DocLease { doc_id: uid(HANDBOOK), user_id: None, until: None }));
    s.tick(Utc::now());
    assert!(s.shows("page-editor") && s.shows("page-archive"));
    assert_eq!(editor_text(&mut s), "# Handbook\n\nOwner typed");
}

#[test]
fn new_page_makes_an_untitled_page_with_its_title_selected_to_type_over() {
    let mut s = open(MEMBER, docs_world(MEMBER), View::Home);
    s.press(&format!("alt-{SECONDARY}-n"));
    let sent = s.sent();
    let [Op::CreateDoc(made)] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!((made.project_id, made.title.as_str(), made.content.as_str()), (None, "Untitled", ""));
    assert_eq!(s.view(), View::Doc(made.id));
    assert_eq!(title_text(&mut s), "Untitled");
    s.type_text("Release notes");
    assert_eq!(title_text(&mut s), "Release notes", "the title was selected: typing replaced it");
    s.press("enter");
    let sent = s.sent();
    assert_eq!(sent, [Op::RenameDoc { id: made.id, title: "Release notes".into() }]);
    // Return moves on to the text, so the page can be written straight away.
    s.type_text("What changed.");
    assert_eq!(editor_text(&mut s), "What changed.");
    assert_eq!(title_text(&mut s), "Release notes");

    // On a project's board, New Page makes a page of that project; a guest can't make a
    // workspace page.
    let mut board = open(MEMBER, docs_world(MEMBER), View::Project { id: uid(WEB), tab: Tab::Board });
    board.press(&format!("alt-{SECONDARY}-n"));
    let sent = board.sent();
    let [Op::CreateDoc(made)] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!(made.project_id, Some(uid(WEB)));
    let mut guest = open(GUEST, docs_world(GUEST), View::Home);
    guest.press(&format!("alt-{SECONDARY}-n"));
    assert!(guest.sent().is_empty());
    assert_eq!(guest.toasts(), ["Guests can't make workspace pages. Your project pages are in each project."]);
}

#[test]
fn history_lists_who_saved_when_and_restore_saves_an_older_text_as_a_new_version() {
    let mut s = page_at(MEMBER, HANDBOOK);
    s.calls(); // where the page is mentioned, asked when it opened
    s.click("page-history");
    assert_eq!(s.overlay(), Some(Overlay::History(uid(HANDBOOK))));
    let calls = s.calls();
    let [(call, Call::DocRevisions { doc })] = &calls[..] else { panic!("calls {calls:?}") };
    assert_eq!(*doc, uid(HANDBOOK));
    let rev = |n: u128, version: i64, note: &str, content: &str| {
        json!({ "id": uid(n), "doc_id": uid(HANDBOOK), "version": version, "content": content,
            "actor_id": uid(OWNER), "note": note, "at": t0() })
    };
    s.answer(*call, json!([rev(92, 1, "created", "# Handbook\n\nHow we work."), rev(91, 0, "created", "older")]));
    assert!(s.shows(&id("revision", 92)) && s.shows(&id("revision", 91)));
    assert!(!s.shows(&id("restore", 92)), "the newest is the current text");
    s.click(&id("restore", 91));
    let sent = s.sent_with_ids();
    let [(op, Op::RestoreRevision { id: doc, revision, base_version: 1, content })] = &sent[..] else {
        panic!("sent {sent:?}")
    };
    assert_eq!((*doc, *revision, content.as_str()), (uid(HANDBOOK), uid(91), "older"));
    s.done(*op, Some(11));
    assert_eq!(
        s.toasts().last().map(String::as_str),
        Some("Restored as a new version. Nothing is lost: the current text stays in history.")
    );
    s.click("history-close");
    assert_eq!(s.overlay(), None);

    // A viewer sees the history, without Restore.
    let mut viewer = page_at(VIEWER, PLAN);
    viewer.calls();
    viewer.press(&format!("{SECONDARY}-shift-h"));
    let calls = viewer.calls();
    let [(call, Call::DocRevisions { .. })] = &calls[..] else { panic!("calls {calls:?}") };
    viewer.answer(*call, json!([rev(93, 2, "edited", "b"), rev(94, 1, "created", "a")]));
    assert!(viewer.shows(&id("revision", 94)) && !viewer.shows(&id("restore", 94)));
}

fn conflict_on_save(s: &mut Screen) {
    type_in_editor(s, " Mine.");
    s.tick(Utc::now() + Duration::seconds(1));
    let sent = s.sent_with_ids();
    let (op, _) = sent.iter().find(|(_, o)| matches!(o, Op::SaveDoc { .. })).expect("a save").clone();
    let refusal = SdkError::from_status(
        409,
        &json!({ "error": { "code": "conflict", "message": "Someone saved this page while your change was on its way.",
            "details": { "content": "Theirs.", "version": 2, "user_id": uid(OWNER) } } })
        .to_string(),
    );
    s.receive(Update::Done { op, result: Err(refusal) });
    assert!(s.shows("page-conflict"));
}

#[test]
fn a_save_that_conflicted_keeps_both_texts_or_theirs_as_the_person_picks() {
    let mut s = page_at(MEMBER, HANDBOOK);
    conflict_on_save(&mut s);
    s.click("conflict-both");
    assert_eq!(s.overlay(), None);
    s.tick(Utc::now() + Duration::seconds(1));
    let saves: Vec<Op> = s.sent().into_iter().filter(|o| matches!(o, Op::SaveDoc { .. })).collect();
    assert_eq!(
        saves,
        [Op::SaveDoc {
            id: uid(HANDBOOK),
            base_version: 2,
            content: "Theirs.\n\n# Handbook\n\nHow we work. Mine.".into()
        }]
    );

    // Keep theirs: what was typed goes, the editor shows theirs.
    let mut s = page_at(MEMBER, HANDBOOK);
    conflict_on_save(&mut s);
    s.click("conflict-theirs");
    s.tick(Utc::now() + Duration::seconds(1));
    assert!(s.sent().iter().all(|o| !matches!(o, Op::SaveDoc { .. })));
    assert_eq!(editor_text(&mut s), "Theirs.");

    // Escape closes the dialog and keeps both: nothing typed is dropped.
    let mut s = page_at(MEMBER, HANDBOOK);
    conflict_on_save(&mut s);
    s.press("escape");
    assert_eq!(s.overlay(), None);
    s.tick(Utc::now() + Duration::seconds(1));
    assert!(s.sent().iter().any(|o| matches!(o, Op::SaveDoc { content, .. } if content.starts_with("Theirs.\n\n"))));
}

#[test]
fn move_puts_a_page_under_another_and_archive_and_restore_follow_the_page() {
    let mut s = page_at(MEMBER, ONBOARDING);
    s.click("page-move");
    assert_eq!(s.overlay(), Some(Overlay::MoveDoc(uid(ONBOARDING))));
    assert!(s.shows("move-top") && s.shows(&id("move-under", HANDBOOK)));
    assert!(!s.shows(&id("move-under", ONBOARDING)), "never under itself");
    s.click("move-top");
    assert_eq!(s.sent(), [Op::MoveDoc { id: uid(ONBOARDING), parent_id: None, after: None, before: None }]);
    assert_eq!(s.overlay(), None);

    let mut s = page_at(MEMBER, HANDBOOK);
    s.press(&format!("alt-{SECONDARY}-m"));
    assert!(!s.shows(&id("move-under", ONBOARDING)), "not under a page below it");
    s.press("escape");
    s.click("page-archive");
    assert_eq!(s.sent(), [Op::ArchiveDoc { id: uid(HANDBOOK) }]);
    assert!(s.shows("page-restore") && !s.shows("page-editor"), "archived: read-only until restored");
    assert!(s.shows("page-lease"));
    s.press(&format!("alt-{SECONDARY}-a"));
    assert_eq!(s.sent(), [Op::RestoreDoc { id: uid(HANDBOOK) }]);
    assert!(s.shows("page-editor"));
}

#[test]
fn at_in_a_page_offers_pages_and_writes_the_page_mention() {
    let mut s = page_at(MEMBER, HANDBOOK);
    type_in_editor(&mut s, " See @launch");
    let offered = picker(&mut s).expect("the picker").items;
    assert!(offered.contains(&Suggestion::Doc(uid(PLAN))), "{offered:?}");
    let n = offered.iter().position(|i| *i == Suggestion::Doc(uid(PLAN))).unwrap();
    s.click(&format!("mention-option-{n}"));
    assert_eq!(editor_text(&mut s), "# Handbook\n\nHow we work. See @Launch plan ");
    s.tick(Utc::now() + Duration::milliseconds(300));
    assert_eq!(
        frames(&mut s).last().map(String::as_str),
        Some(format!("# Handbook\n\nHow we work. See {} ", doc_mention(uid(PLAN), "Launch plan")).as_str()),
        "sent as the mention it stands for"
    );
}

#[test]
fn a_page_chip_opens_the_page_and_one_out_of_reach_opens_nothing() {
    let mut s = in_channel_with(VIEWER, chat_and_docs(VIEWER), GENERAL);
    let visible = message(GENERAL, 1, OWNER, &doc_mention(uid(PLAN), "Launch plan"));
    let hidden = message(GENERAL, 2, OWNER, &doc_mention(uid(SPEC), "Spec"));
    s.page(GENERAL, None, vec![visible.clone(), hidden.clone()]);
    let body = format!("message-body-{}", hidden.id);
    s.act(move |w, cx, _| w.click_at(eid(&body), point(px(6.), px(8.)), cx));
    assert_eq!(s.view(), View::Channel(uid(GENERAL)), "the viewer can't see SEC's pages");
    let body = format!("message-body-{}", visible.id);
    s.act(move |w, cx, _| w.click_at(eid(&body), point(px(6.), px(8.)), cx));
    assert_eq!(s.view(), View::Doc(uid(PLAN)));
}

fn in_channel_with(me: u128, snap: Snapshot, channel: u128) -> Screen {
    open(me, snap, View::Channel(uid(channel)))
}

#[test]
fn a_page_lists_the_messages_pages_and_work_items_that_mention_it() {
    let mut snap = chat_and_docs(OWNER);
    let mention = doc_mention(uid(HANDBOOK), "Handbook");
    snap.tasks.get_mut(&uid(12)).unwrap().notes = format!("read {mention}");
    snap.docs.get_mut(&uid(PLAN)).unwrap().content = format!("see {mention}");
    let mut s = open(OWNER, snap, View::Doc(uid(HANDBOOK)));
    let calls = s.calls();
    let [(call, Call::DocMentions { doc })] = &calls[..] else { panic!("calls {calls:?}") };
    assert_eq!(*doc, uid(HANDBOOK));
    assert!(s.shows(&id("mentioned-task", 12)) && s.shows(&id("mentioned-page", PLAN)));
    let found = message(GENERAL, 3, MEMBER, &format!("about {mention}"));
    s.answer(*call, json!([found]));
    assert!(s.shows(&format!("mentioned-message-{}", found.id)));
    s.click(&id("mentioned-page", PLAN));
    assert_eq!(s.view(), View::Doc(uid(PLAN)));

    // And a work item lists the pages that mention it.
    let mut snap = chat_and_docs(OWNER);
    snap.docs.get_mut(&uid(HANDBOOK)).unwrap().content = "see @WEB-1".into();
    let mut s = open(OWNER, snap, View::Home);
    s.act(|_, cx, shell| shell.update(cx, |sh, cx| sh.open(Overlay::Task(uid(11)), cx)));
    assert!(s.shows(&id("mentioned-page", HANDBOOK)));
    s.click(&id("mentioned-page", HANDBOOK));
    assert_eq!(s.view(), View::Doc(uid(HANDBOOK)));
}

#[test]
fn the_command_bar_finds_pages_and_offers_the_page_commands_on_a_page() {
    let snap = docs_world(MEMBER);
    assert!(palette::items(&snap, View::Home, "how we work").contains(&Item::Page(uid(HANDBOOK))), "by its text");
    assert!(palette::items(&snap, View::Home, "launch").contains(&Item::Page(uid(PLAN))), "by its title");
    assert!(!palette::items(&docs_world(GUEST), View::Home, "handbook").contains(&Item::Page(uid(HANDBOOK))));
    let on_page = command_names(&palette::items(&snap, View::Doc(uid(HANDBOOK)), ""));
    for c in ["Edit or View Page", "Page History…", "Move Page…", "Archive or Restore Page", "New Page"] {
        assert!(on_page.contains(&c), "{c} on a page");
    }
    let home = command_names(&palette::items(&snap, View::Home, ""));
    assert!(!home.contains(&"Page History…") && home.contains(&"New Page"));
    let viewer = command_names(&palette::items(&docs_world(VIEWER), View::Doc(uid(PLAN)), ""));
    assert!(viewer.contains(&"Page History…") && !viewer.contains(&"Move Page…") && !viewer.contains(&"New Page"));
    assert!(viewer.contains(&"Docs"), "a project's page: its tabs");

    // Choosing a page opens it.
    let mut s = open(MEMBER, snap, View::Home);
    s.press(&format!("{SECONDARY}-k"));
    s.type_text("launch");
    let n = palette::items(&docs_world(MEMBER), View::Home, "launch")
        .iter()
        .position(|i| *i == Item::Page(uid(PLAN)))
        .unwrap();
    s.click(&format!("pal-{n}"));
    assert_eq!(s.view(), View::Doc(uid(PLAN)));
}

#[test]
fn leaving_a_page_saves_what_was_typed_and_lets_it_go() {
    let mut s = page_at(MEMBER, HANDBOOK);
    type_in_editor(&mut s, " Left.");
    assert!(s.lives().iter().any(|l| matches!(l, Live::DocFrame { .. })), "the first frame takes the page");
    s.click("nav-home");
    let sent = s.sent_with_ids();
    let saves: Vec<&(u64, Op)> = sent.iter().filter(|(_, o)| matches!(o, Op::SaveDoc { .. })).collect();
    let [(op, save)] = &saves[..] else { panic!("sent {sent:?}") };
    let op = *op;
    assert_eq!(
        *save,
        Op::SaveDoc { id: uid(HANDBOOK), base_version: 1, content: "# Handbook\n\nHow we work. Left.".into() }
    );
    assert!(s.shell.read_with(&s.cx, |sh, _| sh.page.is_none()), "the page view went");
    // The page is let go for the others once the save is answered, not before.
    assert!(!s.lives().contains(&Live::DocEdit { doc_id: uid(HANDBOOK), editing: false }));
    s.done(op, Some(10));
    s.tick(Utc::now());
    assert!(s.lives().contains(&Live::DocEdit { doc_id: uid(HANDBOOK), editing: false }));
}

// --- Quit and closing the window save first (M7) ---

#[test]
fn quit_saves_the_page_being_typed_at_once_and_quits_once_the_server_has_it() {
    let mut s = page_at(MEMBER, HANDBOOK);
    type_in_editor(&mut s, " Bye.");
    let _ = s.sent();
    s.press(&format!("{SECONDARY}-q"));
    // Saved now, not 700 ms after the last key.
    let sent = s.sent_with_ids();
    let [(op, Op::SaveDoc { id, base_version: 1, content })] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!((*id, content.as_str()), (uid(HANDBOOK), "# Handbook\n\nHow we work. Bye."));
    assert_eq!(s.left(), vec![]);
    assert_eq!(s.overlay(), Some(Overlay::Leaving));
    assert!(s.shows("leaving-sheet"), "Saving… shows");
    // The keys are the window's now: typing while it saves goes nowhere near the page.
    s.type_text("zz");
    assert!(!editor_text(&mut s).contains("zz"));
    s.done(*op, Some(10));
    assert_eq!(s.left(), vec![Leave::Quit]);

    // Nothing typed: it quits at once.
    let mut s = page_at(MEMBER, HANDBOOK);
    s.press(&format!("{SECONDARY}-q"));
    assert_eq!(s.left(), vec![Leave::Quit]);
    assert_eq!(s.overlay(), None);
}

#[test]
fn a_page_title_being_typed_is_saved_before_quitting() {
    let mut s = page_at(MEMBER, HANDBOOK);
    s.act(|w, cx, shell| {
        let page = shell.read(cx).page.clone().expect("a page is open");
        let title = page.read(cx).title.clone();
        title.update(cx, |t, cx| {
            t.focus(w, cx);
            t.set_value("Team handbook", w, cx);
        });
    });
    let _ = s.sent();
    s.press(&format!("{SECONDARY}-q"));
    let sent = s.sent_with_ids();
    let [(op, Op::RenameDoc { id, title })] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!((*id, title.as_str()), (uid(HANDBOOK), "Team handbook"));
    assert_eq!(s.left(), vec![], "not before the server has it");
    s.done(*op, Some(10));
    assert_eq!(s.left(), vec![Leave::Quit]);
}

#[test]
fn a_work_items_typed_title_and_notes_go_out_before_quitting() {
    let mut s = open(MEMBER, docs_world(MEMBER), View::Project { id: uid(WEB), tab: ob_app::state::nav::Tab::Board });
    s.act(|_, cx, shell| shell.update(cx, |sh, cx| sh.open(Overlay::Task(uid(11)), cx)));
    s.act(|w, cx, shell| {
        let sheet = shell.read(cx).task_sheet.clone().expect("the sheet");
        let title = sheet.read(cx).title.clone();
        title.update(cx, |t, cx| {
            t.focus(w, cx);
            t.set_value("Header and nav", w, cx);
        });
    });
    let _ = s.sent();
    s.press(&format!("{SECONDARY}-q"));
    let sent = s.sent_with_ids();
    let [(op, Op::UpdateTask { id, patch })] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!((*id, patch.title.as_deref()), (uid(11), Some("Header and nav")));
    assert_eq!(s.overlay(), Some(Overlay::Leaving));
    s.done(*op, Some(10));
    assert_eq!(s.left(), vec![Leave::Quit]);
}

#[test]
fn quitting_offline_asks_first_and_staying_keeps_editing_the_page() {
    let mut s = page_at(MEMBER, HANDBOOK);
    type_in_editor(&mut s, " Offline.");
    s.receive(Update::Status(Conn::Offline { reason: "gone".into(), retry_in_secs: 2 }));
    s.press(&format!("{SECONDARY}-q"));
    assert_eq!(s.ui.read_with(&s.cx, |ui, _| ui.leaving.as_ref().and_then(|l| l.stuck.clone())), Some(Stuck::Offline));
    assert!(s.shows("leave-anyway") && s.shows("leave-cancel"));
    s.click("leave-cancel");
    assert_eq!((s.overlay(), s.left()), (None, vec![]));
    s.tick(Utc::now());
    let kept = s.ui.read_with(&s.cx, |ui, _| ui.store.doc_editing(uid(HANDBOOK)).map(|e| (e.text.clone(), e.dirty())));
    assert_eq!(kept, Some(("# Handbook\n\nHow we work. Offline.".to_string(), true)), "still editing, the text kept");
    // Escape is Stay too.
    s.press(&format!("{SECONDARY}-q"));
    s.press("escape");
    assert_eq!((s.overlay(), s.left()), (None, vec![]));
    // Back online: it is saved (after the typing pause, as always), and the editor shows again.
    let _ = s.sent();
    s.receive(Update::Status(Conn::Live));
    s.tick(Utc::now() + Duration::seconds(1));
    let sent = s.sent();
    assert!(matches!(&sent[..], [Op::SaveDoc { content, .. }] if content.ends_with("Offline.")), "sent {sent:?}");
    assert!(s.shows("page-editor"));
    assert!(editor_text(&mut s).ends_with("How we work. Offline."));
    // Offline again with more typed: Quit Anyway goes.
    type_in_editor(&mut s, " More.");
    s.receive(Update::Status(Conn::Offline { reason: "gone".into(), retry_in_secs: 2 }));
    s.press(&format!("{SECONDARY}-q"));
    s.click("leave-anyway");
    assert_eq!(s.left(), vec![Leave::Quit]);
}

#[test]
fn a_server_slower_than_ten_seconds_is_asked_about() {
    let mut s = page_at(MEMBER, HANDBOOK);
    type_in_editor(&mut s, " Slow.");
    s.press(&format!("{SECONDARY}-q"));
    s.tick(Utc::now() + Duration::seconds(5));
    assert!(!s.shows("leave-anyway"), "still saving");
    s.tick(Utc::now() + Duration::seconds(11));
    assert_eq!(s.ui.read_with(&s.cx, |ui, _| ui.leaving.as_ref().and_then(|l| l.stuck.clone())), Some(Stuck::Slow));
    assert!(s.shows("leave-anyway"));
    assert_eq!(s.left(), vec![]);
}

#[test]
fn closing_the_window_saves_first_and_closes_once_the_server_has_it() {
    let mut s = page_at(MEMBER, HANDBOOK);
    type_in_editor(&mut s, " Closed.");
    let _ = s.sent();
    // What the window's close button asks (the app's root passes it on to the shell).
    let (window, shell) = (s.window, s.shell.clone());
    let at_once = s.cx.update_window(window, |_, w, cx| shell.update(cx, |sh, cx| sh.leave(Leave::Close, w, cx)));
    assert_eq!(at_once.ok(), Some(false), "not while the page has text to save");
    s.cx.run_until_parked();
    let sent = s.sent_with_ids();
    let [(op, Op::SaveDoc { .. })] = &sent[..] else { panic!("sent {sent:?}") };
    s.done(*op, Some(10));
    assert_eq!(s.left(), vec![Leave::Close]);

    // Nothing to save: it closes at once, and the app is told nothing more (the window just goes).
    let mut s = page_at(MEMBER, HANDBOOK);
    let (window, shell) = (s.window, s.shell.clone());
    let at_once = s.cx.update_window(window, |_, w, cx| shell.update(cx, |sh, cx| sh.leave(Leave::Close, w, cx)));
    assert_eq!(at_once.ok(), Some(true));
    assert_eq!(s.left(), vec![]);
}
