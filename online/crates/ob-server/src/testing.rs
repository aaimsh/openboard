//! Test helpers: one fresh database per test, cloned from a migrated template.
use std::sync::atomic::{AtomicU64, Ordering};

use sqlx::{Connection, PgConnection, PgPool};

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn admin_url() -> String {
    std::env::var("DATABASE_URL")
        .expect("DATABASE_URL is not set. Run `eval \"$(scripts/pg-dev.sh start)\"` in online/ first.")
}

/// The address of database `db` on the server `DATABASE_URL` names.
pub fn url_for(db: &str) -> String {
    let base = admin_url();
    let (head, _) = base.rsplit_once('/').expect("DATABASE_URL has no database name");
    format!("{head}/{db}")
}

fn template_name() -> String {
    // The template is keyed by the migrations, so a changed migration gets a fresh template.
    let mut hash: u64 = 0xcbf29ce484222325;
    for m in crate::db::MIGRATOR.iter() {
        for b in m.checksum.iter().chain(m.description.as_bytes()) {
            hash = (hash ^ *b as u64).wrapping_mul(0x100000001b3);
        }
    }
    format!("ob_tmpl_{hash:016x}")
}

/// An empty database with no migrations applied.
pub async fn empty_database() -> (PgPool, String) {
    let name = unique_name("ob_empty");
    let mut admin = PgConnection::connect(&admin_url()).await.expect("connect to admin database");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}"))).execute(&mut admin).await.unwrap();
    let pool = crate::db::connect(&url_for(&name), 5).await.unwrap();
    (pool, name)
}

fn unique_name(prefix: &str) -> String {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    format!("{prefix}_{}_{}_{}", std::process::id(), n, uuid::Uuid::new_v4().simple().to_string().get(..8).unwrap())
}

/// A migrated database of its own for one test.
pub async fn test_database() -> PgPool {
    let template = template_name();
    let mut admin = PgConnection::connect(&admin_url()).await.expect("connect to admin database");
    // Serialise template creation and cloning across test processes.
    sqlx::query("SELECT pg_advisory_lock(424242)").execute(&mut admin).await.unwrap();
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = $1)")
        .bind(&template)
        .fetch_one(&mut admin)
        .await
        .unwrap();
    if !exists {
        let building = format!("{template}_build");
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE IF EXISTS {building}")))
            .execute(&mut admin)
            .await
            .unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {building}"))).execute(&mut admin).await.unwrap();
        {
            let pool = crate::db::connect(&url_for(&building), 2).await.unwrap();
            crate::db::migrate(&pool).await.expect("migrations apply");
            pool.close().await;
        }
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!("ALTER DATABASE {building} RENAME TO {template}")))
            .execute(&mut admin)
            .await
            .unwrap();
    }
    let name = unique_name("ob_test");
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name} TEMPLATE {template}")))
        .execute(&mut admin)
        .await
        .unwrap();
    sqlx::query("SELECT pg_advisory_unlock(424242)").execute(&mut admin).await.unwrap();
    crate::db::connect(&url_for(&name), 20).await.unwrap()
}

/// A server on a free local port with its own database.
pub struct TestServer {
    pub base: String,
    pub state: crate::state::AppState,
    pub setup_token: String,
}

pub const SETUP_TOKEN: &str = "test-setup-token";

impl TestServer {
    pub async fn start() -> Self {
        Self::start_with(crate::state::Config::default()).await
    }

    pub async fn start_with(mut config: crate::state::Config) -> Self {
        let pool = test_database().await;
        config.setup_token.get_or_insert_with(|| SETUP_TOKEN.to_string());
        let setup_token = config.setup_token.clone().unwrap();
        let state = crate::state::AppState::new(pool, config);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = crate::http::router(state.clone());
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self { base: format!("http://{addr}"), state, setup_token }
    }

    pub fn pool(&self) -> &PgPool {
        &self.state.pool
    }
}
