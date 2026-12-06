//! Who is asking: the bearer token's session, and their membership in a workspace.
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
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
}

pub fn bearer(parts: &Parts) -> Option<&str> {
    let value = parts.headers.get(axum::http::header::AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ").or_else(|| value.strip_prefix("bearer "))?;
    Some(token.trim())
}

pub async fn session_for_token(state: &AppState, token: &str) -> ApiResult<Session> {
    let row: Option<(Uuid, Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
        "UPDATE auth_token SET last_used_at = now()
         WHERE token_hash = $1 AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())
         RETURNING id, user_id, kind, scope, workspace_id",
    )
    .bind(token_hash(token))
    .fetch_optional(&state.pool)
    .await?;
    let (token_id, user_id, kind, scope, workspace) = row.ok_or_else(ApiError::unauthorized)?;
    Ok(Session { token_id, user_id, kind, can_write: scope == "write", workspace })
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
        let token = bearer(parts).ok_or_else(ApiError::unauthorized)?;
        let session = session_for_token(state, token).await?;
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
