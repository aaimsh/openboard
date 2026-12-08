//! Invite links. A guest invite names its projects and a role in each; accepting creates the
//! account, the membership and the project rows in one transaction.
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use chrono::Utc;
use ob_shared::access::check_project_role;
use ob_shared::model::{ProjectRole, WorkspaceRole};
use ob_shared::records::InviteRecord;
use ob_shared::wire::EventKind;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::audit;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};
use crate::repo;
use crate::security::{check_password_rules, email_norm, hash_password, new_token, token_hash, verify_password};
use crate::service::auth::{SignedIn, check_email, check_name, new_session, session_label, user};
use crate::service::members::{member_event, reconcile_access};
use crate::state::AppState;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InviteProject {
    pub project_id: Uuid,
    pub role: ProjectRole,
}

#[derive(Deserialize)]
pub struct CreateBody {
    pub role: WorkspaceRole,
    #[serde(default)]
    pub projects: Vec<InviteProject>,
    #[serde(default)]
    pub max_uses: Option<i32>,
    #[serde(default)]
    pub expires_in_days: Option<i64>,
}

pub fn check_invite(role: WorkspaceRole, projects: &[InviteProject]) -> ApiResult<()> {
    if role == WorkspaceRole::Owner {
        return Err(ApiError::invalid_field("role", "Invite as admin, member or guest."));
    }
    if role == WorkspaceRole::Guest && projects.is_empty() {
        return Err(ApiError::invalid_field("projects", "A guest invite names at least one project."));
    }
    for p in projects {
        check_project_role(role, p.role)?;
    }
    Ok(())
}

pub async fn create(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Json(body): Json<CreateBody>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?.staff()?;
    check_invite(body.role, &body.projects)?;
    if body.role == WorkspaceRole::Admin && me.role != WorkspaceRole::Owner {
        return Err(ApiError::forbidden("Only the owner can invite admins."));
    }
    let max_uses = body.max_uses.unwrap_or(1);
    if !(1..=1000).contains(&max_uses) {
        return Err(ApiError::invalid_field("max_uses", "An invite can be used 1 to 1000 times."));
    }
    let days = body.expires_in_days.unwrap_or(7);
    if !(1..=30).contains(&days) {
        return Err(ApiError::invalid_field("expires_in_days", "An invite lasts 1 to 30 days."));
    }
    let mut tx = state.pool.begin().await?;
    let id = Uuid::new_v4();
    let token = new_token();
    let expires = Utc::now() + chrono::Duration::days(days);
    sqlx::query(
        "INSERT INTO invite (id, workspace_id, token_hash, role, created_by, expires_at, max_uses) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(ws)
    .bind(token_hash(&token))
    .bind(body.role.as_str())
    .bind(me.user_id)
    .bind(expires)
    .bind(max_uses)
    .execute(&mut *tx)
    .await?;
    for p in &body.projects {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM project WHERE id = $1 AND workspace_id = $2)")
                .bind(p.project_id)
                .bind(ws)
                .fetch_one(&mut *tx)
                .await?;
        if !exists {
            return Err(ApiError::invalid_field("projects", "One of the projects no longer exists."));
        }
        sqlx::query("INSERT INTO invite_project (workspace_id, invite_id, project_id, role) VALUES ($1, $2, $3, $4)")
            .bind(ws)
            .bind(id)
            .bind(p.project_id)
            .bind(p.role.as_str())
            .execute(&mut *tx)
            .await?;
    }
    // The audit row names each project by its key too, so it reads well after a project is gone.
    let keys: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, key FROM project WHERE id = ANY($1)")
        .bind(body.projects.iter().map(|p| p.project_id).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await?;
    let projects: Vec<serde_json::Value> = body
        .projects
        .iter()
        .map(|p| {
            let key = keys.iter().find(|(id, _)| *id == p.project_id).map(|(_, k)| k.as_str()).unwrap_or_default();
            json!({ "project_id": p.project_id, "role": p.role, "key": key })
        })
        .collect();
    audit::write(
        &mut tx,
        Some(ws),
        Some(me.user_id),
        "invite.created",
        &id.to_string(),
        json!({ "role": body.role, "projects": projects }),
    )
    .await?;
    let record = repo::invite(&mut tx, ws, id).await?;
    let mut events = Events::new(ws, Some(me.user_id));
    events.push(Scope::Admins, EventKind::InviteCreated, &record);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "token": token, "expires_at": expires }))))
}

