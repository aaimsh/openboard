//! The changes a person can make, each with the request that asks the server for it and its
//! optimistic effect on the replica. The effect is only shown until the server's own event
//! arrives (design rule 1); the request carries the client's id for creates (design rule 5) and
//! anchors for moves (design rule 4).
use chrono::{DateTime, NaiveDate, Utc};
use ob_shared::access::Level;
use ob_shared::model::{ChannelKind, PinKind, Priority, ProjectRole, TaskKind, TaskStatus, Visibility, WorkspaceRole};
use ob_shared::position;
use ob_shared::records::{
    ChannelMemberRecord, ChannelRecord, DocRecord, LabelRecord, ModuleRecord, PinRecord, ProjectMemberRecord,
    ProjectRecord, ReadState, Snapshot, TaskRecord, Theme,
};
use ob_shared::rules::icon::normalized_icon;
use ob_shared::rules::keys::normalized_key;
use ob_shared::rules::text::normalized_theme_colors;
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

/// A new work item. The id is made here, so a retry after a dropped connection returns the same
/// task instead of a second one.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NewTask {
    pub id: Uuid,
    #[serde(skip)]
    pub project_id: Uuid,
    pub lane_id: Uuid,
    pub title: String,
    pub notes: String,
    pub kind: TaskKind,
    pub priority: Priority,
    pub due_date: Option<NaiveDate>,
    pub module_id: Option<Uuid>,
    pub label_ids: Vec<Uuid>,
    pub assignee_id: Option<Uuid>,
    /// On top of its lane, or at the bottom (Settings, Board).
    pub on_top: bool,
}

/// Fields to change on a task. `None` leaves a field as it is; for the clearable ones,
/// `Some(None)` clears it.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct TaskPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Sent with `notes`: the version the edit started from, so a stale save conflicts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes_version: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<TaskKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due_date: Option<Option<NaiveDate>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_id: Option<Option<Uuid>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee_id: Option<Option<Uuid>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_ids: Option<Vec<Uuid>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NewProject {
    pub id: Uuid,
    pub name: String,
    /// Empty: the server suggests one from the name.
    pub key: String,
    pub visibility: Visibility,
    pub color: String,
}

/// Fields to change on a project; `None` leaves one as it is.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ProjectPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Old `KEY-N` mentions in messages keep the old key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// One emoji, a symbol name, or empty for no icon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
}

/// A new public or private channel, with the id made here.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NewChannel {
    pub id: Uuid,
    pub kind: ChannelKind,
    pub name: String,
    pub topic: String,
    /// For a private channel: who else is in it.
    pub members: Vec<Uuid>,
}

/// A new page, with the id made here. It goes at the end of its parent's pages (or of its place's).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NewDoc {
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    pub parent_id: Option<Uuid>,
    pub title: String,
    pub content: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    CreateTask(NewTask),
    UpdateTask {
        id: Uuid,
        patch: TaskPatch,
    },
    /// To `lane_id`, right after `after` or right before `before`; neither means the top.
    MoveTask {
        id: Uuid,
        lane_id: Uuid,
        after: Option<Uuid>,
        before: Option<Uuid>,
    },
    ArchiveTask {
        id: Uuid,
    },
    RestoreTask {
        id: Uuid,
    },
    DeleteTask {
        id: Uuid,
    },
    CreateProject(NewProject),
    UpdateProject {
        id: Uuid,
        patch: ProjectPatch,
    },
    ArchiveProject {
        id: Uuid,
    },
    UnarchiveProject {
        id: Uuid,
    },
    /// Among the workspace's projects, right after `after` or right before `before`; neither
    /// means the top. Not guests; an archived project keeps its place.
    MoveProject {
        id: Uuid,
        after: Option<Uuid>,
        before: Option<Uuid>,
    },
    /// The project with everything in it, for everyone (its managers).
    DeleteProject {
        id: Uuid,
    },
    CreateLabel {
        id: Uuid,
        project_id: Uuid,
        name: String,
        color: String,
    },
    UpdateLabel {
        id: Uuid,
        name: String,
        color: String,
    },
    DeleteLabel {
        id: Uuid,
    },
    CreateModule {
        id: Uuid,
        project_id: Uuid,
        name: String,
        description: String,
    },
    UpdateModule {
        id: Uuid,
        name: String,
        description: String,
    },
    DeleteModule {
        id: Uuid,
    },
    Pin {
        project_id: Uuid,
        kind: PinKind,
        item_id: Uuid,
    },
    Unpin {
        pin_id: Uuid,
    },
    /// Among this person's pins in its project, right after `after` or right before `before`;
    /// neither means the top.
    MovePin {
        pin_id: Uuid,
        after: Option<Uuid>,
        before: Option<Uuid>,
    },
    /// Someone's role in the workspace (the owner and admins).
    SetRole {
        user: Uuid,
        role: WorkspaceRole,
    },
    /// Signs them out everywhere and unassigns their open work items (the owner and admins).
    Deactivate {
        user: Uuid,
    },
    Reactivate {
        user: Uuid,
    },
    /// Adds someone to a project or changes their role there (the project's managers).
    SetProjectMember {
        project_id: Uuid,
        user: Uuid,
        role: ProjectRole,
    },
    RemoveProjectMember {
        project_id: Uuid,
        user: Uuid,
    },
    /// The signed-in person's own name.
    Rename {
        name: String,
    },
    RevokeInvite {
        id: Uuid,
    },
    /// A message, with the id made here, so a retry posts it once.
    PostMessage {
        id: Uuid,
        channel_id: Uuid,
        body: String,
    },
    /// One's own message.
    EditMessage {
        id: Uuid,
        channel_id: Uuid,
        body: String,
    },
    DeleteMessage {
        id: Uuid,
        channel_id: Uuid,
    },
    /// Moves this person's read mark in a channel up to `seq`.
    MarkRead {
        channel_id: Uuid,
        seq: i64,
    },
    CreateChannel(NewChannel),
    /// The name and topic of a public or private channel.
    UpdateChannel {
        id: Uuid,
        name: String,
        topic: String,
    },
    /// The direct message with `user`, made with `id` unless there is one already.
    OpenDm {
        id: Uuid,
        user: Uuid,
    },
    /// Lets someone into a private channel.
    AddChannelMember {
        channel_id: Uuid,
        user: Uuid,
    },
    /// Takes someone out of a private channel; oneself, to leave it.
    RemoveChannelMember {
        channel_id: Uuid,
        user: Uuid,
    },
    CreateDoc(NewDoc),
    RenameDoc {
        id: Uuid,
        title: String,
    },
    /// Under `parent_id` (none: the top of its place), right after `after` or right before
    /// `before`; neither means the end.
    MoveDoc {
        id: Uuid,
        parent_id: Option<Uuid>,
        after: Option<Uuid>,
        before: Option<Uuid>,
    },
    /// Archives the page with the pages under it.
    ArchiveDoc {
        id: Uuid,
    },
    /// Restores the page with the pages archived with it.
    RestoreDoc {
        id: Uuid,
    },
    /// Saves a page's text; refused if `base_version` is not its version any more.
    SaveDoc {
        id: Uuid,
        base_version: i64,
        content: String,
    },
    /// Saves an earlier revision's text (`content`, shown at once) as a new version.
    RestoreRevision {
        id: Uuid,
        revision: Uuid,
        base_version: i64,
        content: String,
    },
}

