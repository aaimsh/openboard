//! M6 (the Mac app's extras): the Overview's numbers, the done window, where new work items go,
//! moving projects and pins, deleting a project, a project's look, and the import request.
use chrono::{DateTime, Duration, Utc};
use ob_shared::model::{PinKind, TaskStatus, ThemeMode, Visibility, WorkspaceRole};
use ob_shared::records::{LabelRecord, ModuleRecord, PinRecord, Snapshot, Theme};
use serde_json::json;

use super::*;
use crate::calls::{Call, ImportMode};
use crate::ops::{NewTask, Op, ProjectPatch};
use crate::query::{self, DoneWindow, Filter};
use crate::store::{Cmd, Conn, Refusal, Store, Update};

fn live_with(snap: Snapshot) -> Store {
    let mut s = Store::new();
    s.receive(Update::Snapshot(Box::new(snap)), t0());
    s.receive(Update::Status(Conn::Live), t0());
    s
}

fn change(cmd: Cmd) -> Op {
    match cmd {
        Cmd::Perform { change, .. } => change,
        other => panic!("expected a perform, got {other:?}"),
    }
}

fn days(n: i64) -> Duration {
    Duration::days(n)
}

fn now() -> DateTime<Utc> {
    t0() + days(60)
}

fn done(n: u128, number: i64, title: &str, position: &str, completed: Option<DateTime<Utc>>) -> TaskRecord {
    let mut t = task(n, DONE, number, title, position);
    t.completed_at = completed;
    t
}

/// WEB with work in every lane: due dates around today, finished work of different ages, an
/// archived item (never counted), two labels and two modules, people assigned.
fn busy() -> Snapshot {
    let mut s = world(OWNER);
    let today = today();
    let label = |n: u128, name: &str, position: &str| LabelRecord {
        id: uid(n),
        project_id: uid(WEB),
        name: name.into(),
        color: "red".into(),
        position: position.into(),
    };
    s.labels.insert(uid(501), label(501, "Bug", "a"));
    s.labels.insert(uid(502), label(502, "Design", "b"));
    let module = |n: u128, name: &str, position: &str| ModuleRecord {
        id: uid(n),
        project_id: uid(WEB),
        name: name.into(),
        description: String::new(),
        position: position.into(),
    };
    s.modules.insert(uid(601), module(601, "Launch", "a"));
    s.modules.insert(uid(602), module(602, "Later", "b"));
    let mut more = vec![
        task(31, BACKLOG, 5, "Idea", "a"),
        done(32, 6, "Shipped last week", "b", Some(now() - days(6))),
        done(33, 7, "Shipped long ago", "c", Some(now() - days(40))),
    ];
    let mut archived = task(34, TODO, 8, "Archived and due", "z");
    archived.archived_at = Some(t0());
    archived.due_date = Some(today - days(3));
    more.push(archived);
    for t in more {
        s.tasks.insert(t.id, t);
    }
    let t = |s: &mut Snapshot, n: u128| s.tasks.get_mut(&uid(n)).unwrap().clone();
    // Header: overdue, Bug, Launch, Omar. Footer: due in 7 days, Design, Omar. The Arabic item
    // (doing): due in 8 days, Bug, the owner. Logo (done long ago, no time): Bug, Launch.
    let mut header = t(&mut s, 11);
    header.due_date = Some(today - days(2));
    header.label_ids = vec![uid(501)];
    header.module_id = Some(uid(601));
    header.assignee_id = Some(uid(MEMBER));
    let mut footer = t(&mut s, 12);
    footer.due_date = Some(today + days(7));
    footer.label_ids = vec![uid(502)];
    footer.assignee_id = Some(uid(MEMBER));
    let mut arabic = t(&mut s, 13);
    arabic.due_date = Some(today + days(8));
    arabic.label_ids = vec![uid(501)];
    arabic.assignee_id = Some(uid(OWNER));
    let mut logo = t(&mut s, 14);
    logo.label_ids = vec![uid(501)];
    logo.module_id = Some(uid(601));
    logo.due_date = Some(today - days(30));
    for x in [header, footer, arabic, logo] {
        s.tasks.insert(x.id, x);
    }
    s.tasks.get_mut(&uid(32)).unwrap().module_id = Some(uid(601));
    s.tasks.get_mut(&uid(32)).unwrap().assignee_id = Some(uid(MEMBER));
    s
}

fn numbers(v: &[&TaskRecord]) -> Vec<i64> {
    v.iter().map(|t| t.number).collect()
}

