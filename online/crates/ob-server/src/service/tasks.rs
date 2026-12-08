//! Work items, their history, and pins.
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use ob_shared::access::Level;
use ob_shared::fold::fold;
use ob_shared::model::{PinKind, Priority, TaskKind, TaskStatus};
use ob_shared::records::{Deleted, PinRecord, TaskRecord};
use ob_shared::rules::history::{LatestChange, Record, folds, record_text};
use ob_shared::rules::keys::parse_ref;
use ob_shared::rules::status::completed_at;
use ob_shared::rules::text::{required_text, validate_date};
use ob_shared::wire::EventKind;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::access::{Owner, project_level, require};
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};
use crate::repo;
use crate::service::common::{Anchors, nullable, position_in};
use crate::service::projects::member_for_project;
use crate::service::structure::edit_owner;
use crate::state::AppState;

const LANE_TASKS: &str = "SELECT id, position FROM task WHERE lane_id = $1 ORDER BY position";

pub fn task_search_text(title: &str, notes: &str) -> String {
    fold(&format!("{title}\n{notes}"))
}

/// Appends a history entry.
pub async fn record(
    conn: &mut PgConnection,
    task: Uuid,
    actor: Option<Uuid>,
    field: &str,
    old: &str,
    new: &str,
) -> ApiResult<()> {
    sqlx::query("INSERT INTO task_change (task_id, actor_id, field, old_value, new_value) VALUES ($1, $2, $3, $4, $5)")
        .bind(task)
        .bind(actor)
        .bind(field)
        .bind(old)
        .bind(new)
        .execute(conn)
        .await?;
    Ok(())
}

/// A title or notes change folds into the same person's entry from under a minute ago.
async fn record_folding(
    conn: &mut PgConnection,
    task: Uuid,
    actor: Option<Uuid>,
    field: &str,
    old: &str,
    new: &str,
) -> ApiResult<()> {
    debug_assert!(folds(field));
    type ChangeRow = (i64, Option<Uuid>, String, DateTime<Utc>, String);
    let latest: Option<ChangeRow> = sqlx::query_as(
        "SELECT id, actor_id, field, at, old_value FROM task_change WHERE task_id = $1 ORDER BY id DESC LIMIT 1",
    )
    .bind(task)
    .fetch_optional(&mut *conn)
    .await?;
    let last = latest.as_ref().map(|(_, actor, field, at, old)| LatestChange {
        actor: *actor,
        field,
        at: *at,
        old_value: old,
    });
    match record_text(last.as_ref(), actor, field, new, Utc::now()) {
        Record::Append => record(conn, task, actor, field, old, new).await,
        Record::Extend => {
            sqlx::query("UPDATE task_change SET new_value = $2, at = now() WHERE id = $1")
                .bind(latest.expect("extend has a latest").0)
                .bind(new)
                .execute(conn)
                .await?;
            Ok(())
        }
        Record::Remove => {
            sqlx::query("DELETE FROM task_change WHERE id = $1")
                .bind(latest.expect("remove has a latest").0)
                .execute(conn)
                .await?;
            Ok(())
        }
    }
}

async fn lane_in_project(
    conn: &mut PgConnection,
    lane: Uuid,
    project: Uuid,
) -> ApiResult<ob_shared::records::LaneRecord> {
    let lane =
        repo::lane(conn, lane).await.map_err(|_| ApiError::invalid_field("lane_id", "That lane doesn't exist."))?;
    if lane.project_id != project {
        return Err(ApiError::invalid_field("lane_id", "A task can only move to a lane in its own project."));
    }
    Ok(lane)
}

fn parse_due(value: Option<&str>) -> ApiResult<Option<NaiveDate>> {
    match value.map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(v) => {
            validate_date(v).map_err(|e| ApiError::invalid_field("due_date", e.message))?;
            Ok(NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
        }
    }
}

async fn check_module(conn: &mut PgConnection, module: Option<Uuid>, project: Uuid) -> ApiResult<Option<String>> {
    let Some(module) = module else { return Ok(None) };
    let row: Option<(Uuid, String)> =
        sqlx::query_as("SELECT project_id, name FROM module WHERE id = $1").bind(module).fetch_optional(conn).await?;
    match row {
        Some((p, name)) if p == project => Ok(Some(name)),
        _ => Err(ApiError::invalid_field("module_id", "A task can only join a module of its own project.")),
    }
}

