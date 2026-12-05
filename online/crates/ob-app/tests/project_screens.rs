//! M6's project screens, driven like a person would: the Overview tab, Project Settings with the
//! icon picker, the theme editor, and the project's look on the window.
mod common;

use chrono::Duration;
use common::screen::*;
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_client::fixtures::*;
use ob_client::query::Filter;
use ob_shared::records::{LabelRecord, ModuleRecord, Snapshot};

/// WEB with Header overdue and Footer due in 3 days, Logo finished, a label on Header and a
/// module on Footer.
fn planned_world(me: u128) -> Snapshot {
    let mut snap = world(me);
    let l = LabelRecord {
        id: uid(501),
        project_id: uid(WEB),
        name: "Bug".into(),
        color: "red".into(),
        position: "a".into(),
    };
    snap.labels.insert(l.id, l);
    let m = ModuleRecord {
        id: uid(601),
        project_id: uid(WEB),
        name: "Launch".into(),
        description: String::new(),
        position: "a".into(),
    };
    snap.modules.insert(m.id, m);
    let header = snap.tasks.get_mut(&uid(11)).unwrap();
    header.due_date = Some(today() - Duration::days(1));
    header.label_ids = vec![uid(501)];
    let footer = snap.tasks.get_mut(&uid(12)).unwrap();
    footer.due_date = Some(today() + Duration::days(3));
    footer.module_id = Some(uid(601));
    snap.tasks.get_mut(&uid(14)).unwrap().completed_at = Some(t0());
    snap
}

#[test]
fn the_overview_is_the_second_tab_and_shows_the_projects_numbers() {
    let mut s = open(OWNER, planned_world(OWNER), View::Project { id: uid(WEB), tab: Tab::Board });
    assert!(s.shows("tab-Overview"));
    s.press(&format!("alt-{SECONDARY}-2"));
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Overview });
    // Header and Footer to do, the Arabic one in progress, Logo done: 3 open, 1 of 4 done.
    for stat in ["stat-open-3", "stat-in-progress-1", "stat-overdue-1", "stat-done-1", "overview-percent-25"] {
        assert!(s.shows(stat), "{stat}");
    }
    for part in ["progress-done", "progress-doing", "progress-todo"] {
        assert!(s.shows(part), "{part}");
    }
    assert!(!s.shows("progress-backlog"), "no backlog work, no part for it");
    // Due soon: the overdue one first; Recently completed: Logo.
    let (overdue, soon) = (s.bounds(&id("due-soon", 11)), s.bounds(&id("due-soon", 12)));
    assert!(overdue.origin.y < soon.origin.y, "soonest first");
    assert!(s.shows(&id("recently-done", 14)));
    // The prototype's Per lane and Open work per person.
    for lane in [BACKLOG, TODO, DOING, DONE] {
        assert!(s.shows(&id("overview-lane", lane)), "lane {lane}");
    }
    assert!(s.shows(&id("overview-person", OWNER)) && s.shows(&id("overview-person", GUEST)));
    assert!(!s.shows(&id("overview-person", VIEWER)), "a viewer can't be assigned");
    // A work item opens from its row.
    s.click(&id("due-soon", 12));
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(12))));
}

#[test]
fn a_label_or_module_on_the_overview_opens_the_board_filtered_by_it() {
    let mut s = open(OWNER, planned_world(OWNER), View::Project { id: uid(WEB), tab: Tab::Overview });
    s.click(&id("overview-label", 501));
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Board });
    assert!(s.shows(&id("card", 11)) && !s.shows(&id("card", 12)), "only Bug work");
    let filter = s.ui.read_with(&s.cx, |ui, _| ui.filter(uid(WEB)));
    assert_eq!(filter, Filter { label: Some(uid(501)), ..Filter::default() });
    s.go_to(View::Project { id: uid(WEB), tab: Tab::Overview });
    s.click(&id("overview-module", 601));
    assert!(s.shows(&id("card", 12)) && !s.shows(&id("card", 11)), "only Launch work");
}

#[test]
fn an_empty_overview_offers_labels_and_modules_to_those_who_can_edit() {
    let mut s = open(OWNER, world(OWNER), View::Project { id: uid(WEB), tab: Tab::Overview });
    assert!(s.shows("overview-add-labels") && s.shows("overview-add-module"));
    s.click("overview-add-module");
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::LabelsAndModules });
    let mut viewer = open(VIEWER, world(VIEWER), View::Project { id: uid(WEB), tab: Tab::Overview });
    assert!(viewer.shows("overview"));
    assert!(!viewer.shows("overview-add-labels") && !viewer.shows("overview-add-module"));
}
