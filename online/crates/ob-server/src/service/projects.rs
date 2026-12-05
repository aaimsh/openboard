//! Projects and their members.
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use ob_shared::access::{Level, check_project_role};
use ob_shared::fold::fold;
use ob_shared::model::{DEFAULT_LANES, DEFAULT_PROJECT_ICON, PROJECT_COLORS, ProjectRole, ThemeMode, Visibility};
use ob_shared::position::spread;
use ob_shared::records::{AccessChange, Deleted, ProjectBundle, ProjectMemberRecord, ProjectRecord, Theme};
use ob_shared::rules::icon::normalized_icon;
use ob_shared::rules::keys::{normalized_key, suggested_key, unique_key};
use ob_shared::rules::text::{normalized_theme_colors, required_text};
use ob_shared::wire::EventKind;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::access::{PeopleViews, people_changed, people_views, project_level, require, visible_projects};
use crate::audit;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};
use crate::repo;
use crate::service::chat;
use crate::service::common::{Anchors, position_in};
use crate::service::members::{reconcile_access, role_of};
use crate::state::AppState;

pub fn project_search_text(name: &str, key: &str, notes: &str) -> String {
    fold(&format!("{name}\n{key}\n{notes}"))
}

pub(crate) async fn key_taken(conn: &mut PgConnection, ws: Uuid, except: Option<Uuid>) -> ApiResult<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT key FROM project WHERE workspace_id = $1 AND id IS DISTINCT FROM $2")
        .bind(ws)
        .bind(except)
        .fetch_all(conn)
        .await?)
}

/// Serialises project creation, key choice and project moves in a workspace.
pub(crate) async fn lock_workspace_projects(conn: &mut PgConnection, ws: Uuid) -> ApiResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 11))").bind(ws).execute(conn).await?;
    Ok(())
}

fn theme_of(colors: &[String], mode: ThemeMode, intensity: i64, grain: i64) -> ApiResult<Theme> {
    let colors = normalized_theme_colors(colors).map_err(|e| ApiError::invalid_field("theme", e.message))?;
    Ok(Theme { colors, mode, intensity: intensity.clamp(0, 100), grain: grain.clamp(0, 100) })
}

#[derive(Deserialize)]
pub struct NewProject {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub name: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub notes: String,
    /// Missing uses the default icon; empty means no icon.
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub theme: Option<Theme>,
    #[serde(default)]
    pub visibility: Option<Visibility>,
}

