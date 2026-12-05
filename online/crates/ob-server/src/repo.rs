//! Reading records from the database in the shape `ob_shared::records` sends them.
use chrono::{DateTime, NaiveDate, Utc};
use ob_shared::model::{ChannelKind, PinKind, Priority, ProjectRole, TaskKind, TaskStatus, Visibility, WorkspaceRole};
use ob_shared::records::{
    ChannelMemberRecord, ChannelRecord, DocLease, DocRecord, InviteProjectRecord, InviteRecord, LabelRecord,
    LaneRecord, MessageRecord, ModuleRecord, PersonRecord, PinRecord, ProjectMemberRecord, ProjectRecord, ReadState,
    RevisionNote, RevisionRecord, TaskRecord, Theme, WorkspaceRecord,
};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};

fn text<T>(value: &str, parse: fn(&str) -> Option<T>) -> T {
    parse(value).unwrap_or_else(|| panic!("the schema's CHECK allows only known values, got {value:?}"))
}

pub async fn workspace(conn: &mut PgConnection, ws: Uuid) -> ApiResult<WorkspaceRecord> {
    let (id, name, slug): (Uuid, String, String) =
        sqlx::query_as("SELECT id, name, slug FROM workspace WHERE id = $1").bind(ws).fetch_one(conn).await?;
    Ok(WorkspaceRecord { id, name, slug })
}

const PERSON: &str = "SELECT u.id, u.name, u.email, u.color, m.role, m.deactivated_at IS NOT NULL
    FROM workspace_member m JOIN app_user u ON u.id = m.user_id";

type PersonRow = (Uuid, String, String, String, String, bool);

fn person_of((id, name, email, color, role, deactivated): PersonRow) -> PersonRecord {
    PersonRecord { id, name, email, color, role: text(&role, WorkspaceRole::parse), deactivated }
}

pub async fn person(conn: &mut PgConnection, ws: Uuid, user: Uuid) -> ApiResult<PersonRecord> {
    let row: Option<PersonRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{PERSON} WHERE m.workspace_id = $1 AND m.user_id = $2")))
            .bind(ws)
            .bind(user)
            .fetch_optional(conn)
            .await?;
    row.map(person_of).ok_or_else(ApiError::not_found)
}

/// The people `viewer` can see.
pub async fn people(conn: &mut PgConnection, ws: Uuid, viewer: Uuid) -> ApiResult<Vec<PersonRecord>> {
    let rows: Vec<PersonRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{PERSON} WHERE m.workspace_id = $1 AND m.user_id IN (SELECT ob_visible_people($1, $2)) ORDER BY u.name, u.id"
    )))
    .bind(ws)
    .bind(viewer)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(person_of).collect())
}

#[derive(sqlx::FromRow)]
struct ProjectRow {
    id: Uuid,
    key: String,
    name: String,
    notes: String,
    icon: String,
    color: String,
    theme: sqlx::types::Json<Theme>,
    visibility: String,
    position: String,
    created_at: DateTime<Utc>,
    archived_at: Option<DateTime<Utc>>,
}

const PROJECT: &str =
    "SELECT id, key, name, notes, icon, color, theme, visibility, position, created_at, archived_at FROM project";

impl From<ProjectRow> for ProjectRecord {
    fn from(r: ProjectRow) -> Self {
        ProjectRecord {
            id: r.id,
            key: r.key,
            name: r.name,
            notes: r.notes,
            icon: r.icon,
            color: r.color,
            theme: r.theme.0,
            visibility: text(&r.visibility, Visibility::parse),
            position: r.position,
            created_at: r.created_at,
            archived_at: r.archived_at,
        }
    }
}

pub async fn project(conn: &mut PgConnection, id: Uuid) -> ApiResult<ProjectRecord> {
    let row: Option<ProjectRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{PROJECT} WHERE id = $1"))).bind(id).fetch_optional(conn).await?;
    row.map(Into::into).ok_or_else(ApiError::not_found)
}

pub async fn projects(conn: &mut PgConnection, ids: &[Uuid]) -> ApiResult<Vec<ProjectRecord>> {
    let rows: Vec<ProjectRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{PROJECT} WHERE id = ANY($1) ORDER BY position")))
            .bind(ids)
            .fetch_all(conn)
            .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub async fn project_members(conn: &mut PgConnection, projects: &[Uuid]) -> ApiResult<Vec<ProjectMemberRecord>> {
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT project_id, user_id, role FROM project_member WHERE project_id = ANY($1) ORDER BY project_id, user_id",
    )
    .bind(projects)
    .fetch_all(conn)
    .await?;
    let mut out: Vec<ProjectMemberRecord> = rows
        .into_iter()
        .map(|(project_id, user_id, role)| ProjectMemberRecord {
            project_id,
            user_id,
            role: text(&role, ProjectRole::parse),
        })
        .collect();
    out.sort();
    Ok(out)
}