#[test]
fn the_overview_counts_like_the_mac_app() {
    let s = busy();
    let o = query::overview(&s, uid(WEB), today());
    // 7 items that are not archived: Idea, Header, Footer, the Arabic one, Logo, and two shipped.
    assert_eq!(o.total, 7);
    assert_eq!((o.open, o.in_progress, o.overdue, o.done), (4, 1, 1, 3), "a done item is never overdue");
    assert_eq!(
        o.by_status,
        vec![(TaskStatus::Done, 3), (TaskStatus::Doing, 1), (TaskStatus::Todo, 2), (TaskStatus::Backlog, 1)]
    );
    assert_eq!(o.percent_done, 43, "3 of 7, rounded");
    // Due within 7 days, overdue ones too, soonest first; not done ones, not archived ones.
    assert_eq!(numbers(&o.due_soon), [1, 2]);
    // Last completed first; one with no completion time last.
    assert_eq!(numbers(&o.recently_completed), [6, 7, 4]);
    let lanes: Vec<(&str, usize)> = o.per_lane.iter().map(|(l, n)| (l.name.as_str(), *n)).collect();
    assert_eq!(lanes, [("Backlog", 1), ("To Do", 2), ("In Progress", 1), ("Done", 3)]);
    // The people who can be assigned (they can edit), by name, with their open work.
    let people: Vec<(&str, usize)> = o.per_person.iter().map(|(p, n)| (p.name.as_str(), *n)).collect();
    assert_eq!(people, [("Gus Guest", 0), ("Maya Owner", 1), ("Omar Member", 2)]);
    let labels: Vec<(&str, usize, usize)> = o.labels.iter().map(|(l, d, t)| (l.name.as_str(), *d, *t)).collect();
    assert_eq!(labels, [("Bug", 1, 3), ("Design", 0, 1)]);
    let modules: Vec<(&str, usize, usize)> = o.modules.iter().map(|(m, d, t)| (m.name.as_str(), *d, *t)).collect();
    assert_eq!(modules, [("Launch", 2, 3), ("Later", 0, 0)]);
}

#[test]
fn the_overview_lists_at_most_eight_and_an_empty_project_is_zero_percent() {
    let mut s = world(OWNER);
    for n in 0..10u128 {
        let mut t = task(700 + n, TODO, 100 + n as i64, "Due", &format!("x{n}"));
        t.due_date = Some(today() + days(1));
        s.tasks.insert(t.id, t);
        let t = done(800 + n, 200 + n as i64, "Done", &format!("y{n}"), Some(now() - days(n as i64)));
        s.tasks.insert(t.id, t);
    }
    let o = query::overview(&s, uid(WEB), today());
    assert_eq!((o.due_soon.len(), o.recently_completed.len()), (8, 8));
    assert_eq!(o.recently_completed[0].number, 200, "the latest first");
    let empty = query::overview(&s, uid(SECRET), today());
    let empty_after = {
        let mut s = s.clone();
        s.tasks.retain(|_, t| t.project_id != uid(SECRET));
        query::overview(&s, uid(SECRET), today()).percent_done
    };
    assert_eq!((empty.total, empty.percent_done), (1, 0));
    assert_eq!(empty_after, 0, "no work items: 0%, not a division by zero");
}

#[test]
fn the_done_window_hides_older_finished_work_and_counts_it() {
    let mut s = world(OWNER);
    // Done: Logo (no completion time), and items finished 3, 10 and 40 days ago.
    for (n, number, age, pos) in [(41, 41, 3, "b"), (42, 42, 10, "c"), (43, 43, 40, "d")] {
        let t = done(n, number, &format!("{age} days"), pos, Some(now() - days(age)));
        s.tasks.insert(t.id, t);
    }
    let shown = |w: DoneWindow| {
        let board = query::board(&s, uid(WEB), &Filter::default(), w.since(now()));
        let lane = board.iter().find(|l| l.lane.status == TaskStatus::Done).unwrap();
        (numbers(&lane.cards), lane.hidden, lane.total)
    };
    assert_eq!(shown(DoneWindow::Week), (vec![4, 41], 2, 4), "no completion time: always shown");
    assert_eq!(shown(DoneWindow::Month), (vec![4, 41, 42], 1, 4));
    assert_eq!(shown(DoneWindow::All), (vec![4, 41, 42, 43], 0, 4));
    assert_eq!(DoneWindow::Week.since(now()), Some(now() - days(7)));
    assert_eq!(DoneWindow::All.since(now()), None);
    // Only Done lanes: an item in another lane with an old completion time (moved back) shows.
    s.tasks.get_mut(&uid(11)).unwrap().completed_at = Some(now() - days(90));
    let board = query::board(&s, uid(WEB), &Filter::default(), DoneWindow::Week.since(now()));
    assert_eq!(numbers(&board[1].cards), [1, 2]);
    // The hidden count is of the items the filters let through.
    s.tasks.get_mut(&uid(43)).unwrap().assignee_id = Some(uid(MEMBER));
    let mine = Filter { assignee: query::AssigneeFilter::Me, ..Default::default() };
    let board = query::board(&s, uid(WEB), &mine, DoneWindow::Week.since(now()));
    assert_eq!(board[3].hidden, 0, "the old item is Omar's, filtered out anyway");
}