pub async fn list(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
) -> ApiResult<Json<Vec<InviteRecord>>> {
    let me = Member::load(&state, session, ws).await?;
    me.staff()?;
    let mut conn = state.pool.acquire().await?;
    Ok(Json(repo::invites(&mut conn, ws, None).await?))
}

pub async fn revoke(
    State(state): State<AppState>,
    session: Session,
    Path((ws, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?.staff()?;
    let mut tx = state.pool.begin().await?;
    let n =
        sqlx::query("UPDATE invite SET revoked_at = now() WHERE id = $1 AND workspace_id = $2 AND revoked_at IS NULL")
            .bind(id)
            .bind(ws)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found());
    }
    audit::write(&mut tx, Some(ws), Some(me.user_id), "invite.revoked", &id.to_string(), json!({})).await?;
    let record = repo::invite(&mut tx, ws, id).await?;
    let mut events = Events::new(ws, Some(me.user_id));
    events.push(Scope::Admins, EventKind::InviteUpdated, &record);
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// id, workspace, role, workspace name, inviter's name, inviter's id
type InviteRow = (Uuid, Uuid, String, String, String, Uuid);

async fn usable_invite(conn: &mut sqlx::PgConnection, token: &str, lock: bool) -> ApiResult<InviteRow> {
    let sql = format!(
        "SELECT i.id, i.workspace_id, i.role, w.name, u.name, i.created_by FROM invite i
         JOIN workspace w ON w.id = i.workspace_id JOIN app_user u ON u.id = i.created_by
         WHERE i.token_hash = $1 AND i.revoked_at IS NULL AND i.expires_at > now() AND i.uses < i.max_uses{}",
        if lock { " FOR UPDATE OF i" } else { "" }
    );
    let row: Option<InviteRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(token_hash(token)).fetch_optional(conn).await?;
    row.ok_or_else(|| {
        ApiError::new(
            StatusCode::GONE,
            "invite_unusable",
            "This invite was used, revoked or has expired. Ask for a new one.",
        )
    })
}

/// What the Join screen shows before someone accepts: who invited them (and their avatar's
/// colour), to which workspace, as what, and to which projects in which role, in the sidebar's
/// order.
pub async fn show(State(state): State<AppState>, Path(token): Path<String>) -> ApiResult<Json<serde_json::Value>> {
    let mut conn = state.pool.acquire().await?;
    let (invite_id, _, role, workspace, inviter, inviter_id) = usable_invite(&mut conn, &token, false).await?;
    let color: String =
        sqlx::query_scalar("SELECT color FROM app_user WHERE id = $1").bind(inviter_id).fetch_one(&mut *conn).await?;
    let projects: Vec<(String, String)> = sqlx::query_as(
        "SELECT p.name, ip.role FROM invite_project ip JOIN project p ON p.id = ip.project_id
         WHERE ip.invite_id = $1 ORDER BY p.position",
    )
    .bind(invite_id)
    .fetch_all(&mut *conn)
    .await?;
    let projects: Vec<serde_json::Value> =
        projects.into_iter().map(|(name, role)| json!({ "name": name, "role": role })).collect();
    Ok(Json(json!({
        "workspace_name": workspace,
        "role": role,
        "invited_by": inviter,
        "invited_by_color": color,
        "projects": projects,
    })))
}

#[derive(Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct AcceptBody {
    pub name: String,
    pub email: String,
    pub password: String,
    #[serde(default)]
    pub device: String,
    /// Sign a browser in with a cookie instead of returning the token.
    #[serde(default)]
    pub cookie: bool,
}

