//! The HTTP API under `/api/v1`, the agent tools over MCP at `/mcp`, and the web app's files for
//! everything else.
pub mod mcp;
pub mod web;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use tower_http::timeout::TimeoutLayer;

use crate::error::ApiError;
use crate::service::{auth, invites, members};
use crate::state::AppState;

pub const CLIENT_HEADER: &str = "x-ob-client";
pub const SEQ_HEADER: &str = "x-ob-seq";

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/meta", get(auth::meta))
        .route("/setup", post(auth::setup))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(auth::logout))
        .route("/me", get(auth::me).patch(auth::update_me))
        .route("/me/password", post(auth::change_password))
        .route("/me/sessions", get(auth::sessions))
        .route("/me/sessions/{id}", delete(auth::delete_session))
        .route("/invites/{token}", get(invites::show))
        .route("/invites/{token}/accept", post(invites::accept))
        .route("/password-resets/{token}", get(auth::show_reset).post(auth::use_reset))
        .route("/workspaces/{ws}/members", get(members::list))
        .route("/workspaces/{ws}/members/{user}", patch(members::set_role))
        .route("/workspaces/{ws}/members/{user}/deactivate", post(members::deactivate))
        .route("/workspaces/{ws}/members/{user}/reactivate", post(members::reactivate))
        .route("/workspaces/{ws}/members/{user}/password-reset", post(auth::create_reset))
        .route("/workspaces/{ws}/transfer-ownership", post(members::transfer_ownership))
        .route("/workspaces/{ws}/invites", get(invites::list).post(invites::create))
        .route("/workspaces/{ws}/invites/{id}", delete(invites::revoke))
        // Files put in the workspace, and export files, are larger than other requests.
        .route(
            "/workspaces/{ws}/files",
            axum::routing::post(crate::service::files::upload)
                .layer(DefaultBodyLimit::max(state.config.file_body_limit)),
        )
        .route(
            "/workspaces/{ws}/import",
            post(crate::service::import::run).layer(DefaultBodyLimit::max(state.config.import_body_limit)),
        );
    let api = crate::service::routes(api);

    Router::new()
        .nest("/api/v1", api)
        .route("/healthz", get(|| async { "ok" }))
        .route("/readyz", get(readyz))
        .route("/mcp", post(mcp::post).get(mcp::not_allowed).delete(mcp::not_allowed))
        .fallback(web::fallback)
        .layer(middleware::from_fn_with_state(state.clone(), client_version))
        .layer(middleware::from_fn(web::same_origin))
        .layer(middleware::from_fn(committed_seq))
        .layer(DefaultBodyLimit::max(state.config.body_limit))
        .layer(TimeoutLayer::with_status_code(StatusCode::REQUEST_TIMEOUT, state.config.request_timeout))
        .layer(middleware::from_fn(web::security_headers))
        .with_state(state)
}

async fn readyz(State(state): State<AppState>) -> Response {
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => "ok".into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "database unreachable").into_response(),
    }
}

/// A change's answer carries the seq of the last event it wrote, so the client can keep showing
/// its change until that event has reached it.
async fn committed_seq(request: Request, next: Next) -> Response {
    use crate::events::COMMITTED;
    COMMITTED
        .scope(std::cell::Cell::new(None), async move {
            let mut response = next.run(request).await;
            if let Some(seq) = COMMITTED.with(|c| c.get()) {
                response.headers_mut().insert(SEQ_HEADER, seq.into());
            }
            response
        })
        .await
}

/// Clients send `X-OB-Client: <version>`; one older than the server supports gets 426.
async fn client_version(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if let Some(value) = request.headers().get(CLIENT_HEADER).and_then(|v| v.to_str().ok()) {
        let version = parse_version(value);
        if version.is_none_or(|v| v < state.config.min_client_version) {
            let (a, b, c) = state.config.min_client_version;
            return ApiError::new(
                StatusCode::UPGRADE_REQUIRED,
                "client_too_old",
                format!("This server needs OpenBoard Online {a}.{b}.{c} or newer. Update the app."),
            )
            .into_response();
        }
    }
    next.run(request).await
}

pub fn parse_version(value: &str) -> Option<(u64, u64, u64)> {
    let core = value.trim().split(['-', '+', ' ']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((parts.next()??, parts.next().flatten().unwrap_or(0), parts.next().flatten().unwrap_or(0)))
}
