//! M6's Settings screen and the board's Display options, driven like a person would: what each
//! setting changes on screen, that it is kept, and the light and dark looks.
mod common;

use chrono::Duration;
use common::screen::*;
use gpui_kit::component::theme::Theme;
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::settings::{Accent, Appearance, Layout, NewItems, Settings};
use ob_app::views::style;
use ob_client::fixtures::*;
use ob_client::ops::Op;
use ob_client::query::DoneWindow;
use ob_shared::records::LabelRecord;

fn settings(s: &mut Screen) -> Settings {
    s.ui.read_with(&s.cx, |ui, _| ui.settings.clone())
}

/// WEB with a label and a module on Header, and finished work of different ages.
fn busy_world() -> ob_shared::records::Snapshot {
    let mut snap = world(OWNER);
    let l = LabelRecord {
        id: uid(501),
        project_id: uid(WEB),
        name: "Bug".into(),
        color: "red".into(),
        position: "a".into(),
    };
    snap.labels.insert(l.id, l);
    let m = ob_shared::records::ModuleRecord {
        id: uid(601),
        project_id: uid(WEB),
        name: "Launch".into(),
        description: String::new(),
        position: "a".into(),
    };
    snap.modules.insert(m.id, m);
    let header = snap.tasks.get_mut(&uid(11)).unwrap();
    header.label_ids = vec![uid(501)];
    header.module_id = Some(uid(601));
    header.priority = ob_shared::model::Priority::High;
    header.due_date = Some(today() + Duration::days(3));
    // Done: Logo (no finish time), one finished 3 days ago, one 40 days ago.
    for (n, number, age) in [(41u128, 41i64, 3i64), (43, 43, 40)] {
        let mut t = task(n, DONE, number, &format!("{age} days ago"), &format!("b{n}"));
        t.completed_at = Some(t0() - Duration::days(age));
        snap.tasks.insert(t.id, t);
    }
    snap
}

fn busy_board() -> Screen {
    let mut s = open(OWNER, busy_world(), View::Project { id: uid(WEB), tab: Tab::Board });
    s.ui.update(&mut s.cx, |ui, _| ui.now = Some(t0()));
    s.act(|_, _, _| {});
    s
}

#[test]
fn settings_open_with_the_settings_shortcut_and_account_moved() {
    let mut s = open(OWNER, world(OWNER), View::Home);
    s.press(&format!("{SECONDARY}-,"));
    assert_eq!(s.view(), View::Settings);
    for part in ["settings-launch-home", "settings-new-bottom", "settings-appearance-system", "settings-accent-indigo"]
    {
        assert!(s.shows(part), "{part}");
    }
    s.press(&format!("alt-{SECONDARY}-u"));
    assert_eq!(s.view(), View::Account, "Account has a shortcut of its own now");
}

#[test]
fn dark_draws_the_prototypes_dark_colors_and_light_comes_back() {
    let mut s = open(OWNER, world(OWNER), View::Settings);
    assert_eq!(style::bg(), style::hex(0xffffff), "System: the test window is light");
    s.click("settings-appearance-dark");
    assert_eq!(settings(&mut s).appearance, Appearance::Dark);
    assert_eq!(
        (style::bg(), style::side(), style::ink()),
        (style::hex(0x1c1c1f), style::hex(0x232327), style::hex(0xececf1))
    );
    assert!(s.cx.update(|cx| Theme::global(cx).mode.is_dark()), "the fields draw dark too");
    assert_eq!(s.cx.update(|cx| Theme::global(cx).background), style::hex(0x1c1c1f));
    s.click("settings-appearance-light");
    assert_eq!(style::bg(), style::hex(0xffffff));
    assert!(!s.cx.update(|cx| Theme::global(cx).mode.is_dark()));
}

#[test]
fn the_accent_colors_buttons_and_selection() {
    let mut s = open(OWNER, world(OWNER), View::Settings);
    assert_eq!(style::accent(), style::hex(0x5b54e8), "indigo, the prototype's");
    s.click("settings-accent-teal");
    assert_eq!(settings(&mut s).accent, Accent::Teal);
    assert_eq!(style::accent(), style::hex(0x0c8599));
    assert_ne!(style::selected(), style::hex(0xe2e1fb), "selection follows the accent");
    s.click("settings-accent-indigo");
    assert_eq!(style::selected(), style::hex(0xe2e1fb));
}

