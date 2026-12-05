//! The M2 screens, driven like a person would: clicks, drags and keys on a real window, with
//! the workspace fed in the way the live session feeds it. What leaves the window is read from
//! the command channel the session would read.
mod common;

use chrono::Duration;
use common::{open_window, real_text_cx};
use gpui_kit::{
    AnyWindowHandle, AppContext, ElementId, Entity, KeyBinding, TestAppContext, base::Root, px, size,
    test::TestWindowExt,
};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::ui::Ui;
use ob_app::views::actions::{self, COMMANDS, MenuName};
use ob_app::views::palette::{self, Item};
use ob_app::views::shell::Shell;
use ob_client::fixtures::*;
use ob_client::ops::Op;
use ob_client::store::{Cmd, Conn, Update};
use ob_shared::model::Priority;
use ob_shared::records::Snapshot;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use uuid::Uuid;

const SECONDARY: &str = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };

struct Screen {
    cx: TestAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    cmds: UnboundedReceiver<Cmd>,
}

fn eid(s: &str) -> ElementId {
    ElementId::Name(s.to_string().into())
}

fn id(prefix: &str, n: u128) -> String {
    format!("{prefix}-{}", uid(n))
}

fn open(me: u128, snap: Snapshot, view: View) -> Screen {
    let mut cx = real_text_cx();
    cx.update(|cx| {
        gpui_kit::init(cx);
        actions::bind_keys(cx);
    });
    let (tx, cmds) = unbounded_channel();
    let ui = cx.new(|_| {
        let mut ui = Ui::new();
        ui.attach(tx);
        ui.today = Some(today());
        ui.receive(Update::Snapshot(Box::new(snap)), t0());
        ui.receive(Update::Status(Conn::Live), t0());
        ui.go(view);
        ui
    });
    let _ = me;
    let u = ui.clone();
    let (window, shell) =
        open_window(&mut cx, size(px(1400.), px(900.)), move |_, cx| cx.new(|cx| Shell::new(u, None, cx)));
    let window: AnyWindowHandle = window.into();
    let mut s = Screen { cx, window, shell, ui, cmds };
    s.act(|w, cx, shell| {
        let focus = shell.read(cx).focus.clone();
        w.focus(&focus, cx);
    });
    s
}

fn board(me: u128) -> Screen {
    open(me, world(me), View::Project { id: uid(WEB), tab: Tab::Board })
}

impl Screen {
    /// Runs `f` on the window, then lets the window settle and draws a frame.
    fn act(&mut self, f: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App, &Entity<Shell>)) {
        let shell = self.shell.clone();
        self.cx
            .update_window(self.window, |_, w, cx| {
                w.render_frame(cx);
                f(w, cx, &shell);
            })
            .unwrap();
        self.cx.run_until_parked();
        self.cx.update_window(self.window, |_, w, cx| w.render_frame(cx)).unwrap();
    }

    fn click(&mut self, target: &str) {
        let t = target.to_string();
        self.act(move |w, cx, _| w.click(eid(&t), cx));
    }

    fn press(&mut self, key: &str) {
        let k = key.to_string();
        self.act(move |w, cx, _| w.press(&k, cx));
    }

    fn type_text(&mut self, text: &str) {
        let t = text.to_string();
        self.act(move |w, cx, _| w.input(&t, cx));
    }

    fn shows(&mut self, target: &str) -> bool {
        let t = target.to_string();
        self.cx.update_window(self.window, |_, w, _| w.try_find(eid(&t)).is_some()).unwrap()
    }

    fn overlay(&mut self) -> Option<Overlay> {
        self.ui.read_with(&self.cx, |ui, _| ui.overlays.current().cloned())
    }

    fn shown(&mut self) -> Snapshot {
        self.ui.read_with(&self.cx, |ui, _| ui.store.shown().cloned().expect("loaded"))
    }

    fn view(&mut self) -> View {
        self.ui.read_with(&self.cx, |ui, _| ui.view())
    }

    fn toasts(&mut self) -> Vec<String> {
        self.ui.read_with(&self.cx, |ui, _| ui.toasts().iter().map(|t| t.text.clone()).collect())
    }

    /// The changes sent to the server so far.
    fn sent(&mut self) -> Vec<Op> {
        let mut out = vec![];
        while let Ok(cmd) = self.cmds.try_recv() {
            if let Cmd::Perform { change, .. } = cmd {
                out.push(change);
            }
        }
        out
    }

    fn receive(&mut self, update: Update) {
        self.ui.update(&mut self.cx, |ui, cx| {
            ui.receive(update, t0());
            cx.notify();
        });
        self.cx.run_until_parked();
        self.cx.update_window(self.window, |_, w, cx| w.render_frame(cx)).unwrap();
    }

    fn lane_of(&mut self, task: u128) -> Uuid {
        self.shown().tasks[&uid(task)].lane_id
    }
}