/// An HTTP request, relative to `/api/v1`.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub method: reqwest::Method,
    pub path: String,
    pub body: Option<Value>,
}

impl Request {
    fn new(method: reqwest::Method, path: String, body: Option<Value>) -> Self {
        Self { method, path, body }
    }
}

fn to_json<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("request bodies serialize")
}

impl Op {
    /// The record this change is about: the server's event for it carries the same id.
    pub fn entity(&self) -> Uuid {
        match self {
            Op::CreateTask(t) => t.id,
            Op::CreateProject(p) => p.id,
            Op::Pin { item_id, .. } => *item_id,
            Op::Unpin { pin_id } | Op::MovePin { pin_id, .. } => *pin_id,
            Op::SetRole { user, .. }
            | Op::Deactivate { user }
            | Op::Reactivate { user }
            | Op::SetProjectMember { user, .. }
            | Op::RemoveProjectMember { user, .. } => *user,
            Op::Rename { .. } => Uuid::nil(),
            Op::RevokeInvite { id } => *id,
            Op::PostMessage { id, .. } | Op::EditMessage { id, .. } | Op::DeleteMessage { id, .. } => *id,
            Op::MarkRead { channel_id, .. } => *channel_id,
            Op::CreateChannel(c) => c.id,
            Op::UpdateChannel { id, .. } | Op::OpenDm { id, .. } => *id,
            Op::AddChannelMember { user, .. } | Op::RemoveChannelMember { user, .. } => *user,
            Op::CreateDoc(d) => d.id,
            Op::RenameDoc { id, .. }
            | Op::MoveDoc { id, .. }
            | Op::ArchiveDoc { id }
            | Op::RestoreDoc { id }
            | Op::SaveDoc { id, .. }
            | Op::RestoreRevision { id, .. } => *id,
            Op::UpdateTask { id, .. }
            | Op::MoveTask { id, .. }
            | Op::ArchiveTask { id }
            | Op::RestoreTask { id }
            | Op::DeleteTask { id }
            | Op::UpdateProject { id, .. }
            | Op::ArchiveProject { id }
            | Op::UnarchiveProject { id }
            | Op::MoveProject { id, .. }
            | Op::DeleteProject { id }
            | Op::CreateLabel { id, .. }
            | Op::UpdateLabel { id, .. }
            | Op::DeleteLabel { id }
            | Op::CreateModule { id, .. }
            | Op::UpdateModule { id, .. }
            | Op::DeleteModule { id } => *id,
        }
    }

