//! Lanes, labels and modules of a project.
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::Utc;
use ob_shared::access::Level;
use ob_shared::fold::fold;
use ob_shared::model::TaskStatus;
use ob_shared::position::key_between;
use ob_shared::records::{Deleted, LabelRecord, LaneRecord, ModuleRecord};
use ob_shared::rules::lanes::{check_deletable, check_movable, check_status_change, new_lane_index};
use ob_shared::rules::status::completed_at;
use ob_shared::rules::text::required_text;
use ob_shared::wire::EventKind;
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::access::{Owner, project_of, require};
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};
use crate::repo;
use crate::service::common::{Anchors, position_in};
use crate::service::projects::member_for_project;
use crate::state::AppState;

/// Locks the project row: the first lock of any change to its lanes, labels, modules or numbers.
pub async fn lock_project(conn: &mut PgConnection, project: Uuid) -> ApiResult<()> {
    sqlx::query("SELECT 1 FROM project WHERE id = $1 FOR UPDATE").bind(project).execute(conn).await?;
    Ok(())
}

async fn owner_member(state: &AppState, session: Session, owner: Owner, id: Uuid) -> ApiResult<(Member, Uuid)> {
    // The workspace comes from the row's project; a missing row answers 404.
    let ws: Option<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT p.workspace_id FROM {} t JOIN project p ON p.id = t.project_id WHERE t.id = $1",
        match owner {
            Owner::Task => "task",
            Owner::Lane => "lane",
            Owner::Label => "label",
            Owner::Module => "module",
        }
    )))
    .bind(id)
    .fetch_optional(&state.pool)
    .await?;
    let ws = ws.ok_or_else(ApiError::not_found)?;
    let me = Member::load(state, session, ws).await?;
    let mut conn = state.pool.acquire().await?;
    let project = project_of(&mut conn, ws, owner, id).await?;
    Ok((me, project))
}

pub async fn edit_owner(state: &AppState, session: Session, owner: Owner, id: Uuid) -> ApiResult<(Member, Uuid)> {
    owner_member(state, session, owner, id).await
}

fn named(value: &str, what: &str, field: &'static str) -> ApiResult<String> {
    required_text(value, what).map_err(|e| ApiError::invalid_field(field, e.message))
}

// --- Lanes ---

#[derive(Deserialize)]
pub struct NewLane {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub name: String,
    pub status: TaskStatus,
}

pub async fn create_lane(
    State(state): State<AppState>,
    session: Session,
    Path(project): Path<Uuid>,
    Json(body): Json<NewLane>,
) -> ApiResult<(StatusCode, Json<LaneRecord>)> {
    let me = member_for_project(&state, session, project).await?;
    let name = named(&body.name, "Lane name", "name")?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    lock_project(&mut tx, project).await?;
    if let Some(id) = body.id
        && let Ok(existing) = repo::lane(&mut tx, id).await
    {
        return if existing.project_id == project {
            Ok((StatusCode::OK, Json(existing)))
        } else {
            Err(ApiError::conflict("id_taken", "That id is already used."))
        };
    }
    let lanes = repo::lanes(&mut tx, &[project]).await?;
    let statuses: Vec<TaskStatus> = lanes.iter().map(|l| l.status).collect();
    let index = new_lane_index(&statuses, body.status)?;
    let position = key_between(
        index.checked_sub(1).map(|i| lanes[i].position.as_str()),
        lanes.get(index).map(|l| l.position.as_str()),
    )?;
    let id = body.id.unwrap_or_else(Uuid::new_v4);
    sqlx::query("INSERT INTO lane (id, project_id, name, status, position) VALUES ($1, $2, $3, $4, $5)")
        .bind(id)
        .bind(project)
        .bind(&name)
        .bind(body.status.as_str())
        .bind(&position)
        .execute(&mut *tx)
        .await?;
    let lane = repo::lane(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::LaneCreated, &lane);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(lane)))
}

#[derive(Deserialize)]
pub struct LanePatch {
    pub name: Option<String>,
    pub status: Option<TaskStatus>,
}