#[test]
fn new_work_items_go_to_the_top_or_the_bottom_as_set() {
    for (on_top, expected) in [(true, ["New", "Header", "Footer"]), (false, ["Header", "Footer", "New"])] {
        let mut s = live_with(world(MEMBER));
        let new = NewTask {
            id: uid(77),
            project_id: uid(WEB),
            lane_id: uid(TODO),
            title: "New".into(),
            notes: String::new(),
            kind: TaskKind::Task,
            priority: Priority::NoPriority,
            due_date: None,
            module_id: None,
            label_ids: vec![],
            assignee_id: None,
            on_top,
        };
        let op = change(s.begin(Op::CreateTask(new), t0()).unwrap());
        let board = query::board(s.shown().unwrap(), uid(WEB), &Filter::default(), None);
        let todo: Vec<&str> = board[1].cards.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(todo, expected, "shown at once where the server will put it");
        assert_eq!(op.request().body.unwrap()["on_top"], json!(on_top));
    }
}

#[test]
fn moving_a_project_shows_at_once_and_sends_anchors() {
    let mut snap = world(OWNER);
    let (id, extra) = project(300, "OPS", "Operations", Visibility::Open, "c");
    snap.projects.insert(id, extra);
    let mut s = live_with(snap);
    let names =
        |s: &Store| -> Vec<String> { query::projects(s.shown().unwrap()).0.iter().map(|p| p.name.clone()).collect() };
    assert_eq!(names(&s), ["Website", "Secret", "Operations"]);
    let op = Op::MoveProject { id: uid(300), after: None, before: Some(uid(WEB)) };
    let op = change(s.begin(op, t0()).unwrap());
    assert_eq!(names(&s), ["Operations", "Website", "Secret"]);
    let req = op.request();
    assert_eq!((req.method.as_str(), req.path.as_str()), ("POST", format!("/projects/{}/move", uid(300)).as_str()));
    assert_eq!(req.body.unwrap(), json!({ "after": null, "before": uid(WEB) }));
}

#[test]
fn guests_cannot_reorder_projects_and_archived_ones_keep_their_place() {
    let mut s = live_with(world(GUEST));
    let op = Op::MoveProject { id: uid(WEB), after: None, before: None };
    assert_eq!(s.begin(op, t0()).unwrap_err(), Refusal::NotAllowed);
    let mut snap = world(OWNER);
    snap.projects.get_mut(&uid(SECRET)).unwrap().archived_at = Some(t0());
    let mut s = live_with(snap);
    let op = Op::MoveProject { id: uid(SECRET), after: None, before: Some(uid(WEB)) };
    assert_eq!(s.begin(op, t0()).unwrap_err(), Refusal::NotAllowed);
}

#[test]
fn deleting_a_project_takes_everything_in_it_away_at_once_and_needs_manage() {
    let mut snap = docs_world(OWNER);
    snap.pins.insert(
        uid(901),
        PinRecord { id: uid(901), project_id: uid(WEB), kind: PinKind::Task, item_id: uid(11), position: "a".into() },
    );
    let channel = channel(WEB_CHANNEL, ob_shared::model::ChannelKind::Project, "web", Some(WEB), OWNER);
    snap.channels.insert(channel.id, channel);
    let mut s = live_with(snap);
    let op = change(s.begin(Op::DeleteProject { id: uid(WEB) }, t0()).unwrap());
    let shown = s.shown().unwrap();
    assert!(!shown.projects.contains_key(&uid(WEB)));
    assert!(shown.tasks.values().all(|t| t.project_id != uid(WEB)));
    assert!(shown.lanes.values().all(|l| l.project_id != uid(WEB)));
    assert!(shown.pins.is_empty());
    assert!(shown.docs.values().all(|d| d.project_id != Some(uid(WEB))), "its pages go too");
    assert!(!shown.channels.contains_key(&uid(WEB_CHANNEL)), "and its channel");
    let req = op.request();
    assert_eq!((req.method.as_str(), req.path), ("DELETE", format!("/projects/{}", uid(WEB))));
    // A member (edit on an open project) can't; a project manager can.
    let mut s = live_with(world(MEMBER));
    assert_eq!(s.begin(Op::DeleteProject { id: uid(WEB) }, t0()).unwrap_err(), Refusal::NotAllowed);
}