    /// The project the change happens in, for the access check before it is sent. `None` for a
    /// new project (a workspace-level change).
    pub fn project(&self, snap: &Snapshot) -> Option<Uuid> {
        let task = |id: &Uuid| snap.tasks.get(id).map(|t| t.project_id);
        match self {
            Op::CreateTask(t) => Some(t.project_id),
            Op::UpdateTask { id, .. }
            | Op::MoveTask { id, .. }
            | Op::ArchiveTask { id }
            | Op::RestoreTask { id }
            | Op::DeleteTask { id } => task(id),
            Op::CreateProject(_) => None,
            Op::UpdateProject { id, .. }
            | Op::ArchiveProject { id }
            | Op::UnarchiveProject { id }
            | Op::MoveProject { id, .. }
            | Op::DeleteProject { id } => Some(*id),
            Op::CreateLabel { project_id, .. } | Op::CreateModule { project_id, .. } | Op::Pin { project_id, .. } => {
                Some(*project_id)
            }
            Op::UpdateLabel { id, .. } | Op::DeleteLabel { id } => snap.labels.get(id).map(|l| l.project_id),
            Op::UpdateModule { id, .. } | Op::DeleteModule { id } => snap.modules.get(id).map(|m| m.project_id),
            Op::Unpin { pin_id } | Op::MovePin { pin_id, .. } => snap.pins.get(pin_id).map(|p| p.project_id),
            Op::SetProjectMember { project_id, .. } | Op::RemoveProjectMember { project_id, .. } => Some(*project_id),
            Op::SetRole { .. }
            | Op::Deactivate { .. }
            | Op::Reactivate { .. }
            | Op::Rename { .. }
            | Op::RevokeInvite { .. } => None,
            // Chat changes are checked against the channel (see `store::allowed`).
            Op::PostMessage { .. }
            | Op::EditMessage { .. }
            | Op::DeleteMessage { .. }
            | Op::MarkRead { .. }
            | Op::CreateChannel(_)
            | Op::UpdateChannel { .. }
            | Op::OpenDm { .. }
            | Op::AddChannelMember { .. }
            | Op::RemoveChannelMember { .. } => None,
            // Pages are checked against the page (see `store::allowed`).
            Op::CreateDoc(_)
            | Op::RenameDoc { .. }
            | Op::MoveDoc { .. }
            | Op::ArchiveDoc { .. }
            | Op::RestoreDoc { .. }
            | Op::SaveDoc { .. }
            | Op::RestoreRevision { .. } => None,
        }
    }

    /// The page a change is about.
    pub fn doc(&self) -> Option<Uuid> {
        match self {
            Op::CreateDoc(d) => Some(d.id),
            Op::RenameDoc { id, .. }
            | Op::MoveDoc { id, .. }
            | Op::ArchiveDoc { id }
            | Op::RestoreDoc { id }
            | Op::SaveDoc { id, .. }
            | Op::RestoreRevision { id, .. } => Some(*id),
            _ => None,
        }
    }

    /// The channel a chat change happens in.
    pub fn channel(&self) -> Option<Uuid> {
        match self {
            Op::PostMessage { channel_id, .. }
            | Op::EditMessage { channel_id, .. }
            | Op::DeleteMessage { channel_id, .. }
            | Op::MarkRead { channel_id, .. }
            | Op::AddChannelMember { channel_id, .. }
            | Op::RemoveChannelMember { channel_id, .. } => Some(*channel_id),
            Op::CreateChannel(c) => Some(c.id),
            Op::UpdateChannel { id, .. } | Op::OpenDm { id, .. } => Some(*id),
            _ => None,
        }
    }