pub async fn lanes(conn: &mut PgConnection, projects: &[Uuid]) -> ApiResult<Vec<LaneRecord>> {
    let rows: Vec<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, project_id, name, status, position FROM lane WHERE project_id = ANY($1) ORDER BY project_id, position",
    )
    .bind(projects)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, project_id, name, status, position)| LaneRecord {
            id,
            project_id,
            name,
            status: text(&status, TaskStatus::parse),
            position,
        })
        .collect())
}

pub async fn lane(conn: &mut PgConnection, id: Uuid) -> ApiResult<LaneRecord> {
    let rows: Vec<(Uuid, Uuid, String, String, String)> =
        sqlx::query_as("SELECT id, project_id, name, status, position FROM lane WHERE id = $1")
            .bind(id)
            .fetch_all(conn)
            .await?;
    rows.into_iter()
        .map(|(id, project_id, name, status, position)| LaneRecord {
            id,
            project_id,
            name,
            status: text(&status, TaskStatus::parse),
            position,
        })
        .next()
        .ok_or_else(ApiError::not_found)
}

pub async fn labels(conn: &mut PgConnection, projects: &[Uuid]) -> ApiResult<Vec<LabelRecord>> {
    let rows: Vec<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, project_id, name, color, position FROM label WHERE project_id = ANY($1) ORDER BY project_id, position",
    )
    .bind(projects)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, project_id, name, color, position)| LabelRecord { id, project_id, name, color, position })
        .collect())
}

pub async fn label(conn: &mut PgConnection, id: Uuid) -> ApiResult<LabelRecord> {
    let row: Option<(Uuid, Uuid, String, String, String)> =
        sqlx::query_as("SELECT id, project_id, name, color, position FROM label WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await?;
    row.map(|(id, project_id, name, color, position)| LabelRecord { id, project_id, name, color, position })
        .ok_or_else(ApiError::not_found)
}

pub async fn modules(conn: &mut PgConnection, projects: &[Uuid]) -> ApiResult<Vec<ModuleRecord>> {
    let rows: Vec<(Uuid, Uuid, String, String, String)> = sqlx::query_as(
        "SELECT id, project_id, name, description, position FROM module WHERE project_id = ANY($1) ORDER BY project_id, position",
    )
    .bind(projects)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, project_id, name, description, position)| ModuleRecord {
            id,
            project_id,
            name,
            description,
            position,
        })
        .collect())
}

pub async fn module(conn: &mut PgConnection, id: Uuid) -> ApiResult<ModuleRecord> {
    let row: Option<(Uuid, Uuid, String, String, String)> =
        sqlx::query_as("SELECT id, project_id, name, description, position FROM module WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await?;
    row.map(|(id, project_id, name, description, position)| ModuleRecord {
        id,
        project_id,
        name,
        description,
        position,
    })
    .ok_or_else(ApiError::not_found)
}

#[derive(sqlx::FromRow)]
struct TaskRow {
    id: Uuid,
    project_id: Uuid,
    lane_id: Uuid,
    number: i64,
    title: String,
    notes: String,
    notes_version: i64,
    kind: String,
    priority: String,
    due_date: Option<NaiveDate>,
    position: String,
    module_id: Option<Uuid>,
    assignee_id: Option<Uuid>,
    label_ids: Vec<Uuid>,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    completed_at: Option<DateTime<Utc>>,
    archived_at: Option<DateTime<Utc>>,
}

const TASK: &str = "SELECT t.id, t.project_id, t.lane_id, t.number, t.title, t.notes, t.notes_version, t.kind,
    t.priority, t.due_date, t.position, t.module_id, t.assignee_id,
    coalesce((SELECT array_agg(tl.label_id ORDER BY l.position) FROM task_label tl JOIN label l ON l.id = tl.label_id
              WHERE tl.task_id = t.id), '{}') AS label_ids,
    t.created_by, t.created_at, t.updated_at, t.completed_at, t.archived_at
    FROM task t";

impl From<TaskRow> for TaskRecord {
    fn from(r: TaskRow) -> Self {
        TaskRecord {
            id: r.id,
            project_id: r.project_id,
            lane_id: r.lane_id,
            number: r.number,
            title: r.title,
            notes: r.notes,
            notes_version: r.notes_version,
            kind: text(&r.kind, TaskKind::parse),
            priority: text(&r.priority, Priority::parse),
            due_date: r.due_date,
            position: r.position,
            module_id: r.module_id,
            assignee_id: r.assignee_id,
            label_ids: r.label_ids,
            created_by: r.created_by,
            created_at: r.created_at,
            updated_at: r.updated_at,
            completed_at: r.completed_at,
            archived_at: r.archived_at,
        }
    }
}

pub async fn task(conn: &mut PgConnection, id: Uuid) -> ApiResult<TaskRecord> {
    let row: Option<TaskRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{TASK} WHERE t.id = $1"))).bind(id).fetch_optional(conn).await?;
    row.map(Into::into).ok_or_else(ApiError::not_found)
}

pub async fn tasks_by_id(conn: &mut PgConnection, ids: &[Uuid]) -> ApiResult<Vec<TaskRecord>> {
    let rows: Vec<TaskRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{TASK} WHERE t.id = ANY($1) ORDER BY t.lane_id, t.position")))
            .bind(ids)
            .fetch_all(conn)
            .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub async fn tasks_in_projects(conn: &mut PgConnection, projects: &[Uuid]) -> ApiResult<Vec<TaskRecord>> {
    let rows: Vec<TaskRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{TASK} WHERE t.project_id = ANY($1) ORDER BY t.lane_id, t.position"
    )))
    .bind(projects)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// id, project_id, kind, task_id, module_id, position