#[test]
fn the_display_menu_picks_what_cards_show() {
    let mut s = busy_board();
    let card_part = |what: &str| format!("card-{what}-{}", uid(11));
    for what in ["ref", "priority", "labels", "due", "module"] {
        assert!(s.shows(&card_part(what)), "{what} shows by default");
    }
    s.click("display");
    assert!(s.shows("display-menu"));
    s.click("display-card-type_and_id");
    s.click("display-card-module");
    assert!(!s.shows(&card_part("ref")) && !s.shows(&card_part("module")));
    assert!(s.shows(&card_part("labels")) && s.shows(&card_part("due")), "the others stay");
    let card = settings(&mut s).card;
    assert!(!card.type_and_id && !card.module && card.labels);
    // The Display menu is the one thing open over the window.
    s.press(&format!("{SECONDARY}-k"));
    assert_eq!(s.overlay(), Some(Overlay::Palette));
    assert!(!s.shows("display-menu"));
}

#[test]
fn the_backlog_column_can_be_hidden_and_the_list_shows_every_lane() {
    let mut s = busy_board();
    assert!(s.shows(&id("lane", BACKLOG)));
    s.click("display");
    s.click("display-backlog");
    assert!(!s.shows(&id("lane", BACKLOG)), "Kanban without its backlog column");
    assert!(s.shows(&id("lane", TODO)));
    // Kanban or List, from the keyboard.
    s.press(&format!("alt-{SECONDARY}-l"));
    assert_eq!(settings(&mut s).layout, Layout::List);
    for lane in [BACKLOG, TODO, DOING, DONE] {
        assert!(s.shows(&id("list-section", lane)), "a section for lane {lane}, the backlog too");
    }
    assert!(s.shows(&id("list-row", 11)));
    assert!(!s.shows(&id("card", 11)), "no cards in the list");
    s.click(&id("list-row", 12));
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(12))), "a row opens its work item");
    s.press("escape");
    s.press(&format!("alt-{SECONDARY}-l"));
    assert_eq!(settings(&mut s).layout, Layout::Kanban);
    assert!(s.shows(&id("card", 11)));
}

#[test]
fn done_lanes_hide_older_work_and_say_how_many() {
    let mut s = busy_board();
    for t in [14, 41, 43] {
        assert!(s.shows(&id("card", t)), "All shows every finished item: {t}");
    }
    assert!(!s.shows(&id("done-hidden", DONE)));
    s.click("display");
    s.click("display-done-month");
    assert_eq!(settings(&mut s).done_window, DoneWindow::Month);
    assert!(s.shows(&id("card", 41)) && s.shows(&id("card", 14)), "recent, and no finish time");
    assert!(!s.shows(&id("card", 43)), "finished 40 days ago");
    assert!(s.shows(&id("done-hidden", DONE)), "the lane says how many are hidden");
    // The list keeps the same window.
    s.click("display-layout-list");
    assert!(!s.shows(&id("list-row", 43)));
    assert!(s.shows(&id("done-hidden", DONE)));
}

#[test]
fn new_work_items_go_to_the_bottom_unless_set_to_the_top() {
    let mut s = open(MEMBER, world(MEMBER), View::Project { id: uid(WEB), tab: Tab::Board });
    let new_item = |s: &mut Screen, title: &str| {
        s.press(&format!("{SECONDARY}-n"));
        s.type_text(title);
        s.press("enter");
        let sent = s.sent();
        let Some(Op::CreateTask(t)) = sent.first().cloned() else { panic!("sent {sent:?}") };
        t
    };
    let t = new_item(&mut s, "Last");
    assert!(!t.on_top, "the bottom, the Mac app's and the prototype's default");
    let shown = s.shown();
    let todo: Vec<&str> = ob_client::query::board(&shown, uid(WEB), &Default::default(), None)[1]
        .cards
        .iter()
        .map(|c| c.title.as_str())
        .collect();
    assert_eq!(todo.last(), Some(&"Last"));
    s.go_to(View::Settings);
    s.click("settings-new-top");
    assert_eq!(settings(&mut s).new_items, NewItems::Top);
    s.go_to(View::Project { id: uid(WEB), tab: Tab::Board });
    assert!(new_item(&mut s, "First").on_top);
}

#[test]
fn a_setting_changed_on_screen_is_kept_on_this_computer() {
    let dir = std::env::temp_dir().join(format!("ob-display-{}", uuid::Uuid::new_v4()));
    let mut s = open_with_settings(OWNER, world(OWNER), View::Settings, Settings::new(), Some(dir.clone()));
    s.click("settings-layout-list");
    s.click("settings-done-week");
    s.click("settings-card-labels");
    let kept = Settings::load_from(&dir);
    assert_eq!((kept.layout, kept.done_window, kept.card.labels), (Layout::List, DoneWindow::Week, false));
    // Viewing a project is kept too, for "Open at launch: Last viewed project".
    s.go_to(View::Project { id: uid(SECRET), tab: Tab::Board });
    assert_eq!(Settings::load_from(&dir).last_project, Some(uid(SECRET)));
    std::fs::remove_dir_all(dir).unwrap();
}
