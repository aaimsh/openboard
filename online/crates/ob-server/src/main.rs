//! `ob-server`: reads its settings from the environment, migrates the database and serves.
//!
//! - `DATABASE_URL` (required): Postgres 16 with a C.UTF-8 or other UTF-8 collation.
//! - `OB_BIND` (default `0.0.0.0:8787`).
//! - `OB_SETUP_TOKEN`: needed once, to create the owner and the workspace. Without it, a server
//!   that isn't set up makes one and prints it in its log.
//! - `OB_DB_POOL` (default 20): database connections.
//! - `OB_WEB_DIR`: the built web app (`index.html` and `assets/`), sent to browsers. Without it the
//!   server answers the API only (`ob` and the SDK need nothing else).
//! - `OB_FILE_LIMIT_MB` (default 25): the largest file people can put in text (an image or an
//!   attachment), in megabytes.
//! - `RUST_LOG` (default `info`) and `NO_COLOR`: the log, which has colors only on a terminal.
//!
//! `ob-server check` asks the server at `OB_BIND` whether it is ready (for Docker's health
//! check): exit code 0 when it is.
use std::future::IntoFuture;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::time::Duration;

use ob_server::state::{AppState, Config};

const DEFAULT_BIND: &str = "0.0.0.0:8787";

#[tokio::main]
async fn main() {
    if std::env::args().nth(1).as_deref() == Some("check") {
        let bind = std::env::var("OB_BIND").unwrap_or_else(|_| DEFAULT_BIND.into());
        std::process::exit(if ob_server::health::ready(&bind, Duration::from_secs(5)) { 0 } else { 1 });
    }
    // Colors only on a terminal (and not with NO_COLOR): Docker and log files get plain text.
    let colors = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_ansi(colors)
        .init();
    if let Err(message) = run().await {
        eprintln!("ob-server: {message}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), String> {
    let url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is not set.".to_string())?;
    let web_dir = web_dir()?;
    let bind = std::env::var("OB_BIND").unwrap_or_else(|_| DEFAULT_BIND.into());
    let pool_size = match std::env::var("OB_DB_POOL") {
        Ok(v) => v.parse().map_err(|_| format!("OB_DB_POOL is not a number: {v}"))?,
        Err(_) => 20,
    };
    let pool = ob_server::db::connect(&url, pool_size).await.map_err(|e| e.to_string())?;
    ob_server::db::migrate(&pool).await.map_err(|e| e.to_string())?;
    let configured = std::env::var("OB_SETUP_TOKEN").ok().filter(|t| !t.trim().is_empty());
    let set_up: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM workspace)")
        .fetch_one(&pool)
        .await
        .map_err(|e| e.to_string())?;
    let setup_token = match (set_up, configured) {
        (true, configured) => configured,
        (false, Some(configured)) => {
            tracing::info!(
                "not set up yet: open OpenBoard Online in a browser and give the setup token in OB_SETUP_TOKEN"
            );
            Some(configured)
        }
        (false, None) => {
            let token = ob_server::security::new_token();
            tracing::info!(
                "not set up yet: open OpenBoard Online in a browser and give this setup token: {token} (a new one at each start until set up)"
            );
            Some(token)
        }
    };
    let file_body_limit = match std::env::var("OB_FILE_LIMIT_MB") {
        Ok(v) => {
            v.trim()
                .parse::<usize>()
                .ok()
                .filter(|mb| (1..=1024).contains(mb))
                .ok_or_else(|| format!("OB_FILE_LIMIT_MB is not a number from 1 to 1024: {v}"))?
                * 1024
                * 1024
        }
        Err(_) => Config::default().file_body_limit,
    };
    let config = Config { setup_token, web_dir, file_body_limit, ..Config::default() };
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
    let (stop, stopping) = tokio::sync::oneshot::channel::<()>();
    let mut serving = tokio::spawn(
        axum::serve(listener, ob_server::http::router(state))
            .with_graceful_shutdown(async {
                let _ = stopping.await;
            })
            .into_future(),
    );
    tokio::select! {
        ended = &mut serving => return ended.map_err(|e| e.to_string())?.map_err(|e| e.to_string()),
        _ = stopped() => {}
    }
    // Requests under way finish; live connections (which never do) get a few seconds.
    let _ = stop.send(());
    if tokio::time::timeout(Duration::from_secs(5), serving).await.is_err() {
        tracing::info!("live connections still open; closing them");
    }
    tracing::info!("stopped");
    Ok(())
}

/// `OB_WEB_DIR`, which must hold the web app.
fn web_dir() -> Result<Option<PathBuf>, String> {
    let Some(dir) = std::env::var_os("OB_WEB_DIR").filter(|d| !d.is_empty()).map(PathBuf::from) else {
        tracing::info!("no OB_WEB_DIR: serving the API only");
        return Ok(None);
    };
    if !dir.join("index.html").is_file() {
        return Err(format!("OB_WEB_DIR has no index.html: {}", dir.display()));
    }
    tracing::info!(dir = %dir.display(), "serving the web app");
    Ok(Some(dir))
}

/// Ctrl-C, or SIGTERM (how Docker and service managers stop a program).
async fn stopped() {
    #[cfg(unix)]
    {
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM can be watched");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
