//! Members: roles, deactivation, ownership, and what a change of access does.
use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, State};
use ob_shared::access::Level;
use ob_shared::model::WorkspaceRole;
use ob_shared::records::{AccessChange, Deleted, MemberChange, PersonRecord};
use ob_shared::wire::EventKind;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::access::{people_changed, people_views, visible_projects};
use crate::audit;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};
use crate::repo;
use crate::service::chat::{read_history, read_history_of_new_channels, visible_channel_ids};
use crate::state::AppState;

pub async fn role_of(conn: &mut PgConnection, ws: Uuid, user: Uuid) -> ApiResult<WorkspaceRole> {
    let role: Option<String> =
        sqlx::query_scalar("SELECT role FROM workspace_member WHERE workspace_id = $1 AND user_id = $2")
            .bind(ws)
            .bind(user)
            .fetch_optional(conn)
            .await?;
    role.and_then(|r| WorkspaceRole::parse(&r)).ok_or_else(ApiError::not_found)
}

/// Admins cannot change, deactivate or reset the owner, and nobody acts on themselves this way.
pub fn check_can_touch(me: &Member, target: Uuid, target_role: WorkspaceRole) -> ApiResult<()> {
    if target_role == WorkspaceRole::Owner && me.role != WorkspaceRole::Owner {
        return Err(ApiError::forbidden("Only the owner can change the owner's account."));
    }
    if target == me.user_id {
        return Err(ApiError::forbidden("You can't do this to your own account."));
    }
    Ok(())
}

/// After a change that may move someone's access: access events (first), and for every project
/// they lost, their open tasks there unassigned and their pins there removed.
pub async fn reconcile_access(
    conn: &mut PgConnection,
    events: &mut Events,
    ws: Uuid,
    user: Uuid,
    before: &[(Uuid, Level)],
) -> ApiResult<()> {
    let after: HashMap<Uuid, Level> = visible_projects(conn, ws, user).await?.into_iter().collect();
    let before: HashMap<Uuid, Level> = before.iter().copied().collect();
    let mut access = Events::new(ws, events.actor);
    let mut lost = Vec::new();
    // A project's channel comes with it; what was said there before counts as read.
    let gained: Vec<Uuid> = after.keys().filter(|p| !before.contains_key(p)).copied().collect();
    if !gained.is_empty() {
        let channels: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM channel WHERE project_id = ANY($1)")
            .bind(&gained)
            .fetch_all(&mut *conn)
            .await?;
        read_history(conn, ws, user, &channels).await?;
    }
    for (project, level) in &after {
        if before.get(project) != Some(level) {
            access.push(
                Scope::User(user),
                EventKind::AccessProjectGranted,
                AccessChange { user_id: user, project_id: *project },
            );
        }
    }
    for project in before.keys() {
        if !after.contains_key(project) {
            access.push(
                Scope::User(user),
                EventKind::AccessProjectRevoked,
                AccessChange { user_id: user, project_id: *project },
            );
            lost.push(*project);
        }
    }
    // Someone who can no longer edit cannot stay assigned. Archiving caps edit at view only
    // while it lasts, so it is not counted: the level here is the one without that cap.
    let editable: Vec<Uuid> = sqlx::query_scalar(
        "SELECT p.id FROM project p
         JOIN workspace_member m ON m.workspace_id = p.workspace_id AND m.user_id = $2
         LEFT JOIN project_member pm ON pm.project_id = p.id AND pm.user_id = $2
         WHERE p.workspace_id = $1 AND p.id = ANY($3)
           AND ob_project_level(m.role, m.deactivated_at IS NOT NULL, pm.role, p.visibility, false) IN ('edit', 'manage')",
    )
    .bind(ws)
    .bind(user)
    .bind(before.keys().copied().collect::<Vec<_>>())
    .fetch_all(&mut *conn)
    .await?;
    let cannot_edit: Vec<Uuid> = before.keys().copied().filter(|p| !editable.contains(p)).collect();
    unassign_open_tasks(conn, events, user, Some(&cannot_edit)).await?;
    let pins: Vec<Uuid> = sqlx::query_scalar(
        "DELETE FROM pin WHERE workspace_id = $1 AND user_id = $2 AND project_id = ANY($3) RETURNING id",
    )
    .bind(ws)
    .bind(user)
    .bind(&lost)
    .fetch_all(&mut *conn)
    .await?;
    for id in pins {
        events.push(Scope::User(user), EventKind::PinDeleted, Deleted { id });
    }
    events.prepend(access);
    Ok(())
}

