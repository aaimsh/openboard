use chrono::Days;
use ob_shared::access::Level;
use ob_shared::records::LabelRecord;

use super::*;
use crate::query::{self, AssigneeFilter, Filter};

fn titles(v: &[&TaskRecord]) -> Vec<String> {
    v.iter().map(|t| t.title.clone()).collect()
}

#[test]
fn each_person_sees_projects_by_the_one_access_rule() {
    let s = world(OWNER);
    assert_eq!(query::level(&s, uid(SECRET)), Level::Manage);
    let s = world(MEMBER);
    assert_eq!(query::level(&s, uid(WEB)), Level::Edit);
    assert_eq!(query::level(&s, uid(SECRET)), Level::None);
    let names: Vec<&str> = query::projects(&s).0.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Website"], "a private project without a row is hidden");
    assert_eq!(query::level(&world(VIEWER), uid(WEB)), Level::View);
    let mut s = world(OWNER);
    s.projects.get_mut(&uid(SECRET)).unwrap().archived_at = Some(t0());
    let (active, archived) = query::projects(&s);
    assert_eq!((active.len(), archived.len()), (1, 1));
}

#[test]
fn the_board_lists_lanes_and_cards_in_order_without_archived_cards() {
    let mut s = world(OWNER);
    s.tasks.get_mut(&uid(12)).unwrap().archived_at = Some(t0());
    let board = query::board(&s, uid(WEB), &Filter::default(), None);
    let lanes: Vec<&str> = board.iter().map(|l| l.lane.name.as_str()).collect();
    assert_eq!(lanes, ["Backlog", "To Do", "In Progress", "Done"]);
    assert_eq!(titles(&board[1].cards), ["Header"]);
    assert_eq!(titles(&query::archived_tasks(&s, uid(WEB))), ["Footer"]);
}

#[test]
fn filters_combine_and_keep_lane_totals() {
    let mut s = world(OWNER);
    let label = LabelRecord {
        id: uid(300),
        project_id: uid(WEB),
        name: "Bug".into(),
        color: "red".into(),
        position: "a".into(),
    };
    s.labels.insert(label.id, label);
    let t = s.tasks.get_mut(&uid(11)).unwrap();
    t.assignee_id = Some(uid(OWNER));
    t.label_ids = vec![uid(300)];
    t.priority = Priority::High;
    s.tasks.get_mut(&uid(12)).unwrap().assignee_id = Some(uid(MEMBER));
    let only = |f: Filter| titles(&query::board(&s, uid(WEB), &f, None)[1].cards);
    assert_eq!(only(Filter { assignee: AssigneeFilter::Me, ..Default::default() }), ["Header"]);
    assert_eq!(only(Filter { assignee: AssigneeFilter::Person(uid(MEMBER)), ..Default::default() }), ["Footer"]);
    assert_eq!(only(Filter { assignee: AssigneeFilter::Unassigned, ..Default::default() }), Vec::<String>::new());
    assert_eq!(
        only(Filter { label: Some(uid(300)), priority: Some(Priority::High), ..Default::default() }),
        ["Header"]
    );
    assert_eq!(
        only(Filter { label: Some(uid(300)), priority: Some(Priority::Low), ..Default::default() }),
        Vec::<String>::new()
    );
    let f = Filter { assignee: AssigneeFilter::Me, ..Default::default() };
    assert_eq!(query::board(&s, uid(WEB), &f, None)[1].total, 2, "the lane count is before filtering");
}

#[test]
fn only_people_who_can_edit_can_be_assigned() {
    let mut s = world(OWNER);
    s.people.get_mut(&uid(MEMBER)).unwrap().deactivated = true;
    let names: Vec<&str> = query::assignable(&s, uid(WEB)).iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Gus Guest", "Maya Owner"], "not the viewer, not the deactivated member");
    let names: Vec<&str> = query::assignable(&s, uid(SECRET)).iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Maya Owner"]);
}

#[test]
fn home_groups_open_work_by_due_date_and_progress() {
    let mut s = world(OWNER);
    let day = |n: i64| if n < 0 { today() - Days::new(-n as u64) } else { today() + Days::new(n as u64) };
    s.tasks.get_mut(&uid(11)).unwrap().due_date = Some(day(-1));
    s.tasks.get_mut(&uid(12)).unwrap().due_date = Some(day(7));
    s.tasks.get_mut(&uid(13)).unwrap().due_date = Some(day(8));
    s.tasks.get_mut(&uid(14)).unwrap().due_date = Some(day(-3));
    s.tasks.get_mut(&uid(13)).unwrap().assignee_id = Some(uid(OWNER));
    let h = query::home(&s, today());
    assert_eq!(titles(&h.overdue), ["Header"], "done work is never overdue");
    assert_eq!(titles(&h.due_this_week), ["Footer"], "today through 7 days ahead");
    assert_eq!(titles(&h.in_progress), ["تصميم الصفحة الرئيسية"]);
    assert_eq!(titles(&h.assigned), ["تصميم الصفحة الرئيسية"]);
    let web = h.projects.iter().find(|p| p.project.key == "WEB").unwrap();
    assert_eq!((web.open, web.percent), (3, 25));
    assert!(query::is_overdue(&s, &s.tasks[&uid(11)], today()));
    assert!(!query::is_overdue(&s, &s.tasks[&uid(14)], today()));
}

#[test]
fn search_folds_arabic_and_never_shows_hidden_or_archived_work() {
    let s = world(OWNER);
    let r = query::search(&s, "تَصميم", 7);
    assert_eq!(titles(&r.tasks), ["تصميم الصفحة الرئيسية"], "tashkeel is ignored");
    let r = query::search(&s, "web-2", 7);
    assert_eq!(titles(&r.tasks), ["Footer"]);
    let member = world(MEMBER);
    let r = query::search(&member, "secret", 7);
    assert!(r.is_empty(), "a hidden project's work is not found");
    let mut s = world(OWNER);
    s.tasks.get_mut(&uid(12)).unwrap().archived_at = Some(t0());
    assert!(query::search(&s, "footer", 7).tasks.is_empty());
    assert_eq!(query::search(&s, "website", 7).projects.len(), 1);
}

#[test]
fn ids_and_initials() {
    let s = world(OWNER);
    assert_eq!(query::task_ref(&s, &s.tasks[&uid(12)]), "WEB-2");
    assert_eq!(query::initials("Maya Owner"), "MO");
    assert_eq!(query::initials("مريم"), "م");
}
