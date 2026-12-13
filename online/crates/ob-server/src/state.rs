//! Shared server state.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;

use crate::realtime::hub::Hub;

#[derive(Clone, Debug)]
pub struct Config {
    /// Needed once, to create the owner and the workspace.
    pub setup_token: Option<String>,
    /// Clients older than this get 426 and are told to update.
    pub min_client_version: (u64, u64, u64),
    pub body_limit: usize,
    pub import_body_limit: usize,
    /// The largest file that can be put in the workspace (an image, an attachment).
    pub file_body_limit: usize,
    pub request_timeout: Duration,
    /// How long a WebSocket write may wait before the reader counts as too slow.
    pub ws_send_timeout: Duration,
    /// Frames queued for one connection before it is closed as too slow.
    pub ws_queue: usize,
    pub ws_ping: Duration,
    /// Events older than this are pruned; a cursor before them gets `resync`.
    pub event_retention: chrono::Duration,
    pub session_lifetime: chrono::Duration,
    pub login_failures_allowed: i64,
    pub login_failure_window: chrono::Duration,
    /// The built web app (`index.html` and `assets/`), sent to browsers. None: the API only.
    pub web_dir: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            setup_token: None,
            min_client_version: (0, 1, 0),
            body_limit: 2 * 1024 * 1024,
            import_body_limit: 20 * 1024 * 1024,
            file_body_limit: 25 * 1024 * 1024,
            request_timeout: Duration::from_secs(30),
            ws_send_timeout: Duration::from_secs(10),
            ws_queue: 1024,
            ws_ping: Duration::from_secs(25),
            event_retention: chrono::Duration::days(7),
            session_lifetime: chrono::Duration::days(90),
            login_failures_allowed: 5,
            login_failure_window: chrono::Duration::minutes(15),
            web_dir: None,
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub hub: Hub,
}

impl AppState {
    pub fn new(pool: PgPool, config: Config) -> Self {
        Self { pool, config: Arc::new(config), hub: Hub::default() }
    }
}