    pub fn request(&self) -> Request {
        use reqwest::Method as M;
        match self {
            Op::CreateTask(t) => Request::new(M::POST, format!("/projects/{}/tasks", t.project_id), Some(to_json(t))),
            Op::UpdateTask { id, patch } => Request::new(M::PATCH, format!("/tasks/{id}"), Some(to_json(patch))),
            Op::MoveTask { id, lane_id, after, before } => Request::new(
                M::POST,
                format!("/tasks/{id}/move"),
                Some(json!({ "lane_id": lane_id, "after": after, "before": before })),
            ),
            Op::ArchiveTask { id } => Request::new(M::POST, format!("/tasks/{id}/archive"), None),
            Op::RestoreTask { id } => Request::new(M::POST, format!("/tasks/{id}/restore"), None),
            Op::DeleteTask { id } => Request::new(M::DELETE, format!("/tasks/{id}"), None),
            Op::CreateProject(p) => Request::new(M::POST, String::new(), Some(to_json(p))),
            Op::UpdateProject { id, patch } => Request::new(M::PATCH, format!("/projects/{id}"), Some(to_json(patch))),
            Op::ArchiveProject { id } => Request::new(M::POST, format!("/projects/{id}/archive"), None),
            Op::UnarchiveProject { id } => Request::new(M::POST, format!("/projects/{id}/unarchive"), None),
            Op::MoveProject { id, after, before } => {
                Request::new(M::POST, format!("/projects/{id}/move"), Some(json!({ "after": after, "before": before })))
            }
            Op::DeleteProject { id } => Request::new(M::DELETE, format!("/projects/{id}"), None),
            Op::CreateLabel { id, project_id, name, color } => Request::new(
                M::POST,
                format!("/projects/{project_id}/labels"),
                Some(json!({ "id": id, "name": name, "color": color })),
            ),
            Op::UpdateLabel { id, name, color } => {
                Request::new(M::PATCH, format!("/labels/{id}"), Some(json!({ "name": name, "color": color })))
            }
            Op::DeleteLabel { id } => Request::new(M::DELETE, format!("/labels/{id}"), None),
            Op::CreateModule { id, project_id, name, description } => Request::new(
                M::POST,
                format!("/projects/{project_id}/modules"),
                Some(json!({ "id": id, "name": name, "description": description })),
            ),
            Op::UpdateModule { id, name, description } => Request::new(
                M::PATCH,
                format!("/modules/{id}"),
                Some(json!({ "name": name, "description": description })),
            ),
            Op::DeleteModule { id } => Request::new(M::DELETE, format!("/modules/{id}"), None),
            Op::Pin { kind, item_id, .. } => {
                Request::new(M::POST, String::new(), Some(json!({ "kind": kind, "item_id": item_id })))
            }
            Op::Unpin { pin_id } => Request::new(M::DELETE, format!("/pins/{pin_id}"), None),
            Op::MovePin { pin_id, after, before } => {
                Request::new(M::POST, format!("/pins/{pin_id}/move"), Some(json!({ "after": after, "before": before })))
            }
            Op::SetRole { role, .. } => Request::new(M::PATCH, String::new(), Some(json!({ "role": role }))),
            Op::Deactivate { .. } | Op::Reactivate { .. } => Request::new(M::POST, String::new(), None),
            Op::SetProjectMember { project_id, user, role } => {
                Request::new(M::PUT, format!("/projects/{project_id}/members/{user}"), Some(json!({ "role": role })))
            }
            Op::RemoveProjectMember { project_id, user } => {
                Request::new(M::DELETE, format!("/projects/{project_id}/members/{user}"), None)
            }
            Op::Rename { name } => Request::new(M::PATCH, "/me".into(), Some(json!({ "name": name.trim() }))),
            Op::RevokeInvite { .. } => Request::new(M::DELETE, String::new(), None),
            Op::PostMessage { id, channel_id, body } => Request::new(
                M::POST,
                format!("/channels/{channel_id}/messages"),
                Some(json!({ "id": id, "body": body })),
            ),
            Op::EditMessage { id, body, .. } => {
                Request::new(M::PATCH, format!("/messages/{id}"), Some(json!({ "body": body })))
            }
            Op::DeleteMessage { id, .. } => Request::new(M::DELETE, format!("/messages/{id}"), None),
            Op::MarkRead { channel_id, seq } => {
                Request::new(M::POST, format!("/channels/{channel_id}/read"), Some(json!({ "seq": seq })))
            }
            Op::CreateChannel(c) => Request::new(M::POST, String::new(), Some(to_json(c))),
            Op::UpdateChannel { id, name, topic } => {
                Request::new(M::PATCH, format!("/channels/{id}"), Some(json!({ "name": name, "topic": topic })))
            }
            Op::OpenDm { id, user } => Request::new(M::POST, String::new(), Some(json!({ "user_id": user, "id": id }))),
            Op::AddChannelMember { channel_id, user } => {
                Request::new(M::PUT, format!("/channels/{channel_id}/members/{user}"), Some(json!({})))
            }
            Op::RemoveChannelMember { channel_id, user } => {
                Request::new(M::DELETE, format!("/channels/{channel_id}/members/{user}"), None)
            }
            Op::CreateDoc(d) => Request::new(M::POST, String::new(), Some(to_json(d))),
            Op::RenameDoc { id, title } => {
                Request::new(M::PATCH, format!("/docs/{id}"), Some(json!({ "title": title })))
            }
            Op::MoveDoc { id, parent_id, after, before } => Request::new(
                M::POST,
                format!("/docs/{id}/move"),
                Some(json!({ "parent_id": parent_id, "after": after, "before": before })),
            ),
            Op::ArchiveDoc { id } => Request::new(M::POST, format!("/docs/{id}/archive"), None),
            Op::RestoreDoc { id } => Request::new(M::POST, format!("/docs/{id}/restore"), None),
            Op::SaveDoc { id, base_version, content } => Request::new(
                M::PUT,
                format!("/docs/{id}/content"),
                Some(json!({ "base_version": base_version, "content": content })),
            ),
            Op::RestoreRevision { id, revision, base_version, .. } => Request::new(
                M::POST,
                format!("/docs/{id}/revisions/{revision}/restore"),
                Some(json!({ "base_version": base_version })),
            ),
        }
    }

    /// The request, for workspace-level paths that need the workspace id.
    pub fn request_in(&self, ws: Uuid) -> Request {
        let mut req = self.request();
        match self {
            Op::CreateProject(_) => req.path = format!("/workspaces/{ws}/projects"),
            Op::Pin { .. } => req.path = format!("/workspaces/{ws}/pins"),
            Op::SetRole { user, .. } => req.path = format!("/workspaces/{ws}/members/{user}"),
            Op::Deactivate { user } => req.path = format!("/workspaces/{ws}/members/{user}/deactivate"),
            Op::Reactivate { user } => req.path = format!("/workspaces/{ws}/members/{user}/reactivate"),
            Op::RevokeInvite { id } => req.path = format!("/workspaces/{ws}/invites/{id}"),
            Op::CreateChannel(_) => req.path = format!("/workspaces/{ws}/channels"),
            Op::OpenDm { .. } => req.path = format!("/workspaces/{ws}/dms"),
            Op::CreateDoc(_) => req.path = format!("/workspaces/{ws}/docs"),
            _ => {}
        }
        req
    }

