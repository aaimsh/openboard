//! The web app's files, from `Config::web_dir` (`OB_WEB_DIR`), and what browsers are told about
//! every answer.
//!
//! - `assets/` holds files whose names carry a hash of their content, so browsers keep them for
//!   good and never ask again.
//! - Everything else, `index.html` above all, is checked each time (a quick "not modified" when
//!   it is the same), so a new version reaches people when they reload.
//! - Any other page path, such as `/w/team/projects/…` or `/invite/<token>`, gets `index.html`:
//!   the app finds its page from the address. A path that names a file (it has a dot) and isn't
//!   there is missing, so a script or icon is never answered with a page.
//! - `.br` and `.gz` copies made at build time go to browsers that take them.
//! - Hidden files (`.env`, `.git/`) are never sent, should the folder be the wrong one.
//! - Under `/api`, unknown paths stay JSON 404s, and only GET and HEAD reach the files.
use std::path::Path;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tower::ServiceExt;
use tower_http::services::{ServeDir, ServeFile};

use crate::error::ApiError;
use crate::state::AppState;

/// What pages may do: run only their own scripts, talk only to this server (the live connection
/// included), load nothing from elsewhere, and never sit inside another site's frame. Styles may
/// be inline: the editor and the app's animations set them from scripts.
pub const CONTENT_SECURITY_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
     img-src 'self' data: blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; \
     form-action 'self'";

const FOREVER: &str = "public, max-age=31536000, immutable";
const CHECK_EACH_TIME: &str = "no-cache";

pub fn is_api(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

/// Whatever no route took: a page or file of the web app, or a JSON 404.
pub async fn fallback(State(state): State<AppState>, request: Request) -> Response {
    let path = request.uri().path();
    if is_api(path) || !matches!(*request.method(), Method::GET | Method::HEAD) {
        return ApiError::not_found().into_response();
    }
    let Some(dir) = state.config.web_dir.as_deref() else { return no_web_app() };
    if path.split('/').any(hidden) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if path.starts_with("/assets/") {
        let mut response = files(dir).oneshot(request).await.into_response();
        let found = response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED;
        let cache = if found { FOREVER } else { CHECK_EACH_TIME };
        response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
        return response;
    }
    let names_a_file = path.rsplit('/').next().is_some_and(|last| last.contains('.'));
    let mut response = if names_a_file {
        files(dir).oneshot(request).await.into_response()
    } else {
        let app = ServeFile::new(dir.join("index.html")).precompressed_br().precompressed_gzip();
        files(dir).fallback(app).oneshot(request).await.into_response()
    };
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(CHECK_EACH_TIME));
    response
}

/// A path segment for a hidden file, as typed or percent-encoded.
fn hidden(segment: &str) -> bool {
    segment.starts_with('.') || segment.get(..3).is_some_and(|start| start.eq_ignore_ascii_case("%2e"))
}

fn files(dir: &Path) -> ServeDir {
    ServeDir::new(dir).precompressed_br().precompressed_gzip().redirect_to_trailing_slash(false)
}

fn no_web_app() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        "OpenBoard Online is running, but this server has no web app: its admin sets OB_WEB_DIR to the \
         web app's folder.\n",
    )
        .into_response()
}

/// Headers on every answer: the page rules above; no guessing of file types; addresses (an invite
/// link holds a secret) not sent on to other sites; other sites' pages can neither frame these
/// pages, keep a handle on their window, nor load these files. API answers are never stored by
/// the browser. Over https, browsers are told to keep to https here.
pub async fn security_headers(request: Request, next: Next) -> Response {
    let api = is_api(request.uri().path());
    let https = crate::auth::over_https(request.headers());
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    set(headers, header::CONTENT_SECURITY_POLICY, CONTENT_SECURITY_POLICY);
    set(headers, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(headers, header::X_FRAME_OPTIONS, "DENY");
    set(headers, header::REFERRER_POLICY, "same-origin");
    set(headers, HeaderName::from_static("cross-origin-opener-policy"), "same-origin");
    set(headers, HeaderName::from_static("cross-origin-resource-policy"), "same-origin");
    if api {
        set(headers, header::CACHE_CONTROL, "no-store");
    }
    if https {
        set(headers, header::STRICT_TRANSPORT_SECURITY, "max-age=31536000");
    }
    response
}

fn set(headers: &mut HeaderMap, name: HeaderName, value: &'static str) {
    headers.entry(name).or_insert(HeaderValue::from_static(value));
}

/// Refuses changes, and live connections, that a page of another site started: the browser sends
/// the sign-in cookie with them, so they would act as the person. Modern browsers say where a
/// request comes from in `Sec-Fetch-Site`; older ones send `Origin`, which must be this server.
/// Programs (`ob`, the SDK) send neither and pass. The same rule as Go's CrossOriginProtection.
pub async fn same_origin(request: Request, next: Next) -> Response {
    if from_another_site(&request) {
        return ApiError::new(StatusCode::FORBIDDEN, "cross_site", "This request came from another site.")
            .into_response();
    }
    next.run(request).await
}

fn from_another_site(request: &Request) -> bool {
    let headers = request.headers();
    let live =
        headers.get(header::UPGRADE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    if !live && matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        return false;
    }
    match headers.get("sec-fetch-site").map(HeaderValue::as_bytes) {
        Some(b"same-origin" | b"none") => return false,
        Some(_) => return true,
        None => {}
    }
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else { return false };
    let host = request.uri().authority().map(|a| a.as_str()).or_else(|| headers.get(header::HOST)?.to_str().ok());
    let origin_host = origin.split_once("://").map(|(_, rest)| rest);
    !matches!((origin_host, host), (Some(o), Some(h)) if o.eq_ignore_ascii_case(h))
}
