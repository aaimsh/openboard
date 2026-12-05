//! Reading records from the database in the shape `ob_shared::records` sends them.
use chrono::{DateTime, NaiveDate, Utc};
use ob_shared::model::{PinKind, Priority, ProjectRole, TaskKind, TaskStatus, Visibility, WorkspaceRole};
use ob_shared::records::{
    InviteProjectRecord, InviteRecord, LabelRecord, LaneRecord, ModuleRecord, PersonRecord, PinRecord,
    ProjectMemberRecord, ProjectRecord, TaskRecord, Theme, WorkspaceRecord,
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