/// Label names in label order; refuses labels of another project.
async fn check_labels(conn: &mut PgConnection, labels: &[Uuid], project: Uuid) -> ApiResult<Vec<String>> {
    let rows: Vec<(Uuid, Uuid, String)> =
        sqlx::query_as("SELECT id, project_id, name FROM label WHERE id = ANY($1) ORDER BY position")
            .bind(labels)
            .fetch_all(conn)
            .await?;
    let unique: std::collections::HashSet<Uuid> = labels.iter().copied().collect();
    if rows.len() != unique.len() || rows.iter().any(|(_, p, _)| *p != project) {
        return Err(ApiError::invalid_field("label_ids", "A task can only have labels of its own project."));
    }
    Ok(rows.into_iter().map(|(_, _, name)| name).collect())
}

/// The assignee must be an active person who can edit the project.
async fn check_assignee(
    conn: &mut PgConnection,
    ws: Uuid,
    user: Option<Uuid>,
    project: Uuid,
) -> ApiResult<Option<String>> {
    let Some(user) = user else { return Ok(None) };
    if project_level(conn, ws, user, project).await? < Level::Edit {
        return Err(ApiError::invalid_field("assignee_id", "Only people who can edit this project can be assigned."));
    }
    let name: String = sqlx::query_scalar("SELECT name FROM app_user WHERE id = $1").bind(user).fetch_one(conn).await?;
    Ok(Some(name))
}

async fn set_labels(conn: &mut PgConnection, task: Uuid, project: Uuid, labels: &[Uuid]) -> ApiResult<()> {
    sqlx::query("DELETE FROM task_label WHERE task_id = $1").bind(task).execute(&mut *conn).await?;
    sqlx::query("INSERT INTO task_label (project_id, task_id, label_id) SELECT $1, $2, unnest($3::uuid[]) ON CONFLICT DO NOTHING")
        .bind(project)
        .bind(task)
        .bind(labels)
        .execute(conn)
        .await?;
    Ok(())
}

async fn label_names(conn: &mut PgConnection, task: Uuid) -> ApiResult<String> {
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT l.name FROM task_label tl JOIN label l ON l.id = tl.label_id WHERE tl.task_id = $1 ORDER BY l.position",
    )
    .bind(task)
    .fetch_all(conn)
    .await?;
    Ok(names.join(", "))
}

async fn name_of(conn: &mut PgConnection, table: &str, id: Option<Uuid>) -> ApiResult<String> {
    let Some(id) = id else { return Ok(String::new()) };
    let sql = format!("SELECT name FROM {table} WHERE id = $1");
    let name: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).bind(id).fetch_optional(conn).await?;
    Ok(name.unwrap_or_default())
}

// --- Create ---

#[derive(Deserialize)]
pub struct NewTask {
    /// Made by the client, so a retry returns the same task.
    #[serde(default)]
    pub id: Option<Uuid>,
    /// Missing puts it in the first To Do lane, else the backlog.
    #[serde(default)]
    pub lane_id: Option<Uuid>,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub kind: TaskKind,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub module_id: Option<Uuid>,
    #[serde(default)]
    pub label_ids: Vec<Uuid>,
    #[serde(default)]
    pub assignee_id: Option<Uuid>,
    /// New tasks go on top of their lane unless this is false.
    #[serde(default = "yes")]
    pub on_top: bool,
}

fn yes() -> bool {
    true
}