pub async fn accept(
    State(state): State<AppState>,
    Path(token): Path<String>,
    headers: HeaderMap,
    Json(body): Json<AcceptBody>,
) -> ApiResult<Response> {
    let name = check_name(&body.name)?;
    let email = check_email(&body.email)?;
    check_password_rules(&body.password)?;
    let new_hash = hash_password(body.password.clone()).await?;

    let mut tx = state.pool.begin().await?;
    let (invite_id, ws, role, _, _, invited_by) = usable_invite(&mut tx, &token, true).await?;
    let role = WorkspaceRole::parse(&role).ok_or_else(|| ApiError::internal("invite role"))?;
    // An existing account joins with its own password; otherwise a new account is made.
    let existing: Option<(Uuid, String)> =
        sqlx::query_as("SELECT id, password_hash FROM app_user WHERE email_norm = $1")
            .bind(email_norm(&email))
            .fetch_optional(&mut *tx)
            .await?;
    let user_id = match existing {
        Some((id, hash)) => {
            if !verify_password(body.password, hash).await? {
                return Err(ApiError::invalid_field("password", "This email has an account. Enter its password."));
            }
            let member: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM workspace_member WHERE workspace_id = $1 AND user_id = $2)",
            )
            .bind(ws)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if member {
                return Err(ApiError::conflict(
                    "already_member",
                    "You are already in this workspace. Sign in instead.",
                ));
            }
            id
        }
        None => {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO app_user (id, email, email_norm, name, password_hash) VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(id)
            .bind(body.email.trim())
            .bind(&email)
            .bind(&name)
            .bind(&new_hash)
            .execute(&mut *tx)
            .await?;
            id
        }
    };
    sqlx::query("INSERT INTO workspace_member (workspace_id, user_id, role) VALUES ($1, $2, $3)")
        .bind(ws)
        .bind(user_id)
        .bind(role.as_str())
        .execute(&mut *tx)
        .await?;
    let projects: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT project_id, role FROM invite_project WHERE invite_id = $1 ORDER BY project_id")
            .bind(invite_id)
            .fetch_all(&mut *tx)
            .await?;
    if role == WorkspaceRole::Guest && projects.is_empty() {
        return Err(ApiError::new(
            StatusCode::GONE,
            "invite_unusable",
            "This invite's projects were deleted. Ask for a new one.",
        ));
    }
    let mut events = Events::new(ws, Some(user_id));
    for (project_id, project_role) in &projects {
        let project_role = ProjectRole::parse(project_role).ok_or_else(|| ApiError::internal("invite project role"))?;
        check_project_role(role, project_role)?;
        sqlx::query("INSERT INTO project_member (workspace_id, project_id, user_id, role) VALUES ($1, $2, $3, $4)")
            .bind(ws)
            .bind(project_id)
            .bind(user_id)
            .bind(project_role.as_str())
            .execute(&mut *tx)
            .await?;
        events.push(
            Scope::Project(*project_id),
            EventKind::ProjectMemberSet,
            json!({ "project_id": project_id, "user_id": user_id, "role": project_role }),
        );
    }
    sqlx::query("UPDATE invite SET uses = uses + 1 WHERE id = $1").bind(invite_id).execute(&mut *tx).await?;
    member_event(&mut tx, &mut events, EventKind::MemberJoined, user_id).await?;
    reconcile_access(&mut tx, &mut events, ws, user_id, &[]).await?;
    // What was said before they joined counts as read.
    crate::service::chat::read_history_of_new_channels(&mut tx, ws, user_id, &[]).await?;
    audit::write(
        &mut tx,
        Some(ws),
        Some(user_id),
        "invite.accepted",
        &invite_id.to_string(),
        json!({ "role": role, "invited_by": invited_by }),
    )
    .await?;
    events.push(Scope::Admins, EventKind::InviteUpdated, &repo::invite(&mut tx, ws, invite_id).await?);
    let token = new_session(&mut tx, &state, user_id, session_label(&body.device, "join")).await?;
    let user = user(&mut tx, user_id).await?;
    let workspaces = vec![crate::service::auth::WorkspaceRef {
        id: ws,
        name: crate::repo::workspace(&mut tx, ws).await?.name,
        slug: crate::repo::workspace(&mut tx, ws).await?.slug,
        role: role.as_str().into(),
    }];
    events.commit(tx, &state).await?;
    Ok(SignedIn { token: Some(token), user, workspaces }.answer(StatusCode::CREATED, body.cookie, &headers, &state))
}