pub type PinRow = (Uuid, Uuid, String, Option<Uuid>, Option<Uuid>, String);

pub async fn pins(conn: &mut PgConnection, ws: Uuid, user: Uuid, projects: &[Uuid]) -> ApiResult<Vec<PinRecord>> {
    let rows: Vec<PinRow> = sqlx::query_as(
        "SELECT id, project_id, kind, task_id, module_id, position FROM pin
         WHERE workspace_id = $1 AND user_id = $2 AND project_id = ANY($3) ORDER BY project_id, position",
    )
    .bind(ws)
    .bind(user)
    .bind(projects)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(pin_of).collect())
}

pub fn pin_of((id, project_id, kind, task, module, position): PinRow) -> PinRecord {
    PinRecord {
        id,
        project_id,
        kind: text(&kind, PinKind::parse),
        item_id: task.or(module).expect("a pin points at a task or a module"),
        position,
    }
}

#[derive(sqlx::FromRow)]
struct InviteRow {
    id: Uuid,
    role: String,
    projects: sqlx::types::Json<Vec<InviteProjectRecord>>,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    max_uses: i32,
    uses: i32,
    revoked_at: Option<DateTime<Utc>>,
}

/// The workspace's invites (or the ones named), newest first.
pub async fn invites(conn: &mut PgConnection, ws: Uuid, only: Option<&[Uuid]>) -> ApiResult<Vec<InviteRecord>> {
    let rows: Vec<InviteRow> = sqlx::query_as(
        "SELECT i.id, i.role, i.created_by, i.created_at, i.expires_at, i.max_uses, i.uses, i.revoked_at,
             coalesce((SELECT json_agg(json_build_object('project_id', ip.project_id, 'role', ip.role)
                                       ORDER BY ip.project_id)
                       FROM invite_project ip WHERE ip.invite_id = i.id), '[]') AS projects
         FROM invite i
         WHERE i.workspace_id = $1 AND ($2::uuid[] IS NULL OR i.id = ANY($2))
         ORDER BY i.created_at DESC, i.id",
    )
    .bind(ws)
    .bind(only)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| InviteRecord {
            id: r.id,
            role: text(&r.role, WorkspaceRole::parse),
            projects: r.projects.0,
            created_by: r.created_by,
            created_at: r.created_at,
            expires_at: r.expires_at,
            max_uses: r.max_uses,
            uses: r.uses,
            revoked_at: r.revoked_at,
        })
        .collect())
}

/// One invite, for its event.
pub async fn invite(conn: &mut PgConnection, ws: Uuid, id: Uuid) -> ApiResult<InviteRecord> {
    invites(conn, ws, Some(&[id])).await?.pop().ok_or_else(ApiError::not_found)
}

// --- Chat ---

#[derive(sqlx::FromRow)]
struct ChannelRow {
    id: Uuid,
    kind: String,
    name: String,
    topic: String,
    project_id: Option<Uuid>,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
}

const CHANNEL: &str = "SELECT id, kind, name, topic, project_id, created_by, created_at FROM channel";

impl From<ChannelRow> for ChannelRecord {
    fn from(r: ChannelRow) -> Self {
        ChannelRecord {
            id: r.id,
            kind: text(&r.kind, ChannelKind::parse),
            name: r.name,
            topic: r.topic,
            project_id: r.project_id,
            created_by: r.created_by,
            created_at: r.created_at,
        }
    }
}