    /// Shows the change on `snap` the way the server will make it.
    pub fn apply(&self, snap: &mut Snapshot, now: DateTime<Utc>) {
        match self {
            Op::CreateTask(t) => {
                let position = place_in_lane(snap, t.lane_id, t.id, None, None, t.on_top);
                let task = TaskRecord {
                    id: t.id,
                    project_id: t.project_id,
                    lane_id: t.lane_id,
                    number: 0,
                    title: t.title.trim().to_string(),
                    notes: t.notes.clone(),
                    notes_version: 0,
                    kind: t.kind,
                    priority: t.priority,
                    due_date: t.due_date,
                    position,
                    module_id: t.module_id,
                    assignee_id: t.assignee_id,
                    label_ids: t.label_ids.clone(),
                    created_by: Some(snap.me),
                    created_at: now,
                    updated_at: now,
                    completed_at: None,
                    archived_at: None,
                };
                snap.tasks.insert(t.id, task);
            }
            Op::UpdateTask { id, patch } => {
                if let Some(t) = snap.tasks.get_mut(id) {
                    if let Some(v) = &patch.title {
                        t.title = v.trim().to_string();
                    }
                    if let Some(v) = &patch.notes {
                        t.notes = v.clone();
                    }
                    if let Some(v) = patch.kind {
                        t.kind = v;
                    }
                    if let Some(v) = patch.priority {
                        t.priority = v;
                    }
                    if let Some(v) = patch.due_date {
                        t.due_date = v;
                    }
                    if let Some(v) = patch.module_id {
                        t.module_id = v;
                    }
                    if let Some(v) = patch.assignee_id {
                        t.assignee_id = v;
                    }
                    if let Some(v) = &patch.label_ids {
                        t.label_ids = v.clone();
                    }
                    t.updated_at = now;
                }
            }
            Op::MoveTask { id, lane_id, after, before } => {
                if snap.tasks.contains_key(id) && snap.lanes.contains_key(lane_id) {
                    let position = place_in_lane(snap, *lane_id, *id, *after, *before, true);
                    let t = snap.tasks.get_mut(id).expect("checked above");
                    t.lane_id = *lane_id;
                    t.position = position;
                    t.updated_at = now;
                }
            }
            Op::ArchiveTask { id } => {
                if let Some(t) = snap.tasks.get_mut(id) {
                    t.archived_at = Some(now);
                }
            }
            Op::RestoreTask { id } => {
                if let Some(t) = snap.tasks.get_mut(id) {
                    t.archived_at = None;
                }
            }
            Op::DeleteTask { id } => {
                snap.tasks.remove(id);
                snap.pins.retain(|_, p| p.item_id != *id);
            }
            Op::CreateProject(p) => {
                let last = snap.projects.values().map(|x| x.position.as_str()).max();
                let position = position::key_between(last, None).unwrap_or_else(|_| "~".into());
                snap.projects.insert(
                    p.id,
                    ProjectRecord {
                        id: p.id,
                        key: if p.key.trim().is_empty() {
                            ob_shared::rules::keys::suggested_key(&p.name)
                        } else {
                            p.key.trim().to_uppercase()
                        },
                        name: p.name.trim().to_string(),
                        notes: String::new(),
                        icon: ob_shared::model::DEFAULT_PROJECT_ICON.into(),
                        color: p.color.clone(),
                        // The server's: no colors, Auto, the default intensity.
                        theme: Theme { intensity: ob_shared::model::DEFAULT_THEME_INTENSITY, ..Theme::default() },
                        visibility: p.visibility,
                        position,
                        created_at: now,
                        archived_at: None,
                    },
                );
            }
            Op::UpdateProject { id, patch } => {
                if let Some(p) = snap.projects.get_mut(id) {
                    if let Some(v) = &patch.name {
                        p.name = v.trim().to_string();
                    }
                    if let Some(Ok(v)) = patch.key.as_deref().map(normalized_key) {
                        p.key = v;
                    }
                    if let Some(v) = &patch.notes {
                        p.notes = v.clone();
                    }
                    if let Some(Ok(v)) = patch.icon.as_deref().map(normalized_icon) {
                        p.icon = v;
                    }
                    if let Some(v) = patch.color.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                        p.color = v.to_string();
                    }
                    if let Some(t) = &patch.theme
                        && let Ok(colors) = normalized_theme_colors(&t.colors)
                    {
                        p.theme = Theme {
                            colors,
                            mode: t.mode,
                            intensity: t.intensity.clamp(0, 100),
                            grain: t.grain.clamp(0, 100),
                        };
                    }
                    if let Some(v) = patch.visibility {
                        p.visibility = v;
                    }
                }
            }
            Op::ArchiveProject { id } => {
                if let Some(p) = snap.projects.get_mut(id) {
                    p.archived_at = Some(now);
                }
            }
            Op::UnarchiveProject { id } => {
                if let Some(p) = snap.projects.get_mut(id) {
                    p.archived_at = None;
                }
            }
            Op::MoveProject { id, after, before } => {
                if snap.projects.contains_key(id) {
                    let mut list: Vec<(Uuid, &str)> =
                        snap.projects.values().filter(|p| p.id != *id).map(|p| (p.id, p.position.as_str())).collect();
                    list.sort_by(|a, b| a.1.cmp(b.1));
                    let position = place(&list, *after, *before);
                    snap.projects.get_mut(id).expect("checked above").position = position;
                }
            }
            Op::DeleteProject { id } => ob_shared::replica::remove_project(snap, *id),
            Op::CreateLabel { id, project_id, name, color } => {
                let last =
                    snap.labels.values().filter(|l| l.project_id == *project_id).map(|l| l.position.as_str()).max();
                let position = position::key_between(last, None).unwrap_or_else(|_| "~".into());
                let label = LabelRecord {
                    id: *id,
                    project_id: *project_id,
                    name: name.trim().into(),
                    color: color.clone(),
                    position,
                };
                snap.labels.insert(*id, label);
            }
            Op::UpdateLabel { id, name, color } => {
                if let Some(l) = snap.labels.get_mut(id) {
                    l.name = name.trim().into();
                    l.color = color.clone();
                }
            }
            Op::DeleteLabel { id } => {
                snap.labels.remove(id);
                for t in snap.tasks.values_mut() {
                    t.label_ids.retain(|l| l != id);
                }
            }
            Op::CreateModule { id, project_id, name, description } => {
                let last =
                    snap.modules.values().filter(|m| m.project_id == *project_id).map(|m| m.position.as_str()).max();
                let position = position::key_between(last, None).unwrap_or_else(|_| "~".into());
                let module = ModuleRecord {
                    id: *id,
                    project_id: *project_id,
                    name: name.trim().into(),
                    description: description.clone(),
                    position,
                };
                snap.modules.insert(*id, module);
            }
            Op::UpdateModule { id, name, description } => {
                if let Some(m) = snap.modules.get_mut(id) {
                    m.name = name.trim().into();
                    m.description = description.clone();
                }
            }
            Op::DeleteModule { id } => {
                snap.modules.remove(id);
                snap.pins.retain(|_, p| p.item_id != *id);
                for t in snap.tasks.values_mut() {
                    if t.module_id == Some(*id) {
                        t.module_id = None;
                    }
                }
            }
            Op::Pin { project_id, kind, item_id } => {
                if !snap.pins.values().any(|p| p.item_id == *item_id) {
                    let last =
                        snap.pins.values().filter(|p| p.project_id == *project_id).map(|p| p.position.as_str()).max();
                    let position = position::key_between(last, None).unwrap_or_else(|_| "~".into());
                    // The server makes the pin's id; this stand-in goes when its event arrives.
                    let id = Uuid::new_v5(&Uuid::NAMESPACE_OID, item_id.as_bytes());
                    snap.pins.insert(
                        id,
                        PinRecord { id, project_id: *project_id, kind: *kind, item_id: *item_id, position },
                    );
                }
            }
            Op::Unpin { pin_id } => {
                snap.pins.remove(pin_id);
            }
            Op::MovePin { pin_id, after, before } => {
                if let Some(project) = snap.pins.get(pin_id).map(|p| p.project_id) {
                    let mut list: Vec<(Uuid, &str)> = snap
                        .pins
                        .values()
                        .filter(|p| p.project_id == project && p.id != *pin_id)
                        .map(|p| (p.id, p.position.as_str()))
                        .collect();
                    list.sort_by(|a, b| a.1.cmp(b.1));
                    let position = place(&list, *after, *before);
                    snap.pins.get_mut(pin_id).expect("checked above").position = position;
                }
            }
            Op::SetRole { user, role } => {
                if let Some(p) = snap.people.get_mut(user) {
                    p.role = *role;
                }
                // A guest can't be a manager: their manager rows become editor rows.
                if *role == WorkspaceRole::Guest {
                    for m in snap.project_members.iter_mut().filter(|m| m.user_id == *user) {
                        if m.role == ProjectRole::Manager {
                            m.role = ProjectRole::Editor;
                        }
                    }
                }
                unassign_where_cannot_edit(snap, *user, now);
            }
            Op::Deactivate { user } => {
                if let Some(p) = snap.people.get_mut(user) {
                    p.deactivated = true;
                }
                unassign_open(snap, *user, None, now);
            }
            Op::Reactivate { user } => {
                if let Some(p) = snap.people.get_mut(user) {
                    p.deactivated = false;
                }
            }
            Op::SetProjectMember { project_id, user, role } => {
                snap.project_members.retain(|m| !(m.project_id == *project_id && m.user_id == *user));
                snap.project_members.push(ProjectMemberRecord { project_id: *project_id, user_id: *user, role: *role });
                snap.project_members.sort();
                unassign_where_cannot_edit(snap, *user, now);
            }
            Op::RemoveProjectMember { project_id, user } => {
                snap.project_members.retain(|m| !(m.project_id == *project_id && m.user_id == *user));
                unassign_where_cannot_edit(snap, *user, now);
            }
            Op::Rename { name } => {
                let me = snap.me;
                if let Some(p) = snap.people.get_mut(&me) {
                    p.name = name.trim().to_string();
                }
            }
            Op::RevokeInvite { id } => {
                if let Some(i) = snap.invites.get_mut(id) {
                    i.revoked_at.get_or_insert(now);
                }
            }
            // Posting reads the channel; the message itself shows in the channel's messages.
            Op::PostMessage { channel_id, .. } => {
                if let Some(read) = snap.reads.get_mut(channel_id) {
                    read.last_read_seq = read.newest_seq;
                    read.unread = 0;
                    read.mentions.clear();
                    read.deleted.clear();
                }
            }
            Op::EditMessage { .. } | Op::DeleteMessage { .. } => {}
            Op::MarkRead { channel_id, seq } => {
                if let Some(read) = snap.reads.get_mut(channel_id) {
                    read.last_read_seq = read.last_read_seq.max((*seq).min(read.newest_seq));
                    if read.last_read_seq >= read.newest_seq {
                        read.unread = 0;
                    }
                    let mark = read.last_read_seq;
                    read.mentions.retain(|s| *s > mark);
                    read.deleted.retain(|s| *s > mark);
                }
            }
            Op::CreateChannel(c) => {
                let channel = ChannelRecord {
                    id: c.id,
                    kind: c.kind,
                    name: ob_shared::chat::channel_name(&c.name).unwrap_or_else(|_| c.name.trim().to_lowercase()),
                    topic: c.topic.trim().to_string(),
                    project_id: None,
                    created_by: Some(snap.me),
                    created_at: now,
                };
                if c.kind == ChannelKind::Private {
                    let mut people = vec![snap.me];
                    people.extend(c.members.iter().copied().filter(|m| *m != snap.me));
                    add_channel(snap, channel, &people);
                } else {
                    add_channel(snap, channel, &[]);
                }
            }
            Op::UpdateChannel { id, name, topic } => {
                if let Some(c) = snap.channels.get_mut(id) {
                    c.name = ob_shared::chat::channel_name(name).unwrap_or_else(|_| c.name.clone());
                    c.topic = topic.trim().to_string();
                }
            }
            Op::OpenDm { id, user } => {
                if crate::chat::dm_with(snap, *user).is_none() {
                    let channel = ChannelRecord {
                        id: *id,
                        kind: ChannelKind::Dm,
                        name: String::new(),
                        topic: String::new(),
                        project_id: None,
                        created_by: Some(snap.me),
                        created_at: now,
                    };
                    let me = snap.me;
                    add_channel(snap, channel, &[me, *user]);
                }
            }
            Op::AddChannelMember { channel_id, user } => {
                let m = ChannelMemberRecord { channel_id: *channel_id, user_id: *user };
                if snap.channels.contains_key(channel_id) && !snap.channel_members.contains(&m) {
                    snap.channel_members.push(m);
                    snap.channel_members.sort();
                }
            }
            Op::RemoveChannelMember { channel_id, user } => {
                if *user == snap.me {
                    snap.channels.remove(channel_id);
                    snap.channel_members.retain(|m| m.channel_id != *channel_id);
                    snap.reads.remove(channel_id);
                } else {
                    snap.channel_members.retain(|m| !(m.channel_id == *channel_id && m.user_id == *user));
                }
            }
            Op::CreateDoc(d) => {
                if !snap.docs.contains_key(&d.id) {
                    let position = place_doc(snap, d.project_id, d.parent_id, d.id, None, None);
                    let title =
                        ob_shared::docs::doc_title(&d.title).unwrap_or_else(|_| ob_shared::docs::UNTITLED.into());
                    let me = snap.me;
                    snap.docs.insert(
                        d.id,
                        DocRecord {
                            id: d.id,
                            project_id: d.project_id,
                            parent_id: d.parent_id,
                            title,
                            content: d.content.replace("\r\n", "\n"),
                            version: 1,
                            position,
                            archived_at: None,
                            created_by: Some(me),
                            created_at: now,
                            updated_by: Some(me),
                            updated_at: now,
                        },
                    );
                }
            }
            Op::RenameDoc { id, title } => {
                if let (Some(d), Ok(title)) = (snap.docs.get_mut(id), ob_shared::docs::doc_title(title)) {
                    d.title = title;
                }
            }
            Op::MoveDoc { id, parent_id, after, before } => {
                if let Some(project) = snap.docs.get(id).map(|d| d.project_id) {
                    let position = place_doc(snap, project, *parent_id, *id, *after, *before);
                    let d = snap.docs.get_mut(id).expect("checked above");
                    d.parent_id = *parent_id;
                    d.position = position;
                }
            }
            Op::ArchiveDoc { id } => {
                for page in ob_shared::docs::subtree(&snap.docs, *id) {
                    if let Some(d) = snap.docs.get_mut(&page)
                        && d.archived_at.is_none()
                    {
                        d.archived_at = Some(now);
                        snap.leases.remove(&page);
                    }
                }
            }
            Op::RestoreDoc { id } => {
                let Some(when) = snap.docs.get(id).and_then(|d| d.archived_at) else { return };
                for page in ob_shared::docs::subtree(&snap.docs, *id) {
                    if let Some(d) = snap.docs.get_mut(&page)
                        && d.archived_at == Some(when)
                    {
                        d.archived_at = None;
                    }
                }
                let parent = snap.docs[id].parent_id;
                if parent.is_some_and(|p| snap.docs.get(&p).is_none_or(|p| p.archived_at.is_some())) {
                    let project = snap.docs[id].project_id;
                    let position = place_doc(snap, project, None, *id, None, None);
                    let d = snap.docs.get_mut(id).expect("checked above");
                    d.parent_id = None;
                    d.position = position;
                }
            }
            Op::SaveDoc { id, base_version, content } => {
                let me = snap.me;
                if let Some(d) = snap.docs.get_mut(id)
                    && d.version == *base_version
                {
                    let content = content.replace("\r\n", "\n");
                    if d.content != content {
                        d.content = content;
                        d.version += 1;
                        d.updated_by = Some(me);
                        d.updated_at = now;
                    }
                }
            }
            Op::RestoreRevision { id, base_version, content, .. } => {
                let me = snap.me;
                if let Some(d) = snap.docs.get_mut(id)
                    && d.version == *base_version
                {
                    d.content = content.clone();
                    d.version += 1;
                    d.updated_by = Some(me);
                    d.updated_at = now;
                }
            }
        }
    }
}

