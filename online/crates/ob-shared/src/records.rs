//! The records the server sends: in snapshots and as event data. Events that create or change
//! something carry the whole record, so a replica applies them without asking again.
use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::{PinKind, Priority, ProjectRole, TaskKind, TaskStatus, ThemeMode, Visibility, WorkspaceRole};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRecord {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonRecord {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub color: String,
    pub role: WorkspaceRole,
    pub deactivated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Theme {
    #[serde(default)]
    pub colors: Vec<String>,
    #[serde(default)]
    pub mode: ThemeMode,
    #[serde(default = "default_intensity")]
    pub intensity: i64,
    #[serde(default)]
    pub grain: i64,
}

fn default_intensity() -> i64 {
    crate::model::DEFAULT_THEME_INTENSITY
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectRecord {
    pub id: Uuid,
    pub key: String,
    pub name: String,
    pub notes: String,
    pub icon: String,
    pub color: String,
    pub theme: Theme,
    pub visibility: Visibility,
    pub position: String,
    pub created_at: DateTime<Utc>,
    pub archived_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProjectMemberRecord {
    pub project_id: Uuid,
    pub user_id: Uuid,
    pub role: ProjectRole,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaneRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub status: TaskStatus,
    pub position: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LabelRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub color: String,
    pub position: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub description: String,
    pub position: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub lane_id: Uuid,
    pub number: i64,
    pub title: String,
    pub notes: String,
    pub notes_version: i64,
    pub kind: TaskKind,
    pub priority: Priority,
    pub due_date: Option<NaiveDate>,
    pub position: String,
    pub module_id: Option<Uuid>,
    pub assignee_id: Option<Uuid>,
    pub label_ids: Vec<Uuid>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub archived_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub kind: PinKind,
    pub item_id: Uuid,
    pub position: String,
}

/// A project an invite adds its guest or member to, with their role there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct InviteProjectRecord {
    pub project_id: Uuid,
    pub role: ProjectRole,
}

/// An invite link as the owner and admins see it. The link itself is shown once, when it is
/// made: the server keeps only its hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteRecord {
    pub id: Uuid,
    pub role: WorkspaceRole,
    /// Ordered by project id.
    pub projects: Vec<InviteProjectRecord>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub max_uses: i32,
    pub uses: i32,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl InviteRecord {
    /// It still works: not revoked, not expired, not used up.
    pub fn is_open(&self, now: DateTime<Utc>) -> bool {
        self.revoked_at.is_none() && self.expires_at > now && self.uses < self.max_uses
    }
}

/// What one person may see of a workspace, as of `head_seq`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub workspace: WorkspaceRecord,
    pub head_seq: i64,
    pub me: Uuid,
    pub people: BTreeMap<Uuid, PersonRecord>,
    pub projects: BTreeMap<Uuid, ProjectRecord>,
    pub project_members: Vec<ProjectMemberRecord>,
    pub lanes: BTreeMap<Uuid, LaneRecord>,
    pub labels: BTreeMap<Uuid, LabelRecord>,
    pub modules: BTreeMap<Uuid, ModuleRecord>,
    pub tasks: BTreeMap<Uuid, TaskRecord>,
    pub pins: BTreeMap<Uuid, PinRecord>,
    /// The invites, for the owner and admins only.
    #[serde(default)]
    pub invites: BTreeMap<Uuid, InviteRecord>,
}

/// One project's share of a snapshot, sent when someone gains access to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectBundle {
    pub head_seq: i64,
    pub project: ProjectRecord,
    pub project_members: Vec<ProjectMemberRecord>,
    pub lanes: Vec<LaneRecord>,
    pub labels: Vec<LabelRecord>,
    pub modules: Vec<ModuleRecord>,
    pub tasks: Vec<TaskRecord>,
}

/// Event data for deletions and access changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deleted {
    pub id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessChange {
    pub user_id: Uuid,
    pub project_id: Uuid,
}

/// Event data that names one person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserRef {
    pub user_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberChange {
    pub user_id: Uuid,
    pub person: PersonRecord,
}