#[test]
fn moving_a_pin_shows_at_once_among_its_projects_pins() {
    let mut snap = world(MEMBER);
    let pin = |n: u128, item: u128, kind: PinKind, position: &str| PinRecord {
        id: uid(n),
        project_id: uid(WEB),
        kind,
        item_id: uid(item),
        position: position.into(),
    };
    for p in [pin(901, 11, PinKind::Task, "a"), pin(902, 12, PinKind::Task, "b"), pin(903, 13, PinKind::Task, "c")] {
        snap.pins.insert(p.id, p);
    }
    let mut s = live_with(snap);
    let order = |s: &Store| -> Vec<i64> {
        query::pinned(s.shown().unwrap())
            .iter()
            .map(|(_, item)| match item {
                query::Pinned::Task(t) => t.number,
                query::Pinned::Module(_) => 0,
            })
            .collect()
    };
    assert_eq!(order(&s), [1, 2, 3]);
    let op = change(s.begin(Op::MovePin { pin_id: uid(903), after: None, before: Some(uid(901)) }, t0()).unwrap());
    assert_eq!(order(&s), [3, 1, 2]);
    let req = op.request();
    assert_eq!(req.path, format!("/pins/{}/move", uid(903)));
    assert_eq!(req.body.unwrap(), json!({ "after": null, "before": uid(901) }));
    // Someone else's pin isn't in this person's copy: nothing to move.
    let op = Op::MovePin { pin_id: uid(999), after: None, before: None };
    assert_eq!(s.begin(op, t0()).unwrap_err(), Refusal::NotAllowed);
}

#[test]
fn pinned_groups_the_pins_by_project_in_the_workspaces_order() {
    let mut snap = world(MEMBER);
    // Secret first in the workspace's order; Member can't see it (private, not in it).
    snap.projects.get_mut(&uid(SECRET)).unwrap().position = "0".into();
    let (id, ops) = project(300, "OPS", "Operations", Visibility::Open, "c");
    snap.projects.insert(id, ops);
    let (id, rota_lane) = lane(301, 300, "To Do", TaskStatus::Todo, "a");
    snap.lanes.insert(id, rota_lane);
    let mut rota = task(31, 301, 1, "Rota", "a");
    rota.project_id = uid(300);
    snap.tasks.insert(rota.id, rota);
    let module = ModuleRecord {
        id: uid(601),
        project_id: uid(WEB),
        name: "Launch".into(),
        description: String::new(),
        position: "a".into(),
    };
    snap.modules.insert(module.id, module);
    snap.tasks.get_mut(&uid(14)).unwrap().archived_at = Some(t0());
    let pin = |n: u128, project: u128, item: u128, kind: PinKind, position: &str| PinRecord {
        id: uid(n),
        project_id: uid(project),
        kind,
        item_id: uid(item),
        position: position.into(),
    };
    for p in [
        pin(901, WEB, 12, PinKind::Task, "b"),
        pin(902, WEB, 601, PinKind::Module, "a"),
        pin(903, 300, 31, PinKind::Task, "a"),
        // An archived work item's pin, and one in a project Member can't see: not shown.
        pin(904, WEB, 14, PinKind::Task, "c"),
        pin(905, SECRET, 21, PinKind::Task, "a"),
    ] {
        snap.pins.insert(p.id, p);
    }
    let s = live_with(snap);
    let groups = query::pinned_by_project(s.shown().unwrap());
    let shape: Vec<(uuid::Uuid, Vec<uuid::Uuid>)> =
        groups.iter().map(|(p, pins)| (p.id, pins.iter().map(|(pin, _)| pin.id).collect())).collect();
    assert_eq!(shape, vec![(uid(WEB), vec![uid(902), uid(901)]), (uid(300), vec![uid(903)])]);
    assert!(matches!(groups[0].1[0].1, query::Pinned::Module(m) if m.name == "Launch"));
}