#[test]
fn the_board_shows_each_lane_with_its_cards() {
    let mut s = board(OWNER);
    for lane in [BACKLOG, TODO, DOING, DONE] {
        assert!(s.shows(&id("lane", lane)), "lane {lane}");
    }
    for task in [11, 12, 13, 14] {
        assert!(s.shows(&id("card", task)), "card {task}");
    }
    assert!(!s.shows(&id("card", 21)), "another project's card is not on this board");
}

#[test]
fn dragging_a_card_onto_another_lane_sends_a_move_with_its_neighbours_and_shows_it_at_once() {
    let mut s = board(OWNER);
    // Onto the middle of the only card in In Progress: the lower half lands after it.
    let (from, to) = (id("card", 11), id("card", 13));
    s.act(move |w, cx, _| w.drag_to(eid(&from), eid(&to), cx));
    assert_eq!(s.sent(), vec![Op::MoveTask { id: uid(11), lane_id: uid(DOING), after: Some(uid(13)), before: None }]);
    assert_eq!(s.lane_of(11), uid(DOING), "shown before the server answers");
    assert!(s.shows(&id("card", 11)));
}

#[test]
fn dragging_within_a_lane_reorders_between_neighbours() {
    let mut s = board(OWNER);
    // Footer (b) onto Header (a), upper half: before Header, nothing above it.
    let (from, to) = (id("card", 12), id("card", 11));
    let snap = s.shown();
    let header = s.cx.update_window(s.window, |_, w, _| w.find(eid(&id("card", 11))).bounds()).unwrap();
    let footer = s.cx.update_window(s.window, |_, w, _| w.find(eid(&id("card", 12))).bounds()).unwrap();
    let _ = (from, to, snap);
    s.act(move |w, cx, _| w.drag(footer.center(), header.origin + gpui_kit::point(px(20.), px(4.)), cx));
    assert_eq!(s.sent(), vec![Op::MoveTask { id: uid(12), lane_id: uid(TODO), after: None, before: Some(uid(11)) }]);
    let shown = s.shown();
    assert!(shown.tasks[&uid(12)].position < shown.tasks[&uid(11)].position, "Footer now shows above Header");
}

#[test]
fn a_viewer_cannot_drag_or_add() {
    let mut s = board(VIEWER);
    let (from, to) = (id("card", 11), id("card", 13));
    s.act(move |w, cx, _| w.drag_to(eid(&from), eid(&to), cx));
    assert_eq!(s.sent(), vec![]);
    assert_eq!(s.lane_of(11), uid(TODO));
    assert!(!s.shows(&id("add", TODO)), "no \"+ Add work item\" for a viewer");
    s.press(&format!("{SECONDARY}-n"));
    assert_eq!(s.overlay(), None);
    assert_eq!(s.toasts().len(), 1, "says why: {:?}", s.toasts());
}

#[test]
fn clicking_a_card_opens_its_sheet_and_escape_closes_it() {
    let mut s = board(OWNER);
    s.click(&id("card", 12));
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(12))));
    assert!(s.shows("task-sheet"));
    s.press("escape");
    assert_eq!(s.overlay(), None);
    assert!(!s.shows("task-sheet"));
}

#[test]
fn the_sheet_changes_priority_through_its_picker() {
    let mut s = board(OWNER);
    s.click(&id("card", 12));
    s.click("prop-Priority");
    s.click("opt-priority-high");
    let sent = s.sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    match &sent[0] {
        Op::UpdateTask { id, patch } => {
            assert_eq!(*id, uid(12));
            assert_eq!(patch.priority, Some(Priority::High));
        }
        other => panic!("sent {other:?}"),
    }
    assert_eq!(s.shown().tasks[&uid(12)].priority, Priority::High);
}

