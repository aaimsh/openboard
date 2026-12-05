//! `ob-server`: reads its settings from the environment, migrates the database and serves.
//!
//! - `DATABASE_URL` (required): Postgres 16 with a C.UTF-8 or other UTF-8 collation.
//! - `OB_BIND` (default `0.0.0.0:8787`).
//! - `OB_SETUP_TOKEN`: needed once, to create the owner and the workspace.
//! - `OB_DB_POOL` (default 20): database connections.
use std::time::Duration;

use ob_server::state::{AppState, Config};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    if let Err(message) = run().await {
        eprintln!("ob-server: {message}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is not set.".to_string())?;
    let bind = std::env::var("OB_BIND").unwrap_or_else(|_| "0.0.0.0:8787".into());
    let pool_size = match std::env::var("OB_DB_POOL") {
        Ok(v) => v.parse().map_err(|_| format!("OB_DB_POOL is not a number: {v}"))?,
        Err(_) => 20,
    };
    let config = Config {
        setup_token: std::env::var("OB_SETUP_TOKEN").ok().filter(|t| !t.trim().is_empty()),
        ..Config::default()
    };
    let pool = ob_server::db::connect(&url, pool_size).await.map_err(|e| e.to_string())?;
    ob_server::db::migrate(&pool).await.map_err(|e| e.to_string())?;
    let state = AppState::new(pool.clone(), config);

    // Events older than the retention go once an hour; a cursor before them gets `resync`.
    let retention = state.config.event_retention;
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(3600));
        loop {
            tick.tick().await;
            match ob_server::realtime::deliver::prune(&pool, retention).await {
                Ok(n) if n > 0 => tracing::info!(pruned = n, "old events pruned"),
                Ok(_) => {}
                Err(e) => tracing::warn!(error = %e.message, "pruning events failed"),
            }
        }
    });

    let listener = tokio::net::TcpListener::bind(&bind).await.map_err(|e| format!("cannot listen on {bind}: {e}"))?;
    tracing::info!(%bind, "serving");
    axum::serve(listener, ob_server::http::router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|e| e.to_string())
}