/// Clears `user` from open (not done, not archived) tasks, in `projects` or everywhere. Returns
/// how many.
pub async fn unassign_open_tasks(
    conn: &mut PgConnection,
    events: &mut Events,
    user: Uuid,
    projects: Option<&[Uuid]>,
) -> ApiResult<usize> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE task t SET assignee_id = NULL, updated_at = now()
         FROM lane l, project p
         WHERE l.id = t.lane_id AND p.id = t.project_id AND p.workspace_id = $1
           AND t.assignee_id = $2 AND l.status <> 'done' AND t.archived_at IS NULL
           AND ($3::uuid[] IS NULL OR t.project_id = ANY($3))
         RETURNING t.id",
    )
    .bind(events.ws)
    .bind(user)
    .bind(projects)
    .fetch_all(&mut *conn)
    .await?;
    for id in &ids {
        sqlx::query("INSERT INTO task_change (task_id, actor_id, field, old_value, new_value) SELECT $1, $2, 'assignee', name, '' FROM app_user WHERE id = $3")
            .bind(id)
            .bind(events.actor)
            .bind(user)
            .execute(&mut *conn)
            .await?;
    }
    for task in repo::tasks_by_id(conn, &ids).await? {
        events.push(Scope::Project(task.project_id), EventKind::TaskUpdated, &task);
    }
    Ok(ids.len())
}

pub async fn member_event(
    conn: &mut PgConnection,
    events: &mut Events,
    kind: EventKind,
    user: Uuid,
) -> ApiResult<PersonRecord> {
    let person = repo::person(conn, events.ws, user).await?;
    events.push(Scope::All, kind, MemberChange { user_id: user, person: person.clone() });
    Ok(person)
}

// --- Handlers ---

pub async fn list(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
) -> ApiResult<Json<Vec<PersonRecord>>> {
    let me = Member::load(&state, session, ws).await?;
    let mut conn = state.pool.acquire().await?;
    Ok(Json(repo::people(&mut conn, ws, me.user_id).await?))
}

#[derive(Deserialize)]
pub struct RoleBody {
    pub role: WorkspaceRole,
}

pub async fn set_role(
    State(state): State<AppState>,
    session: Session,
    Path((ws, target)): Path<(Uuid, Uuid)>,
    Json(body): Json<RoleBody>,
) -> ApiResult<Json<PersonRecord>> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?.staff()?;
    if body.role == WorkspaceRole::Owner {
        return Err(ApiError::invalid_field("role", "Use Transfer ownership to make someone the owner."));
    }
    let mut tx = state.pool.begin().await?;
    let current = role_of(&mut tx, ws, target).await?;
    check_can_touch(&me, target, current)?;
    if body.role == WorkspaceRole::Admin && me.role != WorkspaceRole::Owner && current != WorkspaceRole::Admin {
        return Err(ApiError::forbidden("Only the owner can make admins."));
    }
    if body.role == current {
        return Ok(Json(repo::person(&mut tx, ws, target).await?));
    }
    let before = visible_projects(&mut tx, ws, target).await?;
    let people_before = people_views(&mut tx, ws, &[target]).await?;
    let channels_before = visible_channel_ids(&mut tx, ws, target).await?;
    sqlx::query("UPDATE workspace_member SET role = $3 WHERE workspace_id = $1 AND user_id = $2")
        .bind(ws)
        .bind(target)
        .bind(body.role.as_str())
        .execute(&mut *tx)
        .await?;
    let mut events = Events::new(ws, Some(me.user_id));
    if body.role == WorkspaceRole::Guest {
        // A guest cannot be a manager: their manager rows become editor rows.
        let changed: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE project_member SET role = 'editor' WHERE workspace_id = $1 AND user_id = $2 AND role = 'manager' RETURNING project_id",
        )
        .bind(ws)
        .bind(target)
        .fetch_all(&mut *tx)
        .await?;
        for project_id in changed {
            events.push(
                Scope::Project(project_id),
                EventKind::ProjectMemberSet,
                json!({ "project_id": project_id, "user_id": target, "role": "editor" }),
            );
        }
    }
    let person = member_event(&mut tx, &mut events, EventKind::MemberUpdated, target).await?;
    reconcile_access(&mut tx, &mut events, ws, target, &before).await?;
    // Public channels come with a member's role.
    read_history_of_new_channels(&mut tx, ws, target, &channels_before).await?;
    people_changed(&mut events, &people_before, &people_views(&mut tx, ws, &[target]).await?);
    audit::write(
        &mut tx,
        Some(ws),
        Some(me.user_id),
        "member.role",
        &target.to_string(),
        json!({ "role": body.role, "from": current }),
    )
    .await?;
    events.commit(tx, &state).await?;
    state.hub.recheck(target);
    Ok(Json(person))
}

