//! Setup, sign-in, sessions, password change and reset links.
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::audit;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::security::{check_password_rules, email_norm, hash_password, new_token, token_hash, verify_password};
use crate::state::AppState;

#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SignedIn {
    /// The session's secret, for apps and `ob`. A browser that asked for a cookie gets that
    /// instead, and no token here.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub token: Option<String>,
    pub user: User,
    pub workspaces: Vec<WorkspaceRef>,
}

impl SignedIn {
    /// The answer to a sign-in. With `cookie` (the web app asks for it), the session goes in a
    /// cookie that the page's scripts can't read, so a script that got into the page can't copy
    /// it.
    pub fn answer(mut self, status: StatusCode, cookie: bool, headers: &HeaderMap, state: &AppState) -> Response {
        if cookie && let Some(token) = self.token.take() {
            let set = crate::auth::sign_in_cookie(headers, &token, state.config.session_lifetime);
            return (status, [(header::SET_COOKIE, set)], Json(self)).into_response();
        }
        (status, Json(self)).into_response()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct WorkspaceRef {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    #[cfg_attr(feature = "ts", ts(as = "ob_shared::model::WorkspaceRole"))]
    pub role: String,
}

pub async fn user(conn: &mut sqlx::PgConnection, id: Uuid) -> ApiResult<User> {
    Ok(sqlx::query_as("SELECT id, email, name, color FROM app_user WHERE id = $1").bind(id).fetch_one(conn).await?)
}

async fn workspaces(conn: &mut sqlx::PgConnection, user: Uuid) -> ApiResult<Vec<WorkspaceRef>> {
    Ok(sqlx::query_as(
        "SELECT w.id, w.name, w.slug, m.role FROM workspace w JOIN workspace_member m ON m.workspace_id = w.id
         WHERE m.user_id = $1 AND m.deactivated_at IS NULL ORDER BY w.created_at",
    )
    .bind(user)
    .fetch_all(conn)
    .await?)
}

/// Creates a session token for `user` and returns the secret.
pub async fn new_session(
    conn: &mut sqlx::PgConnection,
    state: &AppState,
    user: Uuid,
    label: &str,
) -> ApiResult<String> {
    let token = new_token();
    sqlx::query(
        "INSERT INTO auth_token (id, user_id, kind, token_hash, label, expires_at) VALUES ($1, $2, 'session', $3, $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(user)
    .bind(token_hash(&token))
    .bind(label)
    .bind(Utc::now() + state.config.session_lifetime)
    .execute(conn)
    .await?;
    Ok(token)
}

pub fn check_name(name: &str) -> ApiResult<String> {
    ob_shared::rules::text::required_text(name, "Name").map_err(|e| ApiError::invalid_field("name", e.message))
}

pub fn check_email(email: &str) -> ApiResult<String> {
    let e = email_norm(email);
    let ok = e.len() <= 254
        && e.split_once('@').is_some_and(|(a, d)| !a.is_empty() && d.contains('.') && !d.starts_with('.'))
        && !e.contains(char::is_whitespace);
    if ok { Ok(e) } else { Err(ApiError::invalid_field("email", "Enter an email address like name@example.com.")) }
}

// --- Meta ---

pub async fn meta(State(state): State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let set_up: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM workspace)").fetch_one(&state.pool).await?;
    let (a, b, c) = state.config.min_client_version;
    Ok(Json(json!({
        "product": "OpenBoard Online",
        "version": env!("CARGO_PKG_VERSION"),
        "api": 1,
        "set_up": set_up,
        "min_client_version": format!("{a}.{b}.{c}"),
        // The largest file people can put in text, in bytes.
        "file_limit": state.config.file_body_limit,
    })))
}

// --- Setup ---

#[derive(Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SetupBody {
    pub setup_token: String,
    pub workspace_name: String,
    pub name: String,
    pub email: String,
    pub password: String,
    #[serde(default)]
    pub device: String,
    /// Sign a browser in with a cookie instead of returning the token.
    #[serde(default)]
    pub cookie: bool,
}

/// A session's label: the device the app said it runs on, or how the session began.
pub fn session_label<'a>(device: &'a str, otherwise: &'a str) -> &'a str {
    let device = device.trim();
    if device.is_empty() { otherwise } else { device }
}

pub async fn setup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SetupBody>,
) -> ApiResult<Response> {
    let expected = state.config.setup_token.as_deref().filter(|t| !t.is_empty());
    let given = token_hash(&body.setup_token);
    if expected.is_none_or(|t| token_hash(t) != given) {
        return Err(ApiError::forbidden("The setup token is wrong. It is in the server's OB_SETUP_TOKEN setting."));
    }
    let workspace_name = ob_shared::rules::text::required_text(&body.workspace_name, "Workspace name")
        .map_err(|e| ApiError::invalid_field("workspace_name", e.message))?;
    let name = check_name(&body.name)?;
    let email = check_email(&body.email)?;
    check_password_rules(&body.password)?;
    let hash = hash_password(body.password.clone()).await?;

    let mut tx = state.pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(7001)").execute(&mut *tx).await?;
    let done: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM workspace)").fetch_one(&mut *tx).await?;
    if done {
        return Err(ApiError::conflict("already_set_up", "This server is already set up. Sign in instead."));
    }
    let user_id = Uuid::new_v4();
    sqlx::query("INSERT INTO app_user (id, email, email_norm, name, password_hash) VALUES ($1, $2, $3, $4, $5)")
        .bind(user_id)
        .bind(body.email.trim())
        .bind(&email)
        .bind(&name)
        .bind(&hash)
        .execute(&mut *tx)
        .await?;
    let ws = Uuid::new_v4();
    sqlx::query("INSERT INTO workspace (id, name, slug) VALUES ($1, $2, $3)")
        .bind(ws)
        .bind(&workspace_name)
        .bind(slug(&workspace_name))
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO workspace_member (workspace_id, user_id, role) VALUES ($1, $2, 'owner')")
        .bind(ws)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    audit::write(&mut tx, Some(ws), Some(user_id), "workspace.setup", "", json!({})).await?;
    let token = new_session(&mut tx, &state, user_id, session_label(&body.device, "setup")).await?;
    let user = user(&mut tx, user_id).await?;
    let workspaces = workspaces(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(SignedIn { token: Some(token), user, workspaces }.answer(StatusCode::CREATED, body.cookie, &headers, &state))
}