/// Renames a lane, or changes what it means; a status change updates every task in it.
pub async fn update_lane(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<LanePatch>,
) -> ApiResult<Json<LaneRecord>> {
    let (me, project) = owner_member(&state, session, Owner::Lane, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    lock_project(&mut tx, project).await?;
    let lane = repo::lane(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    if let Some(name) = &body.name {
        let name = named(name, "Lane name", "name")?;
        sqlx::query("UPDATE lane SET name = $2 WHERE id = $1").bind(id).bind(name).execute(&mut *tx).await?;
    }
    if let Some(status) = body.status
        && status != lane.status
    {
        check_status_change(lane.status, status)?;
        sqlx::query("UPDATE lane SET status = $2 WHERE id = $1")
            .bind(id)
            .bind(status.as_str())
            .execute(&mut *tx)
            .await?;
        let now = Utc::now();
        let tasks: Vec<(Uuid, Option<chrono::DateTime<Utc>>)> =
            sqlx::query_as("SELECT id, completed_at FROM task WHERE lane_id = $1 ORDER BY position FOR UPDATE")
                .bind(id)
                .fetch_all(&mut *tx)
                .await?;
        for (task, was) in &tasks {
            sqlx::query("UPDATE task SET completed_at = $2, updated_at = now() WHERE id = $1")
                .bind(task)
                .bind(completed_at(lane.status, status, *was, now))
                .execute(&mut *tx)
                .await?;
        }
        let ids: Vec<Uuid> = tasks.iter().map(|t| t.0).collect();
        for task in repo::tasks_by_id(&mut tx, &ids).await? {
            events.push(Scope::Project(project), EventKind::TaskUpdated, &task);
        }
    }
    let lane = repo::lane(&mut tx, id).await?;
    events.prepend({
        let mut first = Events::new(me.ws, Some(me.user_id));
        first.push(Scope::Project(project), EventKind::LaneUpdated, &lane);
        first
    });
    events.commit(tx, &state).await?;
    Ok(Json(lane))
}

/// Moves a board lane. The backlog is not on the board and stays first.
pub async fn move_lane(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(anchors): Json<Anchors>,
) -> ApiResult<Json<LaneRecord>> {
    let (me, project) = owner_member(&state, session, Owner::Lane, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    lock_project(&mut tx, project).await?;
    let lane = repo::lane(&mut tx, id).await?;
    check_movable(lane.status)?;
    let position = position_in(
        &mut tx,
        "SELECT id, position FROM lane WHERE project_id = $1 AND status <> 'backlog' ORDER BY position",
        project,
        Some(id),
        anchors,
        true,
    )
    .await?;
    let backlog: Option<String> =
        sqlx::query_scalar("SELECT position FROM lane WHERE project_id = $1 AND status = 'backlog'")
            .bind(project)
            .fetch_optional(&mut *tx)
            .await?;
    // A board lane placed at the top still comes after the backlog.
    let position = match backlog {
        Some(b) if position <= b => {
            let first: Option<String> = sqlx::query_scalar(
                "SELECT position FROM lane WHERE project_id = $1 AND status <> 'backlog' AND id <> $2 ORDER BY position LIMIT 1",
            )
            .bind(project)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            key_between(Some(&b), first.as_deref())?
        }
        _ => position,
    };
    sqlx::query("UPDATE lane SET position = $2 WHERE id = $1").bind(id).bind(&position).execute(&mut *tx).await?;
    let lane = repo::lane(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::LaneUpdated, &lane);
    events.commit(tx, &state).await?;
    Ok(Json(lane))
}

#[derive(Deserialize)]
pub struct DeleteLane {
    pub move_to: Uuid,
}

/// Deletes a board lane after moving its tasks to the end of `move_to`.
pub async fn delete_lane(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Query(q): Query<DeleteLane>,
) -> ApiResult<StatusCode> {
    let (me, project) = owner_member(&state, session, Owner::Lane, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    lock_project(&mut tx, project).await?;
    let lane = repo::lane(&mut tx, id).await?;
    check_deletable(lane.status)?;
    let target = repo::lane(&mut tx, q.move_to).await.ok().filter(|t| t.project_id == project && t.id != id);
    let target = target
        .ok_or_else(|| ApiError::invalid_field("move_to", "Choose another lane in the same project for its tasks."))?;
    let moving: Vec<(Uuid, Option<chrono::DateTime<Utc>>)> =
        sqlx::query_as("SELECT id, completed_at FROM task WHERE lane_id = $1 ORDER BY position FOR UPDATE")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
    let mut last: Option<String> = sqlx::query_scalar("SELECT max(position) FROM task WHERE lane_id = $1")
        .bind(target.id)
        .fetch_one(&mut *tx)
        .await?;
    let now = Utc::now();
    for (task, was) in &moving {
        let position = key_between(last.as_deref(), None)?;
        sqlx::query("UPDATE task SET lane_id = $2, position = $3, completed_at = $4, updated_at = now() WHERE id = $1")
            .bind(task)
            .bind(target.id)
            .bind(&position)
            .bind(completed_at(lane.status, target.status, *was, now))
            .execute(&mut *tx)
            .await?;
        crate::service::tasks::record(&mut tx, *task, Some(me.user_id), "status", &lane.name, &target.name).await?;
        last = Some(position);
    }
    sqlx::query("DELETE FROM lane WHERE id = $1").bind(id).execute(&mut *tx).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    let ids: Vec<Uuid> = moving.iter().map(|t| t.0).collect();
    for task in repo::tasks_by_id(&mut tx, &ids).await? {
        events.push(Scope::Project(project), EventKind::TaskUpdated, &task);
    }
    events.push(Scope::Project(project), EventKind::LaneDeleted, Deleted { id });
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Labels ---

#[derive(Deserialize)]
pub struct NewLabel {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub name: String,
    #[serde(default)]
    pub color: String,
}

pub async fn create_label(
    State(state): State<AppState>,
    session: Session,
    Path(project): Path<Uuid>,
    Json(body): Json<NewLabel>,
) -> ApiResult<(StatusCode, Json<LabelRecord>)> {
    let me = member_for_project(&state, session, project).await?;
    let name = named(&body.name, "Label name", "name")?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    lock_project(&mut tx, project).await?;
    if let Some(id) = body.id
        && let Ok(existing) = repo::label(&mut tx, id).await
    {
        return if existing.project_id == project {
            Ok((StatusCode::OK, Json(existing)))
        } else {
            Err(ApiError::conflict("id_taken", "That id is already used."))
        };
    }
    let position = position_in(
        &mut tx,
        "SELECT id, position FROM label WHERE project_id = $1 ORDER BY position",
        project,
        None,
        Anchors::default(),
        false,
    )
    .await?;
    let id = body.id.unwrap_or_else(Uuid::new_v4);
    let color = if body.color.trim().is_empty() { "gray" } else { body.color.trim() };
    sqlx::query("INSERT INTO label (id, project_id, name, color, position) VALUES ($1, $2, $3, $4, $5)")
        .bind(id)
        .bind(project)
        .bind(&name)
        .bind(color)
        .bind(&position)
        .execute(&mut *tx)
        .await?;
    let label = repo::label(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::LabelCreated, &label);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(label)))
}

#[derive(Deserialize)]
pub struct LabelPatch {
    pub name: Option<String>,
    pub color: Option<String>,
}

pub async fn update_label(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<LabelPatch>,
) -> ApiResult<Json<LabelRecord>> {
    let (me, project) = owner_member(&state, session, Owner::Label, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    let name = body.name.as_deref().map(|n| named(n, "Label name", "name")).transpose()?;
    sqlx::query("UPDATE label SET name = coalesce($2, name), color = coalesce($3, color) WHERE id = $1")
        .bind(id)
        .bind(name)
        .bind(body.color.map(|c| c.trim().to_string()).filter(|c| !c.is_empty()))
        .execute(&mut *tx)
        .await?;
    let label = repo::label(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::LabelUpdated, &label);
    events.commit(tx, &state).await?;
    Ok(Json(label))
}

pub async fn move_label(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(anchors): Json<Anchors>,
) -> ApiResult<Json<LabelRecord>> {
    let (me, project) = owner_member(&state, session, Owner::Label, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    lock_project(&mut tx, project).await?;
    let position = position_in(
        &mut tx,
        "SELECT id, position FROM label WHERE project_id = $1 ORDER BY position",
        project,
        Some(id),
        anchors,
        true,
    )
    .await?;
    sqlx::query("UPDATE label SET position = $2 WHERE id = $1").bind(id).bind(&position).execute(&mut *tx).await?;
    let label = repo::label(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::LabelUpdated, &label);
    events.commit(tx, &state).await?;
    Ok(Json(label))
}

pub async fn delete_label(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let (me, project) = owner_member(&state, session, Owner::Label, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    sqlx::query("DELETE FROM label WHERE id = $1").bind(id).execute(&mut *tx).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::LabelDeleted, Deleted { id });
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Modules ---

#[derive(Deserialize)]
pub struct NewModule {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub name: String,
    #[serde(default)]
    pub description: String,
}

fn module_search(name: &str, description: &str) -> String {
    fold(&format!("{name}\n{description}"))
}

pub async fn create_module(
    State(state): State<AppState>,
    session: Session,
    Path(project): Path<Uuid>,
    Json(body): Json<NewModule>,
) -> ApiResult<(StatusCode, Json<ModuleRecord>)> {
    let me = member_for_project(&state, session, project).await?;
    let name = named(&body.name, "Module name", "name")?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    lock_project(&mut tx, project).await?;
    if let Some(id) = body.id
        && let Ok(existing) = repo::module(&mut tx, id).await
    {
        return if existing.project_id == project {
            Ok((StatusCode::OK, Json(existing)))
        } else {
            Err(ApiError::conflict("id_taken", "That id is already used."))
        };
    }
    let position = position_in(
        &mut tx,
        "SELECT id, position FROM module WHERE project_id = $1 ORDER BY position",
        project,
        None,
        Anchors::default(),
        false,
    )
    .await?;
    let id = body.id.unwrap_or_else(Uuid::new_v4);
    sqlx::query(
        "INSERT INTO module (id, project_id, name, description, position, search_norm) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(project)
    .bind(&name)
    .bind(&body.description)
    .bind(&position)
    .bind(module_search(&name, &body.description))
    .execute(&mut *tx)
    .await?;
    let module = repo::module(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::ModuleCreated, &module);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(module)))
}

#[derive(Deserialize)]
pub struct ModulePatch {
    pub name: Option<String>,
    pub description: Option<String>,
}

pub async fn update_module(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<ModulePatch>,
) -> ApiResult<Json<ModuleRecord>> {
    let (me, project) = owner_member(&state, session, Owner::Module, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    let current = repo::module(&mut tx, id).await?;
    let name = match &body.name {
        Some(n) => named(n, "Module name", "name")?,
        None => current.name,
    };
    let description = body.description.unwrap_or(current.description);
    sqlx::query("UPDATE module SET name = $2, description = $3, search_norm = $4 WHERE id = $1")
        .bind(id)
        .bind(&name)
        .bind(&description)
        .bind(module_search(&name, &description))
        .execute(&mut *tx)
        .await?;
    let module = repo::module(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::ModuleUpdated, &module);
    events.commit(tx, &state).await?;
    Ok(Json(module))
}

pub async fn move_module(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(anchors): Json<Anchors>,
) -> ApiResult<Json<ModuleRecord>> {
    let (me, project) = owner_member(&state, session, Owner::Module, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    lock_project(&mut tx, project).await?;
    let position = position_in(
        &mut tx,
        "SELECT id, position FROM module WHERE project_id = $1 ORDER BY position",
        project,
        Some(id),
        anchors,
        true,
    )
    .await?;
    sqlx::query("UPDATE module SET position = $2 WHERE id = $1").bind(id).bind(&position).execute(&mut *tx).await?;
    let module = repo::module(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::ModuleUpdated, &module);
    events.commit(tx, &state).await?;
    Ok(Json(module))
}

/// Deletes a module: its tasks stay and lose the module; its pins go.
pub async fn delete_module(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    let (me, project) = owner_member(&state, session, Owner::Module, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    let name: String = sqlx::query_scalar("SELECT name FROM module WHERE id = $1").bind(id).fetch_one(&mut *tx).await?;
    let tasks: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM task WHERE module_id = $1").bind(id).fetch_all(&mut *tx).await?;
    for task in &tasks {
        crate::service::tasks::record(&mut tx, *task, Some(me.user_id), "module", &name, "").await?;
    }
    sqlx::query("DELETE FROM module WHERE id = $1").bind(id).execute(&mut *tx).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::ModuleDeleted, Deleted { id });
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}
