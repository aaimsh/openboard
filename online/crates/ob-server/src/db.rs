//! Connection pool, migrations and the boot checks.
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

#[derive(Debug, thiserror::Error)]
pub enum DbSetupError {
    #[error("database: {0}")]
    Sql(#[from] sqlx::Error),
    #[error("migrations: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error(
        "the database's character type is '{0}', which drops Arabic letters from search; create it with a UTF-8 locale such as C.UTF-8"
    )]
    Ctype(String),
}

pub async fn connect(url: &str, max: u32) -> Result<PgPool, DbSetupError> {
    Ok(PgPoolOptions::new().max_connections(max).connect(url).await?)
}

/// Refuses a database whose ctype is not UTF-8, because trigrams would then drop Arabic letters.
pub async fn check_ctype(pool: &PgPool) -> Result<(), DbSetupError> {
    let ctype: String = sqlx::query_scalar("SELECT datctype FROM pg_database WHERE datname = current_database()")
        .fetch_one(pool)
        .await?;
    let lower = ctype.to_ascii_lowercase();
    if lower.contains("utf-8") || lower.contains("utf8") { Ok(()) } else { Err(DbSetupError::Ctype(ctype)) }
}

pub async fn migrate(pool: &PgPool) -> Result<(), DbSetupError> {
    check_ctype(pool).await?;
    MIGRATOR.run(pool).await?;
    Ok(())
}