#[test]
fn new_work_item_from_the_keyboard_is_created_with_its_own_id_and_shown_at_once() {
    let mut s = board(MEMBER);
    s.press(&format!("{SECONDARY}-n"));
    assert!(matches!(s.overlay(), Some(Overlay::NewTask { project, .. }) if project == uid(WEB)));
    s.type_text("كتابة الاختبارات");
    s.press("enter");
    let sent = s.sent();
    let Some(Op::CreateTask(t)) = sent.first() else { panic!("sent {sent:?}") };
    assert_eq!(t.title, "كتابة الاختبارات");
    assert_eq!(t.lane_id, uid(TODO), "the first To Do lane");
    assert!(!t.id.is_nil());
    let shown = s.shown();
    assert_eq!(shown.tasks[&t.id].title, "كتابة الاختبارات", "on the board before the server answers");
    assert_eq!(s.overlay(), None, "the sheet closed");
    assert!(s.shows(&format!("card-{}", t.id)));
}

#[test]
fn a_new_work_item_needs_a_title() {
    let mut s = board(MEMBER);
    s.press(&format!("{SECONDARY}-n"));
    s.press("enter");
    assert_eq!(s.sent(), vec![]);
    assert!(matches!(s.overlay(), Some(Overlay::NewTask { .. })), "stays open with the message");
}

#[test]
fn offline_the_window_says_so_and_changes_wait() {
    let mut s = board(OWNER);
    s.receive(Update::Status(Conn::Offline { reason: "connection lost".into(), retry_in_secs: 4 }));
    assert!(s.shows("banner"));
    let (from, to) = (id("card", 11), id("card", 13));
    s.act(move |w, cx, _| w.drag_to(eid(&from), eid(&to), cx));
    assert_eq!(s.sent(), vec![]);
    s.press(&format!("{SECONDARY}-n"));
    assert_eq!(s.overlay(), None);
    s.receive(Update::Status(Conn::Live));
    assert!(!s.shows("banner"), "back online");
}

#[test]
fn an_event_from_someone_else_moves_the_card_on_screen() {
    let mut s = board(OWNER);
    let mut t = s.shown().tasks[&uid(11)].clone();
    t.lane_id = uid(DONE);
    t.position = "b".into();
    s.receive(Update::Event(Box::new(event(11, MEMBER, "task.updated", &t))));
    assert_eq!(s.lane_of(11), uid(DONE));
    let done = s.cx.update_window(s.window, |_, w, _| w.find(eid(&id("lane", DONE))).bounds()).unwrap();
    let card = s.cx.update_window(s.window, |_, w, _| w.find(eid(&id("card", 11))).bounds()).unwrap();
    assert!(done.contains(&card.center()), "drawn in Done");
}

#[test]
fn the_command_bar_finds_arabic_text_and_opens_the_work_item() {
    let mut s = board(OWNER);
    s.press(&format!("{SECONDARY}-k"));
    assert_eq!(s.overlay(), Some(Overlay::Palette));
    s.type_text("تصميم");
    s.press("enter");
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(13))));
}

#[test]
fn the_command_bar_runs_commands() {
    let mut s = board(OWNER);
    s.press(&format!("{SECONDARY}-k"));
    s.type_text("archive");
    // "Archive" (the tab) is a command here; pick it with Enter.
    s.press("enter");
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Archive });
    assert_eq!(s.overlay(), None);
}

#[test]
fn only_one_overlay_is_open_at_a_time() {
    let mut s = board(OWNER);
    s.press(&format!("{SECONDARY}-k"));
    s.press(&format!("{SECONDARY}-n"));
    assert!(matches!(s.overlay(), Some(Overlay::NewTask { .. })), "the command bar closed");
    assert!(!s.shows("palette"));
    s.press("escape");
    assert_eq!(s.overlay(), None);
}

#[test]
fn home_shows_my_work_and_project_progress() {
    let mut snap = world(MEMBER);
    for (n, due) in [(11, -2), (12, 3)] {
        let t = snap.tasks.get_mut(&uid(n)).unwrap();
        t.assignee_id = Some(uid(MEMBER));
        t.due_date = Some(today() + Duration::days(due));
    }
    snap.tasks.get_mut(&uid(13)).unwrap().assignee_id = Some(uid(MEMBER));
    let mut s = open(MEMBER, snap, View::Home);
    assert!(s.shows("home"));
    for (row, n) in [("home-assigned", 11), ("home-overdue", 11), ("home-week", 12), ("home-doing", 13)] {
        assert!(s.shows(&format!("{row}-{}", uid(n))), "{row} {n}");
    }
    assert!(!s.shows(&format!("home-overdue-{}", uid(12))));
    assert!(s.shows(&id("home-project", WEB)));
    s.click(&format!("home-overdue-{}", uid(11)));
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(11))));
}