#[test]
fn a_projects_look_and_key_change_at_once_and_only_what_changed_is_sent() {
    let mut s = live_with(world(OWNER));
    let theme =
        Theme { colors: vec!["#6E5BF0".into(), "#C45BD8".into()], mode: ThemeMode::Dark, intensity: 60, grain: 20 };
    let patch = ProjectPatch {
        key: Some(" site ".into()),
        icon: Some("🚀".into()),
        theme: Some(theme.clone()),
        ..Default::default()
    };
    let op = change(s.begin(Op::UpdateProject { id: uid(WEB), patch }, t0()).unwrap());
    let p = &s.shown().unwrap().projects[&uid(WEB)];
    assert_eq!((p.key.as_str(), p.icon.as_str(), &p.theme), ("SITE", "🚀", &theme));
    assert_eq!(query::task_ref(s.shown().unwrap(), &s.shown().unwrap().tasks[&uid(11)]), "SITE-1");
    let body = op.request().body.unwrap();
    assert_eq!(
        body,
        json!({ "key": " site ", "icon": "🚀",
                "theme": { "colors": ["#6E5BF0", "#C45BD8"], "mode": "dark", "intensity": 60, "grain": 20 } })
    );
    // Editors can't change a project's look.
    let mut s = live_with(world(GUEST));
    let patch = ProjectPatch { icon: Some("folder".into()), ..Default::default() };
    assert_eq!(s.begin(Op::UpdateProject { id: uid(WEB), patch }, t0()).unwrap_err(), Refusal::NotAllowed);
}

#[test]
fn a_new_project_shows_the_servers_look_at_once_its_icon_and_the_default_theme() {
    let mut s = live_with(world(OWNER));
    let id = uuid::Uuid::new_v4();
    let new = crate::ops::NewProject {
        id,
        name: "Mobile".into(),
        key: String::new(),
        visibility: ob_shared::model::Visibility::Open,
        color: "teal".into(),
    };
    s.begin(Op::CreateProject(new), t0()).unwrap();
    let p = &s.shown().unwrap().projects[&id];
    assert_eq!(p.icon, ob_shared::model::DEFAULT_PROJECT_ICON);
    // As the server makes it: no colors (the project color shows), Auto, the default intensity.
    let theme = Theme { intensity: ob_shared::model::DEFAULT_THEME_INTENSITY, ..Theme::default() };
    assert_eq!(p.theme, theme);
}

#[test]
fn an_import_goes_to_the_workspace_with_its_mode_and_who_sees_new_projects() {
    let file = json!({ "format": "openboard", "version": 8, "projects": [] });
    let call = Call::Import { mode: ImportMode::Replace, visibility: Visibility::Private, file: file.clone() };
    let req = call.request_in(uid(9));
    assert_eq!(req.method.as_str(), "POST");
    assert_eq!(req.path, format!("/workspaces/{}/import?mode=replace&visibility=private", uid(9)));
    assert_eq!(req.body, Some(file));
    let merge = Call::Import { mode: ImportMode::Merge, visibility: Visibility::Open, file: json!({}) };
    assert!(merge.request_in(uid(9)).path.ends_with("/import?mode=merge&visibility=open"));
    assert!(!format!("{merge:?}").contains("format"), "the file stays out of logs");
    // Only the owner and admins import.
    let mut owner = world(OWNER);
    assert!(query::can_import(&owner));
    owner.people.get_mut(&uid(OWNER)).unwrap().role = WorkspaceRole::Member;
    assert!(!query::can_import(&owner));
}

#[test]
fn an_import_summary_says_what_came_in_and_what_was_left_out() {
    use ob_shared::wire::ImportSummary;
    let plain = ImportSummary { projects: 1, tasks: 12, ..Default::default() };
    assert_eq!(crate::calls::import_text(&plain), "Imported 1 project and 12 work items.");
    let rest = ImportSummary {
        projects: 5,
        tasks: 1,
        skipped_cycles: 3,
        skipped_pins: 1,
        renumbered: 2,
        ..Default::default()
    };
    assert_eq!(
        crate::calls::import_text(&rest),
        "Imported 5 projects and 1 work item. Cycles aren't part of OpenBoard Online: 3 were left out. \
         1 pin was left out. 2 work items got new numbers: theirs were taken."
    );
}
