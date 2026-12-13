//! The records the server sends: in snapshots and as event data. Events that create or change
//! something carry the whole record, so a replica applies them without asking again.
use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::{
    ChannelKind, PinKind, Priority, ProjectRole, TaskKind, TaskStatus, ThemeMode, TokenScope, Visibility, WorkspaceRole,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceRecord {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct PersonRecord {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub color: String,
    pub role: WorkspaceRole,
    pub deactivated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ProjectMemberRecord {
    pub project_id: Uuid,
    pub user_id: Uuid,
    pub role: ProjectRole,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct LaneRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub status: TaskStatus,
    pub position: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct LabelRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub color: String,
    pub position: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ModuleRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub name: String,
    pub description: String,
    pub position: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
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
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct PinRecord {
    pub id: Uuid,
    pub project_id: Uuid,
    pub kind: PinKind,
    pub item_id: Uuid,
    pub position: String,
}

/// A project an invite adds its guest or member to, with their role there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct InviteProjectRecord {
    pub project_id: Uuid,
    pub role: ProjectRole,
}

/// An invite link as the owner and admins see it. The link itself is shown once, when it is
/// made: the server keeps only its hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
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

/// A channel as its people see it. A project's channel is named after the project's key, has the
/// project's name as its topic and follows access to the project. A direct message has no name:
/// the app shows the other person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ChannelRecord {
    pub id: Uuid,
    pub kind: ChannelKind,
    pub name: String,
    pub topic: String,
    pub project_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

/// Someone in a private channel or a direct message. Only these rows let people into those.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ChannelMemberRecord {
    pub channel_id: Uuid,
    pub user_id: Uuid,
}

/// How far one person has read a channel, and what is unread after that: messages by other people
/// that aren't deleted. Counted by the server; events keep it current.
///
/// `newest_seq` and `deleted` let a replica apply a message event twice without counting it twice
/// (events that a bundle fetched later already counted come again after it).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ReadState {
    pub channel_id: Uuid,
    pub last_read_seq: i64,
    /// The newest message's seq; 0 for a channel without messages.
    pub newest_seq: i64,
    pub unread: i64,
    /// The seqs of the unread messages that mention this person, in order.
    pub mentions: Vec<i64>,
    /// The seqs of messages by others after the read mark that were deleted, in order. They don't
    /// count as unread.
    pub deleted: Vec<i64>,
}

impl ReadState {
    pub fn new(channel_id: Uuid) -> Self {
        Self { channel_id, last_read_seq: 0, newest_seq: 0, unread: 0, mentions: Vec::new(), deleted: Vec::new() }
    }
}

/// A message. `seq` counts within its channel. A deleted message keeps its place, author and time,
/// and loses its text and mentions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct MessageRecord {
    pub id: Uuid,
    pub channel_id: Uuid,
    pub seq: i64,
    pub author_id: Uuid,
    pub body: String,
    /// The people it mentions.
    pub mentions: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
    pub edited_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
}

/// A comment on a work item. A deleted comment keeps its place, author and time, and loses its
/// text and mentions. Comments are not in the snapshot: a work item's are read when its sheet opens,
/// and kept current by the project's events.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct CommentRecord {
    pub id: Uuid,
    pub task_id: Uuid,
    pub project_id: Uuid,
    pub author_id: Uuid,
    pub body: String,
    /// The people it mentions.
    pub mentions: Vec<Uuid>,
    pub created_at: DateTime<Utc>,
    pub edited_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
}

/// A file put in the workspace (an image or any other file), for text to show or link to:
/// `@[name](image:<id>)` or `@[name](file:<id>)`. It is kept where it was put: a project (its work
/// items, comments and pages), a channel, or the workspace's pages; whoever can see that place can
/// read it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct FileRecord {
    pub id: Uuid,
    pub name: String,
    /// The type it is served as: an image's own, else `application/octet-stream`.
    pub content_type: String,
    pub size: i64,
    /// Shown in the text (PNG, JPEG, GIF, WebP or AVIF), not only linked to.
    pub image: bool,
    pub project_id: Option<Uuid>,
    pub channel_id: Option<Uuid>,
    pub uploaded_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

/// A channel's creation or change as an event: the channel and, for private channels and direct
/// messages, its people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ChannelChange {
    pub channel: ChannelRecord,
    #[serde(default)]
    pub members: Vec<Uuid>,
}