#[test]
fn the_sidebar_goes_where_it_says() {
    let mut s = open(OWNER, world(OWNER), View::Home);
    s.click(&id("nav-project", SECRET));
    assert_eq!(s.view(), View::Project { id: uid(SECRET), tab: Tab::Board });
    s.click("nav-assigned");
    assert_eq!(s.view(), View::Assigned);
    s.click("nav-home");
    assert_eq!(s.view(), View::Home);
}

#[test]
fn a_guest_sees_only_the_projects_they_were_added_to() {
    let mut s = open(GUEST, world(GUEST), View::Home);
    assert!(s.shows(&id("nav-project", WEB)));
    assert!(!s.shows(&id("nav-project", SECRET)));
}

#[test]
fn archived_work_items_are_restored_from_the_archive_tab() {
    let mut snap = world(OWNER);
    snap.tasks.get_mut(&uid(14)).unwrap().archived_at = Some(t0());
    let mut s = open(OWNER, snap, View::Project { id: uid(WEB), tab: Tab::Board });
    assert!(!s.shows(&id("card", 14)), "archived items leave the board");
    s.press(&format!("alt-{SECONDARY}-2"));
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Archive });
    s.click(&id("restore", 14));
    assert_eq!(s.sent(), vec![Op::RestoreTask { id: uid(14) }]);
    assert_eq!(s.shown().tasks[&uid(14)].archived_at, None);
}

#[test]
fn a_filter_hides_the_cards_that_do_not_match() {
    let mut snap = world(OWNER);
    snap.tasks.get_mut(&uid(12)).unwrap().priority = Priority::Urgent;
    let mut s = open(OWNER, snap, View::Project { id: uid(WEB), tab: Tab::Board });
    s.click("filter-Priority");
    assert!(s.shows("dropdown"));
    s.click("opt-priority-urgent");
    assert!(s.shows(&id("card", 12)));
    for other in [11, 13, 14] {
        assert!(!s.shows(&id("card", other)), "card {other} is filtered out");
    }
    s.click("filter-clear");
    assert!(s.shows(&id("card", 11)));
}

#[test]
fn every_command_has_a_menu_item_a_shortcut_and_a_place_in_the_command_bar() {
    let menus = actions::menus();
    let cx = real_text_cx();
    for c in COMMANDS {
        let menu = menus.iter().find(|m| m.name.as_ref() == c.menu.title()).expect("its menu");
        assert!(
            menu.items.iter().any(|i| matches!(i, gpui_kit::MenuItem::Action { name, .. } if name.as_ref() == c.name)),
            "{} is in the {} menu",
            c.name,
            c.menu.title()
        );
        cx.update(|cx| KeyBinding::load(c.keys, (c.action)(), None, false, None, cx)).expect("a valid shortcut");
        // Search opens the command bar itself.
        let hidden = matches!(c.name, "Close" | "Quit OpenBoard Online" | "Search…");
        assert_eq!(c.in_palette, !hidden, "{}", c.name);
    }
    for m in MenuName::ALL {
        assert!(COMMANDS.iter().any(|c| c.menu == m), "{} menu is not empty", m.title());
    }
    let first = palette::items(&world(OWNER), View::Project { id: uid(WEB), tab: Tab::Board }, "");
    assert_eq!(first.first(), Some(&Item::Command(COMMANDS.iter().position(|c| c.name == "New Work Item…").unwrap())));
    assert!(matches!(first.last(), Some(Item::Command(n)) if COMMANDS[*n].name == "Sign Out"), "sign out comes last");
    // On a board every board command is offered.
    let snap = world(OWNER);
    let offered = palette::items(&snap, View::Project { id: uid(WEB), tab: Tab::Board }, "");
    for (i, c) in COMMANDS.iter().enumerate() {
        if c.in_palette && !c.name.contains("Work Item") {
            assert!(offered.contains(&Item::Command(i)), "{} is offered on a board", c.name);
        }
    }
}

#[allow(dead_code)]
fn _root(_: gpui_kit::WindowHandle<Root>) {}
