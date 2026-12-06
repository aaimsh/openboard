//! API tokens: a person makes them in the app, for their agents, in one workspace. Only the
//! SHA-256 of the secret is kept; the secret is shown once.
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{Duration, Utc};
use ob_shared::model::TokenScope;
use ob_shared::records::{ApiTokenRecord, MadeApiToken};
use ob_shared::rules::tokens::{DEFAULT_TOKEN_DAYS, TOKEN_PREFIX, token_days, token_name};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::audit;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::security::{new_token, token_hash};
use crate::service::common::nullable;
use crate::state::AppState;

type TokenRow =
    (Uuid, String, String, chrono::DateTime<Utc>, Option<chrono::DateTime<Utc>>, Option<chrono::DateTime<Utc>>);

fn record((id, name, scope, created_at, last_used_at, expires_at): TokenRow) -> ApiTokenRecord {
    let scope = TokenScope::parse(&scope).unwrap_or(TokenScope::Read);
    ApiTokenRecord { id, name, scope, created_at, last_used_at, expires_at }
}

/// Tokens are managed from a signed-in app, by an active member of the workspace.
async fn owner_of_tokens(state: &AppState, session: Session, ws: Uuid) -> ApiResult<Member> {
    session.in_app()?;
    Member::load(state, session, ws).await
}

/// The person's tokens in this workspace that aren't revoked, newest first. Expired ones stay
/// listed, so the person sees why an agent stopped.
pub async fn list(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
) -> ApiResult<Json<Vec<ApiTokenRecord>>> {
    let me = owner_of_tokens(&state, session, ws).await?;
    let rows: Vec<TokenRow> = sqlx::query_as(
        "SELECT id, label, scope, created_at, last_used_at, expires_at FROM auth_token
         WHERE user_id = $1 AND workspace_id = $2 AND kind = 'api' AND revoked_at IS NULL
         ORDER BY created_at DESC, id",
    )
    .bind(me.user_id)
    .bind(ws)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows.into_iter().map(record).collect()))
}

#[derive(Deserialize)]
pub struct NewToken {
    pub name: String,
    pub scope: String,
    /// Missing: the default; `null`: never expires.
    #[serde(default, deserialize_with = "nullable")]
    pub expires_in_days: Option<Option<i64>>,
}

pub async fn create(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Json(body): Json<NewToken>,
) -> ApiResult<(StatusCode, Json<MadeApiToken>)> {
    let me = owner_of_tokens(&state, session, ws).await?;
    let name = token_name(&body.name)?;
    let scope = TokenScope::parse(&body.scope)
        .ok_or_else(|| ApiError::invalid_field("scope", "A token reads only (read) or reads and changes (write)."))?;
    let days = token_days(body.expires_in_days.unwrap_or(Some(DEFAULT_TOKEN_DAYS)))?;
    let secret = format!("{TOKEN_PREFIX}{}", new_token());
    let id = Uuid::new_v4();
    let mut tx = state.pool.begin().await?;
    let row: TokenRow = sqlx::query_as(
        "INSERT INTO auth_token (id, user_id, workspace_id, kind, token_hash, label, scope, expires_at)
         VALUES ($1, $2, $3, 'api', $4, $5, $6, $7)
         RETURNING id, label, scope, created_at, last_used_at, expires_at",
    )
    .bind(id)
    .bind(me.user_id)
    .bind(ws)
    .bind(token_hash(&secret))
    .bind(&name)
    .bind(scope.as_str())
    .bind(days.map(|d| Utc::now() + Duration::days(d)))
    .fetch_one(&mut *tx)
    .await?;
    audit::write(
        &mut tx,
        Some(ws),
        Some(me.user_id),
        "api_token.created",
        &id.to_string(),
        json!({ "name": name, "scope": scope.as_str() }),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(MadeApiToken { token: record(row), secret })))
}

/// Revokes one of the person's tokens at once; connections using it end.
pub async fn revoke(
    State(state): State<AppState>,
    session: Session,
    Path((ws, id)): Path<(Uuid, Uuid)>,
) -> ApiResult<StatusCode> {
    let me = owner_of_tokens(&state, session, ws).await?;
    let mut tx = state.pool.begin().await?;
    let revoked: Option<(String, String)> = sqlx::query_as(
        "UPDATE auth_token SET revoked_at = now()
         WHERE id = $1 AND user_id = $2 AND workspace_id = $3 AND kind = 'api' AND revoked_at IS NULL
         RETURNING label, scope",
    )
    .bind(id)
    .bind(me.user_id)
    .bind(ws)
    .fetch_optional(&mut *tx)
    .await?;
    let (name, scope) = revoked.ok_or_else(ApiError::not_found)?;
    audit::write(
        &mut tx,
        Some(ws),
        Some(me.user_id),
        "api_token.revoked",
        &id.to_string(),
        json!({ "name": name, "scope": scope }),
    )
    .await?;
    tx.commit().await?;
    state.hub.recheck(me.user_id);
    Ok(StatusCode::NO_CONTENT)
}