/// Signs them out everywhere, closes their connections and unassigns their open tasks. Their
/// history and messages stay.
pub async fn deactivate(
    State(state): State<AppState>,
    session: Session,
    Path((ws, target)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<PersonRecord>> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?.staff()?;
    let mut tx = state.pool.begin().await?;
    let role = role_of(&mut tx, ws, target).await?;
    check_can_touch(&me, target, role)?;
    if role == WorkspaceRole::Owner {
        return Err(ApiError::forbidden("The owner can't be deactivated. Transfer ownership first."));
    }
    let mut events = Events::new(ws, Some(me.user_id));
    let n = sqlx::query(
        "UPDATE workspace_member SET deactivated_at = now() WHERE workspace_id = $1 AND user_id = $2 AND deactivated_at IS NULL",
    )
    .bind(ws)
    .bind(target)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(ApiError::conflict("already_deactivated", "This person is already deactivated."));
    }
    // Sessions end everywhere (one workspace per server); API tokens of this workspace too.
    sqlx::query(
        "UPDATE auth_token SET revoked_at = now() WHERE user_id = $1 AND revoked_at IS NULL AND (kind = 'session' OR workspace_id = $2)",
    )
    .bind(target)
    .bind(ws)
    .execute(&mut *tx)
    .await?;
    let unassigned = unassign_open_tasks(&mut tx, &mut events, target, None).await?;
    let person = member_event(&mut tx, &mut events, EventKind::MemberUpdated, target).await?;
    audit::write(
        &mut tx,
        Some(ws),
        Some(me.user_id),
        "member.deactivated",
        &target.to_string(),
        json!({ "unassigned": unassigned }),
    )
    .await?;
    events.commit(tx, &state).await?;
    state.hub.recheck(target);
    Ok(Json(person))
}

pub async fn reactivate(
    State(state): State<AppState>,
    session: Session,
    Path((ws, target)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<PersonRecord>> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?.staff()?;
    let mut tx = state.pool.begin().await?;
    let role = role_of(&mut tx, ws, target).await?;
    check_can_touch(&me, target, role)?;
    sqlx::query("UPDATE workspace_member SET deactivated_at = NULL WHERE workspace_id = $1 AND user_id = $2")
        .bind(ws)
        .bind(target)
        .execute(&mut *tx)
        .await?;
    // What was said while they were away counts as read.
    read_history_of_new_channels(&mut tx, ws, target, &[]).await?;
    let mut events = Events::new(ws, Some(me.user_id));
    let person = member_event(&mut tx, &mut events, EventKind::MemberUpdated, target).await?;
    audit::write(&mut tx, Some(ws), Some(me.user_id), "member.reactivated", &target.to_string(), json!({})).await?;
    events.commit(tx, &state).await?;
    Ok(Json(person))
}

#[derive(Deserialize)]
pub struct TransferBody {
    pub user_id: Uuid,
}

/// The owner hands the workspace to an active member or admin and becomes an admin.
pub async fn transfer_ownership(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Json(body): Json<TransferBody>,
) -> ApiResult<Json<Vec<PersonRecord>>> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?;
    if me.role != WorkspaceRole::Owner {
        return Err(ApiError::forbidden("Only the owner can transfer ownership."));
    }
    me.session.in_app()?;
    let mut tx = state.pool.begin().await?;
    let (role, deactivated): (String, bool) = sqlx::query_as(
        "SELECT role, deactivated_at IS NOT NULL FROM workspace_member WHERE workspace_id = $1 AND user_id = $2 FOR UPDATE",
    )
    .bind(ws)
    .bind(body.user_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(ApiError::not_found)?;
    if deactivated || role == "guest" || body.user_id == me.user_id {
        return Err(ApiError::invalid_field("user_id", "Choose an active member or admin."));
    }
    let before = visible_projects(&mut tx, ws, body.user_id).await?;
    sqlx::query("UPDATE workspace_member SET role = 'admin' WHERE workspace_id = $1 AND user_id = $2")
        .bind(ws)
        .bind(me.user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE workspace_member SET role = 'owner' WHERE workspace_id = $1 AND user_id = $2")
        .bind(ws)
        .bind(body.user_id)
        .execute(&mut *tx)
        .await?;
    let mut events = Events::new(ws, Some(me.user_id));
    let a = member_event(&mut tx, &mut events, EventKind::MemberUpdated, me.user_id).await?;
    let b = member_event(&mut tx, &mut events, EventKind::MemberUpdated, body.user_id).await?;
    reconcile_access(&mut tx, &mut events, ws, body.user_id, &before).await?;
    audit::write(&mut tx, Some(ws), Some(me.user_id), "workspace.ownership", &body.user_id.to_string(), json!({}))
        .await?;
    events.commit(tx, &state).await?;
    Ok(Json(vec![a, b]))
}
