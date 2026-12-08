//! Who is asking: the session of the bearer token, or of a browser's sign-in cookie, and their
//! membership in a workspace.
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, header};
use ob_shared::model::WorkspaceRole;
use uuid::Uuid;

use crate::error::{ApiError, ApiResult};
use crate::security::token_hash;
use crate::state::AppState;

#[derive(Clone, Debug)]
pub struct Session {
    pub token_id: Uuid,
    pub user_id: Uuid,
    pub kind: String,
    /// `read` tokens cannot change anything.
    pub can_write: bool,
    /// API tokens belong to one workspace.
    pub workspace: Option<Uuid>,
    /// Signed in by a browser's cookie rather than a bearer token.
    pub cookie: bool,
}

pub fn bearer(parts: &Parts) -> Option<&str> {
    let value = parts.headers.get(axum::http::header::AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ").or_else(|| value.strip_prefix("bearer "))?;
    Some(token.trim())
}

/// The browser's sign-in cookie. Over https it is `__Host-ob_session`: the browser keeps it only
/// if it is Secure, set by this host for every path, so no other site on the domain can plant
/// one. Over plain http (a laptop, a LAN) it is `ob_session`.
pub const COOKIE: &str = "ob_session";
pub const SECURE_COOKIE: &str = "__Host-ob_session";

/// Whether the browser reached the server over https, as the proxy in front (Caddy) says in
/// `X-Forwarded-Proto`. A client that claims it falsely only gets a cookie its browser won't send
/// back over http.
pub fn over_https(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("https"))
}

fn cookie_name(headers: &HeaderMap) -> &'static str {
    if over_https(headers) { SECURE_COOKIE } else { COOKIE }
}

/// The sign-in cookie's value. Over https only the `__Host-` cookie counts.
pub fn session_cookie(headers: &HeaderMap) -> Option<&str> {
    let name = cookie_name(headers);
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|pair| pair.trim().split_once('=').filter(|(k, _)| k.trim() == name).map(|(_, v)| v.trim()))
        .filter(|v| !v.is_empty())
}

/// `Set-Cookie` for a browser that signed in: scripts can't read it (HttpOnly), other sites'
/// pages don't send it (SameSite=Strict), and it lasts as long as the session.
pub fn sign_in_cookie(headers: &HeaderMap, token: &str, lifetime: chrono::Duration) -> HeaderValue {
    cookie_header(headers, token, lifetime.num_seconds())
}

/// `Set-Cookie` that removes the sign-in cookie.
pub fn signed_out_cookie(headers: &HeaderMap) -> HeaderValue {
    cookie_header(headers, "", 0)
}

fn cookie_header(headers: &HeaderMap, value: &str, max_age: i64) -> HeaderValue {
    let secure = if over_https(headers) { "; Secure" } else { "" };
    let name = cookie_name(headers);
    HeaderValue::from_str(&format!("{name}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Strict{secure}"))
        .expect("tokens are URL-safe text")
}

pub async fn session_for_token(state: &AppState, token: &str) -> ApiResult<Session> {
    find_session(state, token, None).await
}

/// The live token with this secret, of `kind` when given.
async fn find_session(state: &AppState, token: &str, kind: Option<&str>) -> ApiResult<Session> {
    let row: Option<(Uuid, Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
        "UPDATE auth_token SET last_used_at = now()
         WHERE token_hash = $1 AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())
           AND ($2::text IS NULL OR kind = $2)
         RETURNING id, user_id, kind, scope, workspace_id",
    )
    .bind(token_hash(token))
    .bind(kind)
    .fetch_optional(&state.pool)
    .await?;
    let (token_id, user_id, kind, scope, workspace) = row.ok_or_else(ApiError::unauthorized)?;
    Ok(Session { token_id, user_id, kind, can_write: scope == "write", workspace, cookie: false })
}

impl Session {
    /// An API token rather than a signed-in app.
    pub fn is_api(&self) -> bool {
        self.kind == "api"
    }

    /// What only a signed-in app may do: manage credentials, and what needs the owner or an
    /// admin. API tokens are for agents working on the work, not on people and access.
    pub fn in_app(&self) -> ApiResult<&Self> {
        if self.is_api() { Err(ApiError::forbidden("API tokens can't do this. Use the app.")) } else { Ok(self) }
    }
}

/// Whether a request changes something. Reading is GET and HEAD; logging out ends the token
/// itself, which a read-only token may do.
fn changes(parts: &Parts) -> bool {
    use axum::http::Method;
    // Inside the nested `/api/v1` router the URI has lost its prefix; the original keeps it.
    let path = parts.extensions.get::<axum::extract::OriginalUri>().map_or(parts.uri.path(), |u| u.path());
    !(parts.method == Method::GET || parts.method == Method::HEAD || path == "/api/v1/auth/logout")
}

impl FromRequestParts<AppState> for Session {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        // A bearer token comes first; a wrong one is not saved by a cookie. A cookie carries a
        // sign-in session only, never an agent's API token.
        let session = match bearer(parts) {
            Some(token) => session_for_token(state, token).await?,
            None => {
                let token = session_cookie(&parts.headers).ok_or_else(ApiError::unauthorized)?;
                Session { cookie: true, ..find_session(state, token, Some("session")).await? }
            }
        };
        // One rule for every route: a read-only token reads.
        if !session.can_write && changes(parts) {
            return Err(ApiError::forbidden("This token can only read."));
        }
        Ok(session)
    }
}

/// An active member of a workspace, acting through a session.
#[derive(Clone, Debug)]
pub struct Member {
    pub session: Session,
    pub ws: Uuid,
    pub user_id: Uuid,
    pub role: WorkspaceRole,
}

impl Member {
    pub async fn load(state: &AppState, session: Session, ws: Uuid) -> ApiResult<Self> {
        if session.workspace.is_some_and(|own| own != ws) {
            return Err(ApiError::not_found());
        }
        let role: Option<String> = sqlx::query_scalar(
            "SELECT role FROM workspace_member WHERE workspace_id = $1 AND user_id = $2 AND deactivated_at IS NULL",
        )
        .bind(ws)
        .bind(session.user_id)
        .fetch_optional(&state.pool)
        .await?;
        let role = role.and_then(|r| WorkspaceRole::parse(&r)).ok_or_else(ApiError::not_found)?;
        Ok(Self { user_id: session.user_id, session, ws, role })
    }

    pub fn write(&self) -> ApiResult<&Self> {
        if self.session.can_write { Ok(self) } else { Err(ApiError::forbidden("This token can only read.")) }
    }

    /// The owner and admins, in the app: what needs them stays out of API tokens' reach.
    pub fn staff(&self) -> ApiResult<&Self> {
        if !self.role.is_staff() {
            return Err(ApiError::forbidden("Only the owner and admins can do this."));
        }
        self.session.in_app()?;
        Ok(self)
    }

    pub fn not_guest(&self) -> ApiResult<&Self> {
        if self.role == WorkspaceRole::Guest { Err(ApiError::forbidden("Guests can't do this.")) } else { Ok(self) }
    }
}