pub async fn create(
    State(state): State<AppState>,
    session: Session,
    Path(project): Path<Uuid>,
    Json(body): Json<NewTask>,
) -> ApiResult<(StatusCode, Json<TaskRecord>)> {
    let me = member_for_project(&state, session, project).await?;
    let title = required_text(&body.title, "Task title").map_err(|e| ApiError::invalid_field("title", e.message))?;
    let due = parse_due(body.due_date.as_deref())?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    if let Some(id) = body.id {
        let existing: Option<(Uuid, Option<Uuid>)> =
            sqlx::query_as("SELECT project_id, created_by FROM task WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        match existing {
            Some((p, by)) if p == project && by == Some(me.user_id) => {
                return Ok((StatusCode::OK, Json(repo::task(&mut tx, id).await?)));
            }
            Some(_) => return Err(ApiError::conflict("id_taken", "That id is already used.")),
            None => {}
        }
    }
    // Lock order: project (numbers), then the lane (positions).
    let number: i64 =
        sqlx::query_scalar("UPDATE project SET next_number = next_number + 1 WHERE id = $1 RETURNING next_number - 1")
            .bind(project)
            .fetch_one(&mut *tx)
            .await?;
    let lane = match body.lane_id {
        Some(lane) => lane_in_project(&mut tx, lane, project).await?,
        None => {
            let lanes = repo::lanes(&mut tx, &[project]).await?;
            let pick = lanes.iter().find(|l| l.status == TaskStatus::Todo).or_else(|| lanes.first());
            pick.cloned().ok_or_else(|| ApiError::invalid("This project has no lanes."))?
        }
    };
    sqlx::query("SELECT 1 FROM lane WHERE id = $1 FOR UPDATE").bind(lane.id).execute(&mut *tx).await?;
    check_module(&mut tx, body.module_id, project).await?;
    check_labels(&mut tx, &body.label_ids, project).await?;
    check_assignee(&mut tx, me.ws, body.assignee_id, project).await?;
    let position = position_in(&mut tx, LANE_TASKS, lane.id, None, Anchors::default(), body.on_top).await?;
    let id = body.id.unwrap_or_else(Uuid::new_v4);
    let now = Utc::now();
    sqlx::query(
        "INSERT INTO task (id, project_id, lane_id, number, title, notes, kind, priority, due_date, position, module_id,
                           assignee_id, created_by, completed_at, search_norm)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
    )
    .bind(id)
    .bind(project)
    .bind(lane.id)
    .bind(number)
    .bind(&title)
    .bind(&body.notes)
    .bind(body.kind.as_str())
    .bind(body.priority.as_str())
    .bind(due)
    .bind(&position)
    .bind(body.module_id)
    .bind(body.assignee_id)
    .bind(me.user_id)
    .bind(completed_at(TaskStatus::Todo, lane.status, None, now))
    .bind(task_search_text(&title, &body.notes))
    .execute(&mut *tx)
    .await?;
    set_labels(&mut tx, id, project, &body.label_ids).await?;
    record(&mut tx, id, Some(me.user_id), "created", "", &lane.name).await?;
    let task = repo::task(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::TaskCreated, &task);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(task)))
}

// --- Read ---