/// The position a page gets among the live pages under `parent` in its place: after `after`,
/// before `before`, or at the end. A neighbour that is gone means the end.
fn place_doc(
    snap: &Snapshot,
    project: Option<Uuid>,
    parent: Option<Uuid>,
    page: Uuid,
    after: Option<Uuid>,
    before: Option<Uuid>,
) -> String {
    let list: Vec<(Uuid, &str)> =
        ob_shared::docs::siblings(&snap.docs, project, parent).into_iter().filter(|(id, _)| *id != page).collect();
    position::place(&list, after, before, false)
        .or_else(|_| position::place(&list, None, None, false))
        .unwrap_or_else(|_| "~".into())
}

fn add_channel(snap: &mut Snapshot, channel: ChannelRecord, people: &[Uuid]) {
    let id = channel.id;
    snap.channel_members.retain(|m| m.channel_id != id);
    snap.channel_members.extend(people.iter().map(|user_id| ChannelMemberRecord { channel_id: id, user_id: *user_id }));
    snap.channel_members.sort();
    snap.reads.entry(id).or_insert_with(|| ReadState::new(id));
    snap.channels.insert(id, channel);
}

/// Clears `user` from open work items (not done, not archived), in `project` or everywhere, as
/// the server does when someone is deactivated or can no longer edit.
fn unassign_open(snap: &mut Snapshot, user: Uuid, project: Option<Uuid>, now: DateTime<Utc>) {
    let done: Vec<Uuid> = snap.lanes.values().filter(|l| l.status == TaskStatus::Done).map(|l| l.id).collect();
    for t in snap.tasks.values_mut() {
        if t.assignee_id == Some(user)
            && project.is_none_or(|p| t.project_id == p)
            && !done.contains(&t.lane_id)
            && t.archived_at.is_none()
        {
            t.assignee_id = None;
            t.updated_at = now;
        }
    }
}