pub async fn channel(conn: &mut PgConnection, id: Uuid) -> ApiResult<ChannelRecord> {
    let row: Option<ChannelRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{CHANNEL} WHERE id = $1"))).bind(id).fetch_optional(conn).await?;
    row.map(Into::into).ok_or_else(ApiError::not_found)
}

/// In the order they were made.
pub async fn channels(conn: &mut PgConnection, ids: &[Uuid]) -> ApiResult<Vec<ChannelRecord>> {
    let rows: Vec<ChannelRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{CHANNEL} WHERE id = ANY($1) ORDER BY created_at, id")))
            .bind(ids)
            .fetch_all(conn)
            .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub async fn project_channel(conn: &mut PgConnection, project: Uuid) -> ApiResult<ChannelRecord> {
    let row: Option<ChannelRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{CHANNEL} WHERE project_id = $1")))
        .bind(project)
        .fetch_optional(conn)
        .await?;
    row.map(Into::into).ok_or_else(ApiError::not_found)
}

/// The people in these channels (only private channels and direct messages have any), sorted.
pub async fn channel_members(conn: &mut PgConnection, channels: &[Uuid]) -> ApiResult<Vec<ChannelMemberRecord>> {
    let rows: Vec<(Uuid, Uuid)> =
        sqlx::query_as("SELECT channel_id, user_id FROM channel_member WHERE channel_id = ANY($1)")
            .bind(channels)
            .fetch_all(conn)
            .await?;
    let mut out: Vec<ChannelMemberRecord> =
        rows.into_iter().map(|(channel_id, user_id)| ChannelMemberRecord { channel_id, user_id }).collect();
    out.sort();
    Ok(out)
}

type ReadRow = (Uuid, i64, i64, i64, Vec<i64>, Vec<i64>);

/// `user`'s read state in each of these channels: after their mark, the messages by others that
/// aren't deleted (and which of them mention `user`), and the ones that were deleted.
pub async fn read_states(conn: &mut PgConnection, user: Uuid, channels: &[Uuid]) -> ApiResult<Vec<ReadState>> {
    let rows: Vec<ReadRow> = sqlx::query_as(
        "SELECT c.id, coalesce(r.last_read_seq, 0), c.message_seq,
                (SELECT count(*) FROM message m
                 WHERE m.channel_id = c.id AND m.seq > coalesce(r.last_read_seq, 0) AND m.author_id <> $1
                   AND m.deleted_at IS NULL),
                coalesce((SELECT array_agg(m.seq ORDER BY m.seq) FROM message m
                          WHERE m.channel_id = c.id AND m.seq > coalesce(r.last_read_seq, 0) AND m.author_id <> $1
                            AND m.deleted_at IS NULL
                            AND EXISTS (SELECT 1 FROM message_mention mm WHERE mm.message_id = m.id AND mm.user_id = $1)), '{}'),
                coalesce((SELECT array_agg(m.seq ORDER BY m.seq) FROM message m
                          WHERE m.channel_id = c.id AND m.seq > coalesce(r.last_read_seq, 0) AND m.author_id <> $1
                            AND m.deleted_at IS NOT NULL), '{}')
         FROM channel c LEFT JOIN channel_read r ON r.channel_id = c.id AND r.user_id = $1
         WHERE c.id = ANY($2)",
    )
    .bind(user)
    .bind(channels)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(channel_id, last_read_seq, newest_seq, unread, mentions, deleted)| ReadState {
            channel_id,
            last_read_seq,
            newest_seq,
            unread,
            mentions,
            deleted,
        })
        .collect())
}

pub async fn read_state(conn: &mut PgConnection, user: Uuid, channel: Uuid) -> ApiResult<ReadState> {
    read_states(conn, user, &[channel]).await?.pop().ok_or_else(ApiError::not_found)
}

#[derive(sqlx::FromRow)]
struct MessageRow {
    id: Uuid,
    channel_id: Uuid,
    seq: i64,
    author_id: Uuid,
    body: String,
    mentions: Vec<Uuid>,
    created_at: DateTime<Utc>,
    edited_at: Option<DateTime<Utc>>,
    deleted_at: Option<DateTime<Utc>>,
}

const MESSAGE: &str = "SELECT m.id, m.channel_id, m.seq, m.author_id, m.body,
        coalesce((SELECT array_agg(mm.user_id ORDER BY mm.user_id) FROM message_mention mm WHERE mm.message_id = m.id), '{}') AS mentions,
        m.created_at, m.edited_at, m.deleted_at
    FROM message m";