pub async fn get(State(state): State<AppState>, session: Session, Path(id): Path<Uuid>) -> ApiResult<Json<TaskRecord>> {
    let (me, project) = edit_owner(&state, session, Owner::Task, id).await?;
    let mut conn = state.pool.acquire().await?;
    require(&mut conn, &me, project, Level::View).await?;
    Ok(Json(repo::task(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    pub archived: bool,
}

/// A project's tasks in board order (lane, then position); archived ones instead when asked.
pub async fn list(
    State(state): State<AppState>,
    session: Session,
    Path(project): Path<Uuid>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Vec<TaskRecord>>> {
    let me = member_for_project(&state, session, project).await?;
    let mut conn = state.pool.acquire().await?;
    require(&mut conn, &me, project, Level::View).await?;
    let lanes = repo::lanes(&mut conn, &[project]).await?;
    let mut tasks = repo::tasks_in_projects(&mut conn, &[project]).await?;
    tasks.retain(|t| t.archived_at.is_some() == q.archived);
    let lane_order = |lane: Uuid| lanes.iter().position(|l| l.id == lane).unwrap_or(usize::MAX);
    tasks.sort_by(|a, b| lane_order(a.lane_id).cmp(&lane_order(b.lane_id)).then(a.position.cmp(&b.position)));
    Ok(Json(tasks))
}

pub async fn by_ref(
    State(state): State<AppState>,
    session: Session,
    Path((ws, reference)): Path<(Uuid, String)>,
) -> ApiResult<Json<TaskRecord>> {
    let me = Member::load(&state, session, ws).await?;
    let (key, number) = parse_ref(&reference).ok_or_else(ApiError::not_found)?;
    let mut conn = state.pool.acquire().await?;
    let row: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT t.id, t.project_id FROM task t JOIN project p ON p.id = t.project_id
         WHERE p.workspace_id = $1 AND p.key = $2 AND t.number = $3",
    )
    .bind(ws)
    .bind(key)
    .bind(number)
    .fetch_optional(&mut *conn)
    .await?;
    let (id, project) = row.ok_or_else(ApiError::not_found)?;
    require(&mut conn, &me, project, Level::View).await?;
    Ok(Json(repo::task(&mut conn, id).await?))
}

/// One entry of a task's history: what changed, from what to what, by whom and when.
#[derive(Serialize, sqlx::FromRow)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export, rename = "TaskChange"))]
pub struct Change {
    pub at: DateTime<Utc>,
    pub actor_id: Option<Uuid>,
    pub field: String,
    pub old_value: String,
    pub new_value: String,
}

/// Newest first.
pub async fn history(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<Change>>> {
    let (me, project) = edit_owner(&state, session, Owner::Task, id).await?;
    let mut conn = state.pool.acquire().await?;
    require(&mut conn, &me, project, Level::View).await?;
    Ok(Json(
        sqlx::query_as(
            "SELECT at, actor_id, field, old_value, new_value FROM task_change WHERE task_id = $1 ORDER BY id DESC",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await?,
    ))
}

// --- Update ---

#[derive(Deserialize, Default)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub notes: Option<String>,
    /// Required with `notes`: the version the edit started from.
    pub notes_version: Option<i64>,
    pub kind: Option<TaskKind>,
    pub priority: Option<Priority>,
    #[serde(default, deserialize_with = "nullable")]
    pub due_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    pub module_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "nullable")]
    pub assignee_id: Option<Option<Uuid>>,
    pub label_ids: Option<Vec<Uuid>>,
}

/// Saves edits. Lane and status change only by moving.
pub async fn update(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<TaskPatch>,
) -> ApiResult<Json<TaskRecord>> {
    let (me, project) = edit_owner(&state, session, Owner::Task, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    sqlx::query("SELECT 1 FROM task WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *tx).await?;
    let old = repo::task(&mut tx, id).await?;
    let actor = Some(me.user_id);
    let mut changed = false;

    if let Some(title) = &body.title {
        let title = required_text(title, "Task title").map_err(|e| ApiError::invalid_field("title", e.message))?;
        if title != old.title {
            sqlx::query("UPDATE task SET title = $2 WHERE id = $1").bind(id).bind(&title).execute(&mut *tx).await?;
            record_folding(&mut tx, id, actor, "title", &old.title, &title).await?;
            changed = true;
        }
    }
    if let Some(notes) = &body.notes {
        if body.notes_version != Some(old.notes_version) {
            return Err(ApiError::conflict(
                "notes_conflict",
                "Someone else changed the notes. Your text is kept; compare and save again.",
            )
            .with_details(json!({ "notes": old.notes, "notes_version": old.notes_version })));
        }
        if *notes != old.notes {
            sqlx::query("UPDATE task SET notes = $2, notes_version = notes_version + 1 WHERE id = $1")
                .bind(id)
                .bind(notes)
                .execute(&mut *tx)
                .await?;
            record_folding(&mut tx, id, actor, "notes", &old.notes, notes).await?;
            changed = true;
        }
    }
    if let Some(kind) = body.kind
        && kind != old.kind
    {
        sqlx::query("UPDATE task SET kind = $2 WHERE id = $1").bind(id).bind(kind.as_str()).execute(&mut *tx).await?;
        record(&mut tx, id, actor, "type", old.kind.display(), kind.display()).await?;
        changed = true;
    }
    if let Some(priority) = body.priority
        && priority != old.priority
    {
        sqlx::query("UPDATE task SET priority = $2 WHERE id = $1")
            .bind(id)
            .bind(priority.as_str())
            .execute(&mut *tx)
            .await?;
        record(&mut tx, id, actor, "priority", old.priority.display(), priority.display()).await?;
        changed = true;
    }
    if let Some(due) = &body.due_date {
        let due = parse_due(due.as_deref())?;
        if due != old.due_date {
            sqlx::query("UPDATE task SET due_date = $2 WHERE id = $1").bind(id).bind(due).execute(&mut *tx).await?;
            let show = |d: Option<NaiveDate>| d.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
            record(&mut tx, id, actor, "due date", &show(old.due_date), &show(due)).await?;
            changed = true;
        }
    }
    if let Some(module) = body.module_id
        && module != old.module_id
    {
        let new_name = check_module(&mut tx, module, project).await?.unwrap_or_default();
        let old_name = name_of(&mut tx, "module", old.module_id).await?;
        sqlx::query("UPDATE task SET module_id = $2 WHERE id = $1").bind(id).bind(module).execute(&mut *tx).await?;
        record(&mut tx, id, actor, "module", &old_name, &new_name).await?;
        changed = true;
    }
    if let Some(assignee) = body.assignee_id
        && assignee != old.assignee_id
    {
        let new_name = check_assignee(&mut tx, me.ws, assignee, project).await?.unwrap_or_default();
        let old_name = name_of(&mut tx, "app_user", old.assignee_id).await?;
        sqlx::query("UPDATE task SET assignee_id = $2 WHERE id = $1").bind(id).bind(assignee).execute(&mut *tx).await?;
        record(&mut tx, id, actor, "assignee", &old_name, &new_name).await?;
        changed = true;
    }
    if let Some(labels) = &body.label_ids {
        let mut wanted = labels.clone();
        wanted.sort();
        wanted.dedup();
        let mut had = old.label_ids.clone();
        had.sort();
        if wanted != had {
            check_labels(&mut tx, &wanted, project).await?;
            let before = label_names(&mut tx, id).await?;
            set_labels(&mut tx, id, project, &wanted).await?;
            let after = label_names(&mut tx, id).await?;
            record(&mut tx, id, actor, "labels", &before, &after).await?;
            changed = true;
        }
    }
    let mut events = Events::new(me.ws, actor);
    if changed {
        sqlx::query("UPDATE task SET updated_at = now(), search_norm = $2 WHERE id = $1")
            .bind(id)
            .bind({
                let t = repo::task(&mut tx, id).await?;
                task_search_text(&t.title, &t.notes)
            })
            .execute(&mut *tx)
            .await?;
        events.push(Scope::Project(project), EventKind::TaskUpdated, repo::task(&mut tx, id).await?);
    }
    let task = repo::task(&mut tx, id).await?;
    events.commit(tx, &state).await?;
    Ok(Json(task))
}

// --- Move ---

#[derive(Deserialize)]
pub struct MoveBody {
    pub lane_id: Uuid,
    #[serde(flatten)]
    pub anchors: Anchors,
}

async fn move_into(
    state: &AppState,
    me: &Member,
    project: Uuid,
    id: Uuid,
    lane: Uuid,
    anchors: Anchors,
) -> ApiResult<TaskRecord> {
    let mut tx = state.pool.begin().await?;
    require(&mut tx, me, project, Level::Edit).await?;
    let target = lane_in_project(&mut tx, lane, project).await?;
    // Lock order: the lane (positions in it), then the task.
    sqlx::query("SELECT 1 FROM lane WHERE id = $1 FOR UPDATE").bind(target.id).execute(&mut *tx).await?;
    sqlx::query("SELECT 1 FROM task WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *tx).await?;
    let old = repo::task(&mut tx, id).await?;
    let from = repo::lane(&mut tx, old.lane_id).await?;
    let position = position_in(&mut tx, LANE_TASKS, target.id, Some(id), anchors, true).await?;
    sqlx::query("UPDATE task SET lane_id = $2, position = $3, completed_at = $4, updated_at = now() WHERE id = $1")
        .bind(id)
        .bind(target.id)
        .bind(&position)
        .bind(completed_at(from.status, target.status, old.completed_at, Utc::now()))
        .execute(&mut *tx)
        .await?;
    if from.id != target.id {
        record(&mut tx, id, Some(me.user_id), "status", &from.name, &target.name).await?;
    }
    let task = repo::task(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::TaskUpdated, &task);
    events.commit(tx, state).await?;
    Ok(task)
}

/// Moves a task to a lane of its project, after or before a neighbour. Moves touch one row.
pub async fn move_task(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<MoveBody>,
) -> ApiResult<Json<TaskRecord>> {
    let (me, project) = edit_owner(&state, session, Owner::Task, id).await?;
    Ok(Json(move_into(&state, &me, project, id, body.lane_id, body.anchors).await?))
}

#[derive(Deserialize)]
pub struct StatusBody {
    pub status: TaskStatus,
}

/// Moves a task to the top of the first lane with that status.
pub async fn set_status(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<StatusBody>,
) -> ApiResult<Json<TaskRecord>> {
    let (me, project) = edit_owner(&state, session, Owner::Task, id).await?;
    let lane: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM lane WHERE project_id = $1 AND status = $2 ORDER BY position LIMIT 1")
            .bind(project)
            .bind(body.status.as_str())
            .fetch_optional(&state.pool)
            .await?;
    let lane = lane.ok_or_else(|| {
        ApiError::invalid_field("status", format!("This project has no {} lane.", body.status.display()))
    })?;
    Ok(Json(move_into(&state, &me, project, id, lane, Anchors::default()).await?))
}

// --- Archive, restore, delete ---

/// Hides a task from the board, lists and search, and removes its pins. Kept until restored.
pub async fn archive(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<TaskRecord>> {
    let (me, project) = edit_owner(&state, session, Owner::Task, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    let done: Option<Uuid> = sqlx::query_scalar(
        "UPDATE task SET archived_at = now(), updated_at = now() WHERE id = $1 AND archived_at IS NULL RETURNING id",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    if done.is_some() {
        record(&mut tx, id, Some(me.user_id), "archived", "", "").await?;
        let pins: Vec<(Uuid, Uuid)> = sqlx::query_as("DELETE FROM pin WHERE task_id = $1 RETURNING id, user_id")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
        events.push(Scope::Project(project), EventKind::TaskUpdated, repo::task(&mut tx, id).await?);
        for (pin, user) in pins {
            events.push(Scope::User(user), EventKind::PinDeleted, Deleted { id: pin });
        }
    }
    let task = repo::task(&mut tx, id).await?;
    events.commit(tx, &state).await?;
    Ok(Json(task))
}

pub async fn restore(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<TaskRecord>> {
    let (me, project) = edit_owner(&state, session, Owner::Task, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    let done: Option<Uuid> = sqlx::query_scalar(
        "UPDATE task SET archived_at = NULL, updated_at = now() WHERE id = $1 AND archived_at IS NOT NULL RETURNING id",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    if done.is_some() {
        record(&mut tx, id, Some(me.user_id), "restored", "", "").await?;
        events.push(Scope::Project(project), EventKind::TaskUpdated, repo::task(&mut tx, id).await?);
    }
    let task = repo::task(&mut tx, id).await?;
    events.commit(tx, &state).await?;
    Ok(Json(task))
}

/// Deletes for good. Its number is never reused.
pub async fn delete(State(state): State<AppState>, session: Session, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let (me, project) = edit_owner(&state, session, Owner::Task, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::Edit).await?;
    sqlx::query("DELETE FROM task WHERE id = $1").bind(id).execute(&mut *tx).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::TaskDeleted, Deleted { id });
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Pins ---

#[derive(Deserialize)]
pub struct PinBody {
    pub kind: PinKind,
    pub item_id: Uuid,
}

const PIN_ROW: &str = "SELECT id, project_id, kind, task_id, module_id, position FROM pin";

/// Pins a task or module for yourself, at the end of that project's pins. Pinning twice returns the
/// same pin.
pub async fn pin(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Json(body): Json<PinBody>,
) -> ApiResult<(StatusCode, Json<PinRecord>)> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?;
    let mut tx = state.pool.begin().await?;
    let owner = match body.kind {
        PinKind::Task => Owner::Task,
        PinKind::Module => Owner::Module,
    };
    let project = crate::access::project_of(&mut tx, ws, owner, body.item_id).await?;
    require(&mut tx, &me, project, Level::View).await?;
    if body.kind == PinKind::Task {
        let archived: bool = sqlx::query_scalar("SELECT archived_at IS NOT NULL FROM task WHERE id = $1")
            .bind(body.item_id)
            .fetch_one(&mut *tx)
            .await?;
        if archived {
            return Err(ApiError::invalid("Archived tasks can't be pinned."));
        }
    }
    let column = if body.kind == PinKind::Task { "task_id" } else { "module_id" };
    let existing: Option<repo::PinRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{PIN_ROW} WHERE user_id = $1 AND {column} = $2")))
            .bind(me.user_id)
            .bind(body.item_id)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(row) = existing {
        return Ok((StatusCode::OK, Json(repo::pin_of(row))));
    }
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 12))")
        .bind(me.user_id)
        .execute(&mut *tx)
        .await?;
    let last: Option<String> =
        sqlx::query_scalar("SELECT max(position) FROM pin WHERE user_id = $1 AND project_id = $2")
            .bind(me.user_id)
            .bind(project)
            .fetch_one(&mut *tx)
            .await?;
    let position = ob_shared::position::key_between(last.as_deref(), None)?;
    let id = Uuid::new_v4();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO pin (id, workspace_id, user_id, project_id, kind, {column}, position) VALUES ($1, $2, $3, $4, $5, $6, $7)"
    )))
    .bind(id)
    .bind(ws)
    .bind(me.user_id)
    .bind(project)
    .bind(body.kind.as_str())
    .bind(body.item_id)
    .bind(&position)
    .execute(&mut *tx)
    .await?;
    let pin = PinRecord { id, project_id: project, kind: body.kind, item_id: body.item_id, position };
    let mut events = Events::new(ws, Some(me.user_id));
    events.push(Scope::User(me.user_id), EventKind::PinCreated, &pin);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(pin)))
}

async fn own_pin(state: &AppState, session: Session, id: Uuid) -> ApiResult<(Member, PinRecord)> {
    let row: Option<Uuid> = sqlx::query_scalar("SELECT workspace_id FROM pin WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(session.user_id)
        .fetch_optional(&state.pool)
        .await?;
    let me = Member::load(state, session, row.ok_or_else(ApiError::not_found)?).await?;
    me.write()?;
    let mut conn = state.pool.acquire().await?;
    let row: (Uuid, Uuid, String, Option<Uuid>, Option<Uuid>, String) =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{PIN_ROW} WHERE id = $1"))).bind(id).fetch_one(&mut *conn).await?;
    Ok((me, repo::pin_of(row)))
}

pub async fn unpin(State(state): State<AppState>, session: Session, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let (me, _) = own_pin(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("DELETE FROM pin WHERE id = $1").bind(id).execute(&mut *tx).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::User(me.user_id), EventKind::PinDeleted, Deleted { id });
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn move_pin(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(anchors): Json<Anchors>,
) -> ApiResult<Json<PinRecord>> {
    let (me, pin) = own_pin(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 12))")
        .bind(me.user_id)
        .execute(&mut *tx)
        .await?;
    let rows: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, position FROM pin WHERE user_id = $1 AND project_id = $2 ORDER BY position")
            .bind(me.user_id)
            .bind(pin.project_id)
            .fetch_all(&mut *tx)
            .await?;
    let list: Vec<(Uuid, &str)> = rows.iter().filter(|(x, _)| *x != id).map(|(x, p)| (*x, p.as_str())).collect();
    let position = ob_shared::position::place(&list, anchors.after, anchors.before, true)?;
    sqlx::query("UPDATE pin SET position = $2 WHERE id = $1").bind(id).bind(&position).execute(&mut *tx).await?;
    let pin = PinRecord { position, ..pin };
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::User(me.user_id), EventKind::PinCreated, &pin);
    events.commit(tx, &state).await?;
    Ok(Json(pin))
}

/// Your pins in a project, in order.
pub async fn pins(
    State(state): State<AppState>,
    session: Session,
    Path(project): Path<Uuid>,
) -> ApiResult<Json<Vec<PinRecord>>> {
    let me = member_for_project(&state, session, project).await?;
    let mut conn = state.pool.acquire().await?;
    require(&mut conn, &me, project, Level::View).await?;
    Ok(Json(repo::pins(&mut conn, me.ws, me.user_id, &[project]).await?))
}