/// Someone who can no longer edit a project can't stay assigned there.
fn unassign_where_cannot_edit(snap: &mut Snapshot, user: Uuid, now: DateTime<Utc>) {
    let projects: Vec<Uuid> = snap.projects.keys().copied().collect();
    for project in projects {
        if crate::query::lasting_level_of(snap, user, project) < Level::Edit {
            unassign_open(snap, user, Some(project), now);
        }
    }
}

/// The position a task gets in `lane`: after `after`, before `before`, or at the top (`top`) or
/// bottom, among the lane's other tasks that are not archived. A neighbour that is gone means the
/// same as no neighbour.
fn place_in_lane(
    snap: &Snapshot,
    lane: Uuid,
    task: Uuid,
    after: Option<Uuid>,
    before: Option<Uuid>,
    top: bool,
) -> String {
    let mut list: Vec<(Uuid, &str)> = snap
        .tasks
        .values()
        .filter(|t| t.lane_id == lane && t.id != task && t.archived_at.is_none())
        .map(|t| (t.id, t.position.as_str()))
        .collect();
    list.sort_by(|a, b| a.1.cmp(b.1));
    position::place(&list, after, before, top)
        .or_else(|_| position::place(&list, None, None, top))
        .unwrap_or_else(|_| "0".into())
}

/// The position after `after` or before `before` in a sorted list, or at its top; a neighbour
/// that is gone means the top (projects and pins, as the server places them).
fn place(list: &[(Uuid, &str)], after: Option<Uuid>, before: Option<Uuid>) -> String {
    position::place(list, after, before, true)
        .or_else(|_| position::place(list, None, None, true))
        .unwrap_or_else(|_| "0".into())
}