pub async fn create(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Json(body): Json<NewProject>,
) -> ApiResult<(StatusCode, Json<ProjectRecord>)> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?.not_guest()?;
    let name = required_text(&body.name, "Project name").map_err(|e| ApiError::invalid_field("name", e.message))?;
    let theme = match &body.theme {
        Some(t) => theme_of(&t.colors, t.mode, t.intensity, t.grain)?,
        None => Theme { intensity: ob_shared::model::DEFAULT_THEME_INTENSITY, ..Default::default() },
    };
    let mut tx = state.pool.begin().await?;
    if let Some(id) = body.id
        && let Some(existing) = existing_created_by(&mut tx, ws, id, me.user_id).await?
    {
        return Ok((StatusCode::OK, Json(existing)));
    }
    lock_workspace_projects(&mut tx, ws).await?;
    let taken = key_taken(&mut tx, ws, None).await?;
    let key = if body.key.trim().is_empty() {
        unique_key(&suggested_key(&name), &|k| taken.iter().any(|t| t == k))
    } else {
        let key = normalized_key(&body.key)?;
        if taken.contains(&key) {
            return Err(ApiError::invalid_field("key", format!("Another project already uses the key {key}.")));
        }
        key
    };
    let count = taken.len();
    let color = if body.color.trim().is_empty() {
        PROJECT_COLORS[count % PROJECT_COLORS.len()].to_string()
    } else {
        body.color.trim().to_string()
    };
    let icon = match &body.icon {
        Some(icon) => normalized_icon(icon)?,
        None => DEFAULT_PROJECT_ICON.to_string(),
    };
    let position = position_in(
        &mut tx,
        "SELECT id, position FROM project WHERE workspace_id = $1 ORDER BY position",
        ws,
        None,
        Anchors::default(),
        false,
    )
    .await?;
    let id = body.id.unwrap_or_else(Uuid::new_v4);
    sqlx::query(
        "INSERT INTO project (id, workspace_id, key, name, notes, icon, color, theme, visibility, position, created_by, search_norm)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(ws)
    .bind(&key)
    .bind(&name)
    .bind(&body.notes)
    .bind(&icon)
    .bind(&color)
    .bind(sqlx::types::Json(&theme))
    .bind(body.visibility.unwrap_or(Visibility::Open).as_str())
    .bind(&position)
    .bind(me.user_id)
    .bind(project_search_text(&name, &key, &body.notes))
    .execute(&mut *tx)
    .await?;
    let keys = spread(DEFAULT_LANES.len());
    let mut events = Events::new(ws, Some(me.user_id));
    let project = repo::project(&mut tx, id).await?;
    events.push(Scope::Project(id), EventKind::ProjectCreated, &project);
    for ((name, status), position) in DEFAULT_LANES.iter().zip(keys) {
        let lane = Uuid::new_v4();
        sqlx::query("INSERT INTO lane (id, project_id, name, status, position) VALUES ($1, $2, $3, $4, $5)")
            .bind(lane)
            .bind(id)
            .bind(name)
            .bind(status.as_str())
            .bind(position)
            .execute(&mut *tx)
            .await?;
        events.push(Scope::Project(id), EventKind::LaneCreated, repo::lane(&mut tx, lane).await?);
    }
    // The database made the project's channel with it.
    chat::project_channel_created(&mut tx, &mut events, id).await?;
    // A member who makes a private project manages it.
    if body.visibility == Some(Visibility::Private) && !me.role.is_staff() {
        sqlx::query(
            "INSERT INTO project_member (workspace_id, project_id, user_id, role) VALUES ($1, $2, $3, 'manager')",
        )
        .bind(ws)
        .bind(id)
        .bind(me.user_id)
        .execute(&mut *tx)
        .await?;
        events.push(
            Scope::Project(id),
            EventKind::ProjectMemberSet,
            ProjectMemberRecord { project_id: id, user_id: me.user_id, role: ProjectRole::Manager },
        );
    }
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(project)))
}

async fn existing_created_by(
    conn: &mut PgConnection,
    ws: Uuid,
    id: Uuid,
    user: Uuid,
) -> ApiResult<Option<ProjectRecord>> {
    let row: Option<(Uuid, Option<Uuid>)> =
        sqlx::query_as("SELECT workspace_id, created_by FROM project WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    match row {
        None => Ok(None),
        Some((w, by)) if w == ws && by == Some(user) => Ok(Some(repo::project(conn, id).await?)),
        Some(_) => Err(ApiError::conflict("id_taken", "That id is already used.")),
    }
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    pub archived: bool,
}