fn slug(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let s: String = s.chars().take(40).collect();
    if s.is_empty() { "team".into() } else { s }
}

// --- Sign in and out ---

#[derive(Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct LoginBody {
    pub email: String,
    pub password: String,
    #[serde(default)]
    pub device: String,
    /// Sign a browser in with a cookie instead of returning the token.
    #[serde(default)]
    pub cookie: bool,
}

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> ApiResult<Response> {
    let email = email_norm(&body.email);
    let window_start = Utc::now() - state.config.login_failure_window;
    let failures: i64 = sqlx::query_scalar("SELECT count(*) FROM login_failure WHERE email_norm = $1 AND at > $2")
        .bind(&email)
        .bind(window_start)
        .fetch_one(&state.pool)
        .await?;
    if failures >= state.config.login_failures_allowed {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_attempts",
            "Too many wrong passwords. Wait 15 minutes or ask an admin for a reset link.",
        ));
    }
    let row: Option<(Uuid, String)> = sqlx::query_as("SELECT id, password_hash FROM app_user WHERE email_norm = $1")
        .bind(&email)
        .fetch_optional(&state.pool)
        .await?;
    // Hash even when the email is unknown, so timing doesn't tell which emails exist.
    let (user_id, hash) = match row {
        Some(row) => row,
        None => (Uuid::nil(), dummy_hash().await?),
    };
    let ok = verify_password(body.password, hash).await? && !user_id.is_nil();
    if !ok {
        sqlx::query("INSERT INTO login_failure (email_norm) VALUES ($1)").bind(&email).execute(&state.pool).await?;
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "wrong_password", "The email or password is wrong."));
    }
    let mut tx = state.pool.begin().await?;
    let workspaces = workspaces(&mut tx, user_id).await?;
    if workspaces.is_empty() {
        return Err(ApiError::forbidden("This account is deactivated. Ask an admin."));
    }
    sqlx::query("DELETE FROM login_failure WHERE email_norm = $1").bind(&email).execute(&mut *tx).await?;
    let token = new_session(&mut tx, &state, user_id, body.device.trim()).await?;
    let user = user(&mut tx, user_id).await?;
    tx.commit().await?;
    Ok(SignedIn { token: Some(token), user, workspaces }.answer(StatusCode::OK, body.cookie, &headers, &state))
}

/// An Argon2id hash of a random string, used to spend the same time on unknown emails.
async fn dummy_hash() -> ApiResult<String> {
    static DUMMY: tokio::sync::OnceCell<String> = tokio::sync::OnceCell::const_new();
    DUMMY.get_or_try_init(|| hash_password(new_token())).await.cloned()
}

