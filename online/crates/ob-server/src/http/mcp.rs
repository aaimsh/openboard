//! `/mcp`: the agent tools over MCP's Streamable HTTP transport, so an agent anywhere can use this
//! server with an API token (`Authorization: Bearer obo_…`), without installing `ob`.
//!
//! Each POST carries one JSON-RPC message. A request is answered with one JSON object, a
//! notification with 202 and nothing; there are no sessions and no streams, so GET and DELETE are
//! 405. The tools are `ob`'s ([`ob_agent`]): they call this server's own API as the token's person,
//! handed to its router in this process, so every access rule (project access, guests, read-only
//! tokens) is the API's own. Requests from other sites' pages are refused by `web::same_origin`,
//! as the spec asks (an `Origin` that isn't this server's).
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ob_agent::mcp::{PROTOCOL_VERSIONS, Step, step, tool_answer};
use ob_agent::{Agent, Api};
use ob_sdk::SdkError;
use ob_shared::rules::tokens::TOKEN_PREFIX;
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::auth::session_for_token;
use crate::state::AppState;

/// The header a client names its protocol version in, after `initialize`.
const VERSION_HEADER: &str = "mcp-protocol-version";

pub async fn post(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    if let Some(asked) = headers.get(VERSION_HEADER).and_then(|v| v.to_str().ok())
        && !PROTOCOL_VERSIONS.contains(&asked.trim())
    {
        let error = json!({ "jsonrpc": "2.0", "error": {
            "code": -32022, "message": "Unsupported protocol version",
            "data": { "supported": PROTOCOL_VERSIONS, "requested": asked } } });
        return answer(StatusCode::BAD_REQUEST, Some(error));
    }
    let Some(token) = bearer(&headers) else {
        return refused(
            "Send an OpenBoard Online API token as `Authorization: Bearer obo_…`. Make one in the app: Account > API Tokens.",
        );
    };
    let session = match session_for_token(&state, token).await {
        Ok(session) if session.is_api() && session.workspace.is_some() => session,
        Ok(_) => return refused("Use an API token (Account > API Tokens), not a sign-in."),
        Err(_) => return refused(ob_agent::TOKEN_ENDED),
    };
    let message: Value = match serde_json::from_slice(&body) {
        Ok(message) => message,
        Err(error) => {
            let error = json!({ "jsonrpc": "2.0", "id": null,
                "error": { "code": -32700, "message": format!("Parse error: {error}") } });
            return answer(StatusCode::BAD_REQUEST, Some(error));
        }
    };
    if !message.is_object() {
        let error = json!({ "jsonrpc": "2.0", "id": null,
            "error": { "code": -32600, "message": "Send one JSON-RPC message per request." } });
        return answer(StatusCode::BAD_REQUEST, Some(error));
    }
    match step(&message, session.can_write) {
        Step::Answer(None) => answer(StatusCode::ACCEPTED, None),
        Step::Answer(Some(reply)) => answer(StatusCode::OK, Some(reply)),
        Step::Call { id, name, args } => {
            let api = Inside { state: state.clone(), token: token.to_string() };
            let mut agent = Agent::with_api(api);
            if let Some(ws) = session.workspace {
                agent = agent.in_workspace(ws);
            }
            let outcome = agent.call(&name, &args).await.map_err(|error| error.to_string());
            answer(StatusCode::OK, Some(tool_answer(id, outcome)))
        }
    }
}

/// GET (a stream of the server's own messages) and DELETE (ending a session): neither is kept.
pub async fn not_allowed() -> Response {
    let mut response = StatusCode::METHOD_NOT_ALLOWED.into_response();
    response.headers_mut().insert(header::ALLOW, HeaderValue::from_static("POST"));
    response
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ").or_else(|| value.strip_prefix("bearer "))?.trim();
    token.starts_with(TOKEN_PREFIX).then_some(token)
}

/// 401, with what to do in the JSON-RPC error and the header clients look for.
fn refused(why: &str) -> Response {
    let error = json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32001, "message": why } });
    let mut response = answer(StatusCode::UNAUTHORIZED, Some(error));
    response
        .headers_mut()
        .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer realm=\"OpenBoard Online\""));
    response
}

fn answer(status: StatusCode, body: Option<Value>) -> Response {
    let mut response = match body {
        Some(body) => (status, axum::Json(body)).into_response(),
        None => status.into_response(),
    };
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// The API, reached without leaving the process: each request goes through the same router,
/// middleware and extractors as one from the network, with the agent's token.
struct Inside {
    state: AppState,
    token: String,
}

impl Api for Inside {
    fn base(&self) -> &str {
        "this server"
    }

    async fn send(&self, method: ob_agent::Method, path: &str, body: Option<Vec<u8>>) -> Result<Value, SdkError> {
        let method = Method::from_bytes(method.as_str().as_bytes()).expect("a method is a method");
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token));
        if body.is_some() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        let request =
            request.body(body.map_or_else(Body::empty, Body::from)).map_err(|e| SdkError::Decode(e.to_string()))?;
        let response = super::router(self.state.clone()).oneshot(request).await.unwrap_or_else(|never| match never {});
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .map_err(|e| SdkError::Network(e.to_string()))?;
        if status.is_success() {
            return Ok(if bytes.is_empty() {
                Value::Null
            } else {
                serde_json::from_slice(&bytes).map_err(|e| SdkError::Decode(e.to_string()))?
            });
        }
        Err(SdkError::from_status(status.as_u16(), &String::from_utf8_lossy(&bytes)))
    }
}