impl From<MessageRow> for MessageRecord {
    fn from(r: MessageRow) -> Self {
        MessageRecord {
            id: r.id,
            channel_id: r.channel_id,
            seq: r.seq,
            author_id: r.author_id,
            body: r.body,
            mentions: r.mentions,
            created_at: r.created_at,
            edited_at: r.edited_at,
            deleted_at: r.deleted_at,
        }
    }
}

pub async fn message(conn: &mut PgConnection, id: Uuid) -> ApiResult<MessageRecord> {
    let row: Option<MessageRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{MESSAGE} WHERE m.id = $1"))).bind(id).fetch_optional(conn).await?;
    row.map(Into::into).ok_or_else(ApiError::not_found)
}

/// Up to `limit` messages of a channel before `before` (the newest when `None`), oldest first.
pub async fn messages(
    conn: &mut PgConnection,
    channel: Uuid,
    before: Option<i64>,
    limit: i64,
) -> ApiResult<Vec<MessageRecord>> {
    let rows: Vec<MessageRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{MESSAGE} WHERE m.channel_id = $1 AND ($2::bigint IS NULL OR m.seq < $2) ORDER BY m.seq DESC LIMIT $3"
    )))
    .bind(channel)
    .bind(before)
    .bind(limit)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().rev().map(Into::into).collect())
}

pub async fn messages_by_id(conn: &mut PgConnection, ids: &[Uuid]) -> ApiResult<Vec<MessageRecord>> {
    let rows: Vec<MessageRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{MESSAGE} WHERE m.id = ANY($1)")))
        .bind(ids)
        .fetch_all(conn)
        .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

// --- Pages ---

#[derive(sqlx::FromRow)]
struct DocRow {
    id: Uuid,
    project_id: Option<Uuid>,
    parent_id: Option<Uuid>,
    title: String,
    content: String,
    content_version: i64,
    position: String,
    archived_at: Option<DateTime<Utc>>,
    created_by: Option<Uuid>,
    created_at: DateTime<Utc>,
    updated_by: Option<Uuid>,
    updated_at: DateTime<Utc>,
}

const DOC: &str = "SELECT id, project_id, parent_id, title, content, content_version, position, archived_at,
                          created_by, created_at, updated_by, updated_at FROM doc";

impl From<DocRow> for DocRecord {
    fn from(r: DocRow) -> Self {
        DocRecord {
            id: r.id,
            project_id: r.project_id,
            parent_id: r.parent_id,
            title: r.title,
            content: r.content,
            version: r.content_version,
            position: r.position,
            archived_at: r.archived_at,
            created_by: r.created_by,
            created_at: r.created_at,
            updated_by: r.updated_by,
            updated_at: r.updated_at,
        }
    }
}

pub async fn doc(conn: &mut PgConnection, id: Uuid) -> ApiResult<DocRecord> {
    let row: Option<DocRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{DOC} WHERE id = $1"))).bind(id).fetch_optional(conn).await?;
    row.map(Into::into).ok_or_else(ApiError::not_found)
}

/// In tree order within each place: by position.
pub async fn docs(conn: &mut PgConnection, ids: &[Uuid]) -> ApiResult<Vec<DocRecord>> {
    let rows: Vec<DocRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{DOC} WHERE id = ANY($1) ORDER BY position, id")))
            .bind(ids)
            .fetch_all(conn)
            .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Who holds the lease on these pages now.
pub async fn leases(conn: &mut PgConnection, ids: &[Uuid]) -> ApiResult<Vec<DocLease>> {
    let rows: Vec<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, editing_user_id, editing_until FROM doc
         WHERE id = ANY($1) AND editing_user_id IS NOT NULL AND editing_until > now()
         ORDER BY id",
    )
    .bind(ids)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().map(|(doc_id, user_id, until)| DocLease { doc_id, user_id, until }).collect())
}

/// A page's revisions, newest first.
pub async fn revisions(conn: &mut PgConnection, doc: Uuid) -> ApiResult<Vec<RevisionRecord>> {
    type Row = (Uuid, Uuid, i64, String, Option<Uuid>, String, DateTime<Utc>);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, doc_id, version, content, actor_id, note, at FROM doc_revision
         WHERE doc_id = $1 ORDER BY at DESC, version DESC",
    )
    .bind(doc)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, doc_id, version, content, actor_id, note, at)| RevisionRecord {
            id,
            doc_id,
            version,
            content,
            actor_id,
            note: text(&note, RevisionNote::parse),
            at,
        })
        .collect())
}