/// Ends this session; a browser's cookie is removed too.
pub async fn logout(State(state): State<AppState>, headers: HeaderMap, session: Session) -> ApiResult<Response> {
    sqlx::query("UPDATE auth_token SET revoked_at = now() WHERE id = $1")
        .bind(session.token_id)
        .execute(&state.pool)
        .await?;
    state.hub.recheck(session.user_id);
    if session.cookie {
        let clear = crate::auth::signed_out_cookie(&headers);
        return Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, clear)]).into_response());
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

// --- Me ---

pub async fn me(State(state): State<AppState>, session: Session) -> ApiResult<Json<serde_json::Value>> {
    let mut conn = state.pool.acquire().await?;
    let user = user(&mut conn, session.user_id).await?;
    let mut workspaces = workspaces(&mut conn, session.user_id).await?;
    // An API token belongs to one workspace.
    if let Some(own) = session.workspace {
        workspaces.retain(|w| w.id == own);
    }
    let mut me = json!({ "user": user, "workspaces": workspaces });
    // `ob whoami` names the token it uses.
    if session.is_api() {
        let (name, scope, expires_at): (String, String, Option<chrono::DateTime<chrono::Utc>>) =
            sqlx::query_as("SELECT label, scope, expires_at FROM auth_token WHERE id = $1")
                .bind(session.token_id)
                .fetch_one(&mut *conn)
                .await?;
        me["token"] = json!({ "id": session.token_id, "name": name, "scope": scope, "expires_at": expires_at });
    }
    Ok(Json(me))
}

#[derive(Deserialize)]
pub struct MePatch {
    pub name: Option<String>,
    pub color: Option<String>,
}

pub async fn update_me(
    State(state): State<AppState>,
    session: Session,
    Json(body): Json<MePatch>,
) -> ApiResult<Json<User>> {
    if !session.can_write {
        return Err(ApiError::forbidden("This token can only read."));
    }
    let name = body.name.as_deref().map(check_name).transpose()?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE app_user SET name = coalesce($2, name), color = coalesce($3, color) WHERE id = $1")
        .bind(session.user_id)
        .bind(name)
        .bind(body.color.map(|c| c.trim().to_string()).filter(|c| !c.is_empty()))
        .execute(&mut *tx)
        .await?;
    let user = user(&mut tx, session.user_id).await?;
    // Everyone who can see this person hears about it, workspace by workspace, in this
    // transaction (in workspace order, so two such changes lock the counters in one order).
    let mut wss: Vec<Uuid> = sqlx::query_scalar("SELECT workspace_id FROM workspace_member WHERE user_id = $1")
        .bind(session.user_id)
        .fetch_all(&mut *tx)
        .await?;
    wss.sort();
    let mut written = Vec::new();
    for ws in wss {
        let mut events = crate::events::Events::new(ws, Some(session.user_id));
        crate::service::members::member_event(&mut tx, &mut events, ob_shared::wire::EventKind::MemberUpdated, user.id)
            .await?;
        written.push(events.write(&mut tx).await?);
    }
    tx.commit().await?;
    for w in &written {
        w.notify(&state);
    }
    Ok(Json(user))
}

#[derive(Deserialize)]
pub struct PasswordBody {
    pub current_password: String,
    pub new_password: String,
}

/// Changes the password and signs out every other session. API tokens stay: they are listed
/// and revoked on their own.
pub async fn change_password(
    State(state): State<AppState>,
    session: Session,
    Json(body): Json<PasswordBody>,
) -> ApiResult<StatusCode> {
    if session.kind != "session" {
        return Err(ApiError::forbidden("Change your password from the app."));
    }
    check_password_rules(&body.new_password)?;
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM app_user WHERE id = $1")
        .bind(session.user_id)
        .fetch_one(&state.pool)
        .await?;
    if !verify_password(body.current_password, hash).await? {
        return Err(ApiError::invalid_field("current_password", "The current password is wrong."));
    }
    let new_hash = hash_password(body.new_password).await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("UPDATE app_user SET password_hash = $2 WHERE id = $1")
        .bind(session.user_id)
        .bind(new_hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE auth_token SET revoked_at = now()
         WHERE user_id = $1 AND id <> $2 AND kind = 'session' AND revoked_at IS NULL",
    )
    .bind(session.user_id)
    .bind(session.token_id)
    .execute(&mut *tx)
    .await?;
    audit::write(&mut tx, None, Some(session.user_id), "password.changed", &session.user_id.to_string(), json!({}))
        .await?;
    tx.commit().await?;
    state.hub.recheck(session.user_id);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct SessionInfo {
    pub id: Uuid,
    pub kind: String,
    pub label: String,
    pub created_at: chrono::DateTime<Utc>,
    pub last_used_at: Option<chrono::DateTime<Utc>>,
    pub current: bool,
}

pub async fn sessions(State(state): State<AppState>, session: Session) -> ApiResult<Json<Vec<SessionInfo>>> {
    session.in_app()?;
    Ok(Json(
        sqlx::query_as(
            "SELECT id, kind, label, created_at, last_used_at, id = $2 AS current FROM auth_token
             WHERE user_id = $1 AND kind = 'session' AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())
             ORDER BY created_at DESC",
        )
        .bind(session.user_id)
        .bind(session.token_id)
        .fetch_all(&state.pool)
        .await?,
    ))
}

