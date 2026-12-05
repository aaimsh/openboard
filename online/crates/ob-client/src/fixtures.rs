//! A small workspace for tests: this crate's own and the app's screen tests.
use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use ob_shared::model::{Priority, ProjectRole, TaskKind, TaskStatus, Visibility, WorkspaceRole};
use ob_shared::records::{
    LaneRecord, PersonRecord, ProjectMemberRecord, ProjectRecord, Snapshot, TaskRecord, Theme, WorkspaceRecord,
};
use ob_shared::wire::EventEnvelope;
use uuid::Uuid;

pub fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 5, 9, 0, 0).unwrap()
}

pub fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()
}

pub fn uid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

pub const OWNER: u128 = 1;
pub const MEMBER: u128 = 2;
pub const GUEST: u128 = 3;
pub const VIEWER: u128 = 4;
pub const WEB: u128 = 100;
pub const SECRET: u128 = 200;
/// Lanes of WEB: backlog, todo, doing, done.
pub const BACKLOG: u128 = 101;
pub const TODO: u128 = 102;
pub const DOING: u128 = 103;
pub const DONE: u128 = 104;

pub fn person(n: u128, name: &str, role: WorkspaceRole) -> (Uuid, PersonRecord) {
    let p = PersonRecord {
        id: uid(n),
        name: name.into(),
        email: format!("{}@acme.test", name.to_lowercase().replace(' ', ".")),
        color: "#5f3dc4".into(),
        role,
        deactivated: false,
    };
    (p.id, p)
}

pub fn project(n: u128, key: &str, name: &str, visibility: Visibility, position: &str) -> (Uuid, ProjectRecord) {
    let p = ProjectRecord {
        id: uid(n),
        key: key.into(),
        name: name.into(),
        notes: String::new(),
        icon: "folder".into(),
        color: "indigo".into(),
        theme: Theme::default(),
        visibility,
        position: position.into(),
        created_at: t0(),
        archived_at: None,
    };
    (p.id, p)
}

pub fn lane(n: u128, project: u128, name: &str, status: TaskStatus, position: &str) -> (Uuid, LaneRecord) {
    let l = LaneRecord { id: uid(n), project_id: uid(project), name: name.into(), status, position: position.into() };
    (l.id, l)
}

pub fn task(n: u128, lane_n: u128, number: i64, title: &str, position: &str) -> TaskRecord {
    let project = if lane_n < SECRET { WEB } else { SECRET };
    TaskRecord {
        id: uid(n),
        project_id: uid(project),
        lane_id: uid(lane_n),
        number,
        title: title.into(),
        notes: String::new(),
        notes_version: 0,
        kind: TaskKind::Task,
        priority: Priority::NoPriority,
        due_date: None,
        position: position.into(),
        module_id: None,
        assignee_id: None,
        label_ids: vec![],
        created_by: Some(uid(OWNER)),
        created_at: t0(),
        updated_at: t0(),
        completed_at: None,
        archived_at: None,
    }
}

/// A workspace seen by `me`: WEB (open) with four lanes and four tasks, SECRET (private, the
/// guest is an editor of nothing, the viewer views WEB only).
pub fn world(me: u128) -> Snapshot {
    let people = BTreeMap::from([
        person(OWNER, "Maya Owner", WorkspaceRole::Owner),
        person(MEMBER, "Omar Member", WorkspaceRole::Member),
        person(GUEST, "Gus Guest", WorkspaceRole::Guest),
        person(VIEWER, "Vera Viewer", WorkspaceRole::Member),
    ]);
    let mut projects = BTreeMap::from([
        project(WEB, "WEB", "Website", Visibility::Open, "a"),
        project(SECRET, "SEC", "Secret", Visibility::Private, "b"),
    ]);
    let lanes = BTreeMap::from([
        lane(BACKLOG, WEB, "Backlog", TaskStatus::Backlog, "a"),
        lane(TODO, WEB, "To Do", TaskStatus::Todo, "b"),
        lane(DOING, WEB, "In Progress", TaskStatus::Doing, "c"),
        lane(DONE, WEB, "Done", TaskStatus::Done, "d"),
        lane(201, SECRET, "To Do", TaskStatus::Todo, "a"),
    ]);
    let mut tasks = BTreeMap::new();
    for t in [
        task(11, TODO, 1, "Header", "a"),
        task(12, TODO, 2, "Footer", "b"),
        task(13, DOING, 3, "تصميم الصفحة الرئيسية", "a"),
        task(14, DONE, 4, "Logo", "a"),
        task(21, 201, 1, "Secret plan", "a"),
    ] {
        tasks.insert(t.id, t);
    }
    let project_members = vec![
        ProjectMemberRecord { project_id: uid(WEB), user_id: uid(GUEST), role: ProjectRole::Editor },
        ProjectMemberRecord { project_id: uid(WEB), user_id: uid(VIEWER), role: ProjectRole::Viewer },
    ];
    if me == GUEST || me == VIEWER {
        projects.remove(&uid(SECRET));
        tasks.retain(|_, t| t.project_id == uid(WEB));
    }
    Snapshot {
        workspace: WorkspaceRecord { id: uid(9), name: "Acme".into(), slug: "acme".into() },
        head_seq: 10,
        me: uid(me),
        people,
        projects,
        project_members,
        lanes,
        labels: BTreeMap::new(),
        modules: BTreeMap::new(),
        tasks,
        pins: BTreeMap::new(),
        invites: BTreeMap::new(),
        channels: BTreeMap::new(),
        channel_members: Vec::new(),
        reads: BTreeMap::new(),
    }
}

pub fn event(seq: i64, actor: u128, kind: &str, data: impl serde::Serialize) -> EventEnvelope {
    EventEnvelope {
        seq,
        at: t0(),
        actor: Some(uid(actor)),
        scope: "project".into(),
        scope_id: Some(uid(WEB)),
        kind: kind.into(),
        data: serde_json::to_value(data).unwrap(),
    }
}
