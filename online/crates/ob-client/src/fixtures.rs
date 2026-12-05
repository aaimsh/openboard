//! A small workspace for tests: this crate's own and the app's screen tests.
use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use ob_shared::model::{ChannelKind, Priority, ProjectRole, TaskKind, TaskStatus, Visibility, WorkspaceRole};
use ob_shared::records::{
    ChannelMemberRecord, ChannelRecord, DocRecord, LaneRecord, MessageRecord, PersonRecord, ProjectMemberRecord,
    ProjectRecord, ReadState, Snapshot, TaskRecord, Theme, WorkspaceRecord,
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
        docs: BTreeMap::new(),
        leases: BTreeMap::new(),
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

// --- Chat ---

/// #general (public), #leads (private: the owner and the member), WEB's channel, and the direct
/// message between the owner and the member.
pub const GENERAL: u128 = 300;
pub const LEADS: u128 = 301;
pub const WEB_CHANNEL: u128 = 302;
pub const DM_OWNER_MEMBER: u128 = 303;

pub fn channel(n: u128, kind: ChannelKind, name: &str, project: Option<u128>, maker: u128) -> ChannelRecord {
    ChannelRecord {
        id: uid(n),
        kind,
        name: name.into(),
        topic: String::new(),
        project_id: project.map(uid),
        created_by: Some(uid(maker)),
        created_at: t0() + chrono::Duration::seconds(n as i64),
    }
}

/// [`world`] with the channels `me` can see, all read.
pub fn chat_world(me: u128) -> Snapshot {
    let mut snap = world(me);
    let all = [
        (channel(GENERAL, ChannelKind::Public, "general", None, OWNER), vec![]),
        (channel(LEADS, ChannelKind::Private, "leads", None, OWNER), vec![OWNER, MEMBER]),
        (channel(WEB_CHANNEL, ChannelKind::Project, "web", Some(WEB), OWNER), vec![]),
        (channel(DM_OWNER_MEMBER, ChannelKind::Dm, "", None, OWNER), vec![OWNER, MEMBER]),
    ];
    let role = snap.people[&uid(me)].role;
    for (c, members) in all {
        let visible = match c.kind {
            ChannelKind::Public => role != WorkspaceRole::Guest,
            ChannelKind::Project => c.project_id.is_some_and(|p| snap.projects.contains_key(&p)),
            ChannelKind::Private | ChannelKind::Dm => members.contains(&me),
        };
        if !visible {
            continue;
        }
        snap.channel_members.extend(members.iter().map(|m| ChannelMemberRecord { channel_id: c.id, user_id: uid(*m) }));
        snap.reads.insert(c.id, ReadState::new(c.id));
        snap.channels.insert(c.id, c);
    }
    snap.channel_members.sort();
    snap
}

pub fn message(channel: u128, seq: i64, author: u128, body: &str) -> MessageRecord {
    MessageRecord {
        id: Uuid::from_u128(channel * 1_000_000 + seq as u128),
        channel_id: uid(channel),
        seq,
        author_id: uid(author),
        body: body.into(),
        mentions: ob_shared::chat::mentioned_people(body),
        created_at: t0() + chrono::Duration::minutes(seq),
        edited_at: None,
        deleted_at: None,
    }
}

/// A chat event in `channel`.
pub fn chat_event(seq: i64, actor: u128, kind: &str, channel: u128, data: impl serde::Serialize) -> EventEnvelope {
    EventEnvelope {
        seq,
        at: t0(),
        actor: Some(uid(actor)),
        scope: "channel".into(),
        scope_id: Some(uid(channel)),
        kind: kind.into(),
        data: serde_json::to_value(data).unwrap(),
    }
}

// --- Pages ---

/// The workspace's handbook, with onboarding under it; WEB's launch plan; SECRET's spec.
pub const HANDBOOK: u128 = 400;
pub const ONBOARDING: u128 = 401;
pub const PLAN: u128 = 402;
pub const SPEC: u128 = 403;

pub fn doc(
    n: u128,
    project: Option<u128>,
    parent: Option<u128>,
    title: &str,
    content: &str,
    position: &str,
) -> DocRecord {
    DocRecord {
        id: uid(n),
        project_id: project.map(uid),
        parent_id: parent.map(uid),
        title: title.into(),
        content: content.into(),
        version: 1,
        position: position.into(),
        archived_at: None,
        created_by: Some(uid(OWNER)),
        created_at: t0(),
        updated_by: Some(uid(OWNER)),
        updated_at: t0(),
    }
}

/// [`world`] with the pages `me` can see.
pub fn docs_world(me: u128) -> Snapshot {
    let mut snap = world(me);
    let role = snap.people[&uid(me)].role;
    for d in [
        doc(HANDBOOK, None, None, "Handbook", "# Handbook\n\nHow we work.", "a"),
        doc(ONBOARDING, None, Some(HANDBOOK), "Onboarding", "Day one.", "a"),
        doc(PLAN, Some(WEB), None, "Launch plan", "خطة الإطلاق", "a"),
        doc(SPEC, Some(SECRET), None, "Spec", "Secret spec", "a"),
    ] {
        let visible = match d.project_id {
            None => role != WorkspaceRole::Guest,
            Some(p) => snap.projects.contains_key(&p),
        };
        if visible {
            snap.docs.insert(d.id, d);
        }
    }
    snap
}

/// A page event in the workspace (`staff`) or a project.
pub fn doc_event(seq: i64, actor: u128, kind: &str, record: &DocRecord) -> EventEnvelope {
    EventEnvelope {
        seq,
        at: t0(),
        actor: Some(uid(actor)),
        scope: if record.project_id.is_some() { "project".into() } else { "staff".into() },
        scope_id: record.project_id,
        kind: kind.into(),
        data: serde_json::to_value(record).unwrap(),
    }
}