pub async fn delete_session(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<StatusCode> {
    session.in_app()?;
    let n = sqlx::query(
        "UPDATE auth_token SET revoked_at = now() WHERE id = $1 AND user_id = $2 AND kind = 'session' AND revoked_at IS NULL",
    )
            .bind(id)
            .bind(session.user_id)
            .execute(&state.pool)
            .await?
            .rows_affected();
    if n == 0 {
        return Err(ApiError::not_found());
    }
    state.hub.recheck(session.user_id);
    Ok(StatusCode::NO_CONTENT)
}

// --- Reset links ---

/// An admin makes a one-time link for someone who forgot their password. Valid 24 hours.
pub async fn create_reset(
    State(state): State<AppState>,
    session: Session,
    Path((ws, target)): Path<(Uuid, Uuid)>,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?.staff()?;
    let mut tx = state.pool.begin().await?;
    let target_role = crate::service::members::role_of(&mut tx, ws, target).await?;
    crate::service::members::check_can_touch(&me, target, target_role)?;
    let token = new_token();
    let expires = Utc::now() + chrono::Duration::hours(24);
    sqlx::query(
        "INSERT INTO password_reset (id, user_id, token_hash, created_by, expires_at) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(target)
    .bind(token_hash(&token))
    .bind(me.user_id)
    .bind(expires)
    .execute(&mut *tx)
    .await?;
    audit::write(&mut tx, Some(ws), Some(me.user_id), "password_reset.created", &target.to_string(), json!({})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(json!({ "token": token, "expires_at": expires }))))
}

#[derive(Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct ResetBody {
    pub password: String,
    #[serde(default)]
    pub device: String,
    /// Sign a browser in with a cookie instead of returning the token.
    #[serde(default)]
    pub cookie: bool,
}

fn link_used() -> ApiError {
    ApiError::new(StatusCode::GONE, "link_used", "This link was used or has expired. Ask an admin for a new one.")
}

/// What the reset screen shows before the link is used: whose password it sets.
pub async fn show_reset(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let name: Option<String> = sqlx::query_scalar(
        "SELECT u.name FROM password_reset r JOIN app_user u ON u.id = r.user_id
         WHERE r.token_hash = $1 AND r.used_at IS NULL AND r.expires_at > now()",
    )
    .bind(token_hash(&token))
    .fetch_optional(&state.pool)
    .await?;
    Ok(Json(json!({ "name": name.ok_or_else(link_used)? })))
}

/// Uses a reset link: sets the password, signs out every session, and signs in here.
pub async fn use_reset(
    State(state): State<AppState>,
    Path(token): Path<String>,
    headers: HeaderMap,
    Json(body): Json<ResetBody>,
) -> ApiResult<Response> {
    check_password_rules(&body.password)?;
    let hash = hash_password(body.password).await?;
    let mut tx = state.pool.begin().await?;
    let user_id: Option<Uuid> = sqlx::query_scalar(
        "UPDATE password_reset SET used_at = now()
         WHERE token_hash = $1 AND used_at IS NULL AND expires_at > now() RETURNING user_id",
    )
    .bind(token_hash(&token))
    .fetch_optional(&mut *tx)
    .await?;
    let user_id = user_id.ok_or_else(link_used)?;
    sqlx::query("UPDATE app_user SET password_hash = $2 WHERE id = $1")
        .bind(user_id)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE auth_token SET revoked_at = now() WHERE user_id = $1 AND kind = 'session' AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    audit::write(&mut tx, None, Some(user_id), "password_reset.used", &user_id.to_string(), json!({})).await?;
    let workspaces = workspaces(&mut tx, user_id).await?;
    if workspaces.is_empty() {
        return Err(ApiError::forbidden("This account is deactivated. Ask an admin."));
    }
    let token = new_session(&mut tx, &state, user_id, session_label(&body.device, "reset")).await?;
    let user = user(&mut tx, user_id).await?;
    tx.commit().await?;
    state.hub.recheck(user_id);
    Ok(SignedIn { token: Some(token), user, workspaces }.answer(StatusCode::OK, body.cookie, &headers, &state))
}