/// The projects this person can see, in order. Archived ones only when asked.
pub async fn list(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Vec<ProjectRecord>>> {
    let me = Member::load(&state, session, ws).await?;
    let mut conn = state.pool.acquire().await?;
    let ids: Vec<Uuid> = visible_projects(&mut conn, ws, me.user_id).await?.into_iter().map(|(id, _)| id).collect();
    let projects = repo::projects(&mut conn, &ids).await?;
    Ok(Json(projects.into_iter().filter(|p| q.archived || p.archived_at.is_none()).collect()))
}

#[derive(Deserialize)]
pub struct SuggestQuery {
    pub name: String,
}

pub async fn suggest_key(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Query(q): Query<SuggestQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    Member::load(&state, session, ws).await?;
    let mut conn = state.pool.acquire().await?;
    let taken = key_taken(&mut conn, ws, None).await?;
    Ok(Json(json!({ "key": unique_key(&suggested_key(&q.name), &|k| taken.iter().any(|t| t == k)) })))
}

/// The workspace a project is in, for routes that only name the project.
pub async fn workspace_of(state: &AppState, project: Uuid) -> ApiResult<Uuid> {
    let ws: Option<Uuid> = sqlx::query_scalar("SELECT workspace_id FROM project WHERE id = $1")
        .bind(project)
        .fetch_optional(&state.pool)
        .await?;
    ws.ok_or_else(ApiError::not_found)
}

pub async fn member_for_project(state: &AppState, session: Session, project: Uuid) -> ApiResult<Member> {
    let ws = workspace_of(state, project).await?;
    Member::load(state, session, ws).await
}

pub async fn get(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProjectRecord>> {
    let me = member_for_project(&state, session, id).await?;
    let mut conn = state.pool.acquire().await?;
    require(&mut conn, &me, id, Level::View).await?;
    Ok(Json(repo::project(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct ProjectPatch {
    pub name: Option<String>,
    pub key: Option<String>,
    pub notes: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub theme: Option<Theme>,
    pub visibility: Option<Visibility>,
}

pub async fn update(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<ProjectPatch>,
) -> ApiResult<Json<ProjectRecord>> {
    let me = member_for_project(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, id, Level::Manage).await?;
    let current = repo::project(&mut tx, id).await?;
    let name = match &body.name {
        Some(n) => required_text(n, "Project name").map_err(|e| ApiError::invalid_field("name", e.message))?,
        None => current.name.clone(),
    };
    let key = match &body.key {
        Some(k) => {
            let key = normalized_key(k)?;
            if key != current.key {
                lock_workspace_projects(&mut tx, me.ws).await?;
                if key_taken(&mut tx, me.ws, Some(id)).await?.contains(&key) {
                    return Err(ApiError::invalid_field("key", format!("Another project already uses the key {key}.")));
                }
            }
            key
        }
        None => current.key.clone(),
    };
    let theme = match &body.theme {
        Some(t) => theme_of(&t.colors, t.mode, t.intensity, t.grain)?,
        None => current.theme.clone(),
    };
    let icon = match &body.icon {
        Some(icon) => normalized_icon(icon)?,
        None => current.icon.clone(),
    };
    let notes = body.notes.clone().unwrap_or(current.notes.clone());
    let visibility = body.visibility.unwrap_or(current.visibility);
    // Visibility moves who can see it: note everyone's access before, and who guests can see.
    let moved = visibility != current.visibility;
    let watchers = if moved { members_access(&mut tx, me.ws).await? } else { Vec::new() };
    let people_before = if moved { people_views(&mut tx, me.ws, &[]).await? } else { PeopleViews::new() };
    sqlx::query(
        "UPDATE project SET name = $2, key = $3, notes = $4, icon = $5, color = $6, theme = $7, visibility = $8, search_norm = $9
         WHERE id = $1",
    )
    .bind(id)
    .bind(&name)
    .bind(&key)
    .bind(&notes)
    .bind(&icon)
    .bind(body.color.as_deref().map(str::trim).filter(|c| !c.is_empty()).unwrap_or(&current.color))
    .bind(sqlx::types::Json(&theme))
    .bind(visibility.as_str())
    .bind(project_search_text(&name, &key, &notes))
    .execute(&mut *tx)
    .await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    let project = repo::project(&mut tx, id).await?;
    events.push(Scope::Project(id), EventKind::ProjectUpdated, &project);
    if project.key != current.key || project.name != current.name {
        // The database renamed the project's channel with it.
        chat::project_channel_updated(&mut tx, &mut events, id).await?;
    }
    for (user, before) in watchers {
        reconcile_access(&mut tx, &mut events, me.ws, user, &before).await?;
    }
    if moved {
        people_changed(&mut events, &people_before, &people_views(&mut tx, me.ws, &[]).await?);
        audit::write(
            &mut tx,
            Some(me.ws),
            Some(me.user_id),
            "project.visibility",
            &id.to_string(),
            json!({ "visibility": visibility, "name": project.name }),
        )
        .await?;
    }
    events.commit(tx, &state).await?;
    Ok(Json(project))
}

/// Every active member's visible projects, before a change that can move many people's access.
async fn members_access(conn: &mut PgConnection, ws: Uuid) -> ApiResult<Vec<(Uuid, Vec<(Uuid, Level)>)>> {
    let users: Vec<Uuid> =
        sqlx::query_scalar("SELECT user_id FROM workspace_member WHERE workspace_id = $1 AND deactivated_at IS NULL")
            .bind(ws)
            .fetch_all(&mut *conn)
            .await?;
    let mut out = Vec::new();
    for user in users {
        out.push((user, visible_projects(conn, ws, user).await?));
    }
    Ok(out)
}

pub async fn set_archived(
    state: &AppState,
    session: Session,
    id: Uuid,
    archived: bool,
) -> ApiResult<Json<ProjectRecord>> {
    let me = member_for_project(state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, id, Level::Manage).await?;
    let watchers = members_access(&mut tx, me.ws).await?;
    sqlx::query(
        "UPDATE project SET archived_at = CASE WHEN $2 THEN coalesce(archived_at, now()) ELSE NULL END WHERE id = $1",
    )
    .bind(id)
    .bind(archived)
    .execute(&mut *tx)
    .await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    let project = repo::project(&mut tx, id).await?;
    events.push(Scope::Project(id), EventKind::ProjectUpdated, &project);
    for (user, before) in watchers {
        reconcile_access(&mut tx, &mut events, me.ws, user, &before).await?;
    }
    events.commit(tx, state).await?;
    Ok(Json(project))
}

pub async fn archive(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProjectRecord>> {
    set_archived(&state, session, id, true).await
}

pub async fn unarchive(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProjectRecord>> {
    set_archived(&state, session, id, false).await
}

/// Moves a project among the active projects.
pub async fn move_project(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(anchors): Json<Anchors>,
) -> ApiResult<Json<ProjectRecord>> {
    let me = member_for_project(&state, session, id).await?;
    me.write()?.not_guest()?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, id, Level::View).await?;
    lock_workspace_projects(&mut tx, me.ws).await?;
    let project = repo::project(&mut tx, id).await?;
    if project.archived_at.is_some() {
        return Err(ApiError::invalid("Archived projects keep their place. Unarchive it first."));
    }
    let position = position_in(
        &mut tx,
        "SELECT id, position FROM project WHERE workspace_id = $1 ORDER BY position",
        me.ws,
        Some(id),
        anchors,
        true,
    )
    .await?;
    sqlx::query("UPDATE project SET position = $2 WHERE id = $1").bind(id).bind(&position).execute(&mut *tx).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    let project = repo::project(&mut tx, id).await?;
    events.push(Scope::Project(id), EventKind::ProjectUpdated, &project);
    events.commit(tx, &state).await?;
    Ok(Json(project))
}

pub async fn delete(State(state): State<AppState>, session: Session, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let me = member_for_project(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, id, Level::Manage).await?;
    sqlx::query("SELECT id FROM project WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *tx).await?;
    let gone = repo::project(&mut tx, id).await?;
    let people_before = people_views(&mut tx, me.ws, &[]).await?;
    // Once it is gone nobody "can see" it, so each person who could gets the event addressed to them.
    let viewers: Vec<Uuid> = sqlx::query_scalar(
        "SELECT m.user_id FROM workspace_member m WHERE m.workspace_id = $1 AND EXISTS
           (SELECT 1 FROM ob_visible_projects($1, m.user_id) v WHERE v.project_id = $2) ORDER BY m.user_id",
    )
    .bind(me.ws)
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM project WHERE id = $1").bind(id).execute(&mut *tx).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    for user in viewers {
        events.push(Scope::User(user), EventKind::ProjectDeleted, Deleted { id });
    }
    people_changed(&mut events, &people_before, &people_views(&mut tx, me.ws, &[]).await?);
    audit::write(
        &mut tx,
        Some(me.ws),
        Some(me.user_id),
        "project.deleted",
        &id.to_string(),
        json!({ "name": gone.name, "key": gone.key }),
    )
    .await?;
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// One project's share of a snapshot, for someone who just gained access.
pub async fn bundle(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProjectBundle>> {
    let me = member_for_project(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
    require(&mut tx, &me, id, Level::View).await?;
    let head: i64 =
        sqlx::query_scalar("SELECT event_seq FROM workspace WHERE id = $1").bind(me.ws).fetch_one(&mut *tx).await?;
    let ids = [id];
    let channel = repo::project_channel(&mut tx, id).await?;
    // Whoever sees a project sees all of its pages.
    let docs: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM doc WHERE project_id = $1").bind(id).fetch_all(&mut *tx).await?;
    let bundle = ProjectBundle {
        head_seq: head,
        project: repo::project(&mut tx, id).await?,
        project_members: repo::project_members(&mut tx, &ids).await?,
        lanes: repo::lanes(&mut tx, &ids).await?,
        labels: repo::labels(&mut tx, &ids).await?,
        modules: repo::modules(&mut tx, &ids).await?,
        tasks: repo::tasks_in_projects(&mut tx, &ids).await?,
        channel: Some(channel.clone()),
        read: Some(repo::read_state(&mut tx, me.user_id, channel.id).await?),
        leases: repo::leases(&mut tx, &docs).await?,
        docs: repo::docs(&mut tx, &docs).await?,
    };
    tx.commit().await?;
    Ok(Json(bundle))
}

// --- Project members ---

pub async fn members(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<ProjectMemberRecord>>> {
    let me = member_for_project(&state, session, id).await?;
    let mut conn = state.pool.acquire().await?;
    require(&mut conn, &me, id, Level::View).await?;
    Ok(Json(repo::project_members(&mut conn, &[id]).await?))
}

#[derive(Deserialize)]
pub struct MemberRole {
    pub role: ProjectRole,
}

pub async fn set_member(
    State(state): State<AppState>,
    session: Session,
    Path((id, user)): Path<(Uuid, Uuid)>,
    Json(body): Json<MemberRole>,
) -> ApiResult<Json<ProjectMemberRecord>> {
    let me = member_for_project(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, id, Level::Manage).await?;
    let role = role_of(&mut tx, me.ws, user).await?;
    check_project_role(role, body.role)?;
    let record = ProjectMemberRecord { project_id: id, user_id: user, role: body.role };
    let from: Option<String> =
        sqlx::query_scalar("SELECT role FROM project_member WHERE project_id = $1 AND user_id = $2 FOR UPDATE")
            .bind(id)
            .bind(user)
            .fetch_optional(&mut *tx)
            .await?;
    if from.as_deref() == Some(body.role.as_str()) {
        return Ok(Json(record));
    }
    let before = visible_projects(&mut tx, me.ws, user).await?;
    let people_before = people_views(&mut tx, me.ws, &[]).await?;
    sqlx::query(
        "INSERT INTO project_member (workspace_id, project_id, user_id, role) VALUES ($1, $2, $3, $4)
         ON CONFLICT (project_id, user_id) DO UPDATE SET role = EXCLUDED.role",
    )
    .bind(me.ws)
    .bind(id)
    .bind(user)
    .bind(body.role.as_str())
    .execute(&mut *tx)
    .await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(id), EventKind::ProjectMemberSet, &record);
    reconcile_access(&mut tx, &mut events, me.ws, user, &before).await?;
    people_changed(&mut events, &people_before, &people_views(&mut tx, me.ws, &[]).await?);
    let name = repo::project(&mut tx, id).await?.name;
    audit::write(
        &mut tx,
        Some(me.ws),
        Some(me.user_id),
        "project.member_set",
        &id.to_string(),
        json!({ "user_id": user, "role": body.role, "from": from, "name": name }),
    )
    .await?;
    events.commit(tx, &state).await?;
    state.hub.recheck(user);
    Ok(Json(record))
}

pub async fn remove_member(
    State(state): State<AppState>,
    session: Session,
    Path((id, user)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let me = member_for_project(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, id, Level::Manage).await?;
    let before = visible_projects(&mut tx, me.ws, user).await?;
    let people_before = people_views(&mut tx, me.ws, &[]).await?;
    let n = sqlx::query("DELETE FROM project_member WHERE project_id = $1 AND user_id = $2")
        .bind(id)
        .bind(user)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found());
    }
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(id), EventKind::ProjectMemberRemoved, AccessChange { user_id: user, project_id: id });
    reconcile_access(&mut tx, &mut events, me.ws, user, &before).await?;
    people_changed(&mut events, &people_before, &people_views(&mut tx, me.ws, &[]).await?);
    let name = repo::project(&mut tx, id).await?.name;
    audit::write(
        &mut tx,
        Some(me.ws),
        Some(me.user_id),
        "project.member_removed",
        &id.to_string(),
        json!({ "user_id": user, "name": name }),
    )
    .await?;
    events.commit(tx, &state).await?;
    state.hub.recheck(user);
    Ok(StatusCode::NO_CONTENT)
}

/// The person's level in a project, for the client's menus.
pub async fn my_level(conn: &mut PgConnection, me: &Member, project: Uuid) -> ApiResult<Level> {
    project_level(conn, me.ws, me.user_id, project).await
}