/// One channel's share of a snapshot, sent when someone is let into it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ChannelBundle {
    pub head_seq: i64,
    pub channel: ChannelRecord,
    pub members: Vec<ChannelMemberRecord>,
    pub read: ReadState,
}

/// Event data for being let into, or out of, a private channel or a direct message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ChannelAccess {
    pub user_id: Uuid,
    pub channel_id: Uuid,
}

/// A page: in the workspace (no project) or in a project, at the top of its place or under
/// another page of the same place. `version` counts saves of its text; a save names the version it
/// was based on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DocRecord {
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    pub parent_id: Option<Uuid>,
    pub title: String,
    pub content: String,
    pub version: i64,
    /// Its place among the pages under the same parent.
    pub position: String,
    pub archived_at: Option<DateTime<Utc>>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    /// Who last saved its text, and when.
    pub updated_by: Option<Uuid>,
    pub updated_at: DateTime<Utc>,
}

/// Who is editing a page, until when. Only they can save it until then; typing renews it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DocLease {
    pub doc_id: Uuid,
    pub user_id: Uuid,
    pub until: DateTime<Utc>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "lowercase")]
pub enum RevisionNote {
    Created,
    Edited,
    Restored,
}

impl RevisionNote {
    pub fn as_str(self) -> &'static str {
        match self {
            RevisionNote::Created => "created",
            RevisionNote::Edited => "edited",
            RevisionNote::Restored => "restored",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "created" => Some(RevisionNote::Created),
            "edited" => Some(RevisionNote::Edited),
            "restored" => Some(RevisionNote::Restored),
            _ => None,
        }
    }
}

/// A page's text as it was after a save (saves by one person close together fold into one).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RevisionRecord {
    pub id: Uuid,
    pub doc_id: Uuid,
    /// The page's version this revision holds.
    pub version: i64,
    pub content: String,
    pub actor_id: Option<Uuid>,
    pub note: RevisionNote,
    pub at: DateTime<Utc>,
}

/// What one person may see of a workspace, as of `head_seq`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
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
    /// The channels this person can see; their messages are fetched page by page.
    #[serde(default)]
    pub channels: BTreeMap<Uuid, ChannelRecord>,
    /// The people in the private channels and direct messages above.
    #[serde(default)]
    pub channel_members: Vec<ChannelMemberRecord>,
    /// This person's read state, for every channel above.
    #[serde(default)]
    pub reads: BTreeMap<Uuid, ReadState>,
    /// The pages this person can see, with their text.
    #[serde(default)]
    pub docs: BTreeMap<Uuid, DocRecord>,
    /// Who was editing which of those pages when the snapshot was read. Changes arrive live, not
    /// as events.
    #[serde(default)]
    pub leases: BTreeMap<Uuid, DocLease>,
}

/// One project's share of a snapshot, sent when someone gains access to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ProjectBundle {
    pub head_seq: i64,
    pub project: ProjectRecord,
    pub project_members: Vec<ProjectMemberRecord>,
    pub lanes: Vec<LaneRecord>,
    pub labels: Vec<LabelRecord>,
    pub modules: Vec<ModuleRecord>,
    pub tasks: Vec<TaskRecord>,
    /// The project's channel and this person's read state in it.
    #[serde(default)]
    pub channel: Option<ChannelRecord>,
    #[serde(default)]
    pub read: Option<ReadState>,
    /// The project's pages and who is editing them.
    #[serde(default)]
    pub docs: Vec<DocRecord>,
    #[serde(default)]
    pub leases: Vec<DocLease>,
}

/// Event data for deletions and access changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct Deleted {
    pub id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct AccessChange {
    pub user_id: Uuid,
    pub project_id: Uuid,
}

/// Event data that names one person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct UserRef {
    pub user_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct MemberChange {
    pub user_id: Uuid,
    pub person: PersonRecord,
}

/// One of a person's API tokens, as their Account lists it. The secret is never in it: it is
/// shown once, in [`MadeApiToken`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ApiTokenRecord {
    pub id: Uuid,
    pub name: String,
    pub scope: TokenScope,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    /// `None`: never expires.
    pub expires_at: Option<DateTime<Utc>>,
}

/// What making a token answers: the token, and its secret, this once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct MadeApiToken {
    pub token: ApiTokenRecord,
    pub secret: String,
}
