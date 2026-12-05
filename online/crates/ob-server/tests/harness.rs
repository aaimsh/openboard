//! M0: the Postgres harness and the properties later milestones rely on.
use ob_server::testing::{empty_database, test_database};

#[tokio::test]
async fn migrations_apply_to_an_empty_database() {
    let (pool, _) = empty_database().await;
    ob_server::db::migrate(&pool).await.expect("migrations apply");
    let applied: i64 =
        sqlx::query_scalar("SELECT count(*) FROM _sqlx_migrations WHERE success").fetch_one(&pool).await.unwrap();
    assert_eq!(applied as usize, ob_server::db::MIGRATOR.iter().count());
    // Running again is a no-op.
    ob_server::db::migrate(&pool).await.expect("migrations re-run");
}

#[tokio::test]
async fn arabic_trigrams_are_indexed() {
    let pool = test_database().await;
    // Arabic letters survive trigram extraction on a UTF-8 database.
    // pg_trgm stores multibyte trigrams as hashes, so count them: a non-UTF-8 ctype yields none.
    let count: i32 =
        sqlx::query_scalar("SELECT cardinality(show_trgm('تصميم الصفحة'))").fetch_one(&pool).await.unwrap();
    assert!(count >= 10, "Arabic words gave only {count} trigrams");
    let similar: f32 =
        sqlx::query_scalar("SELECT similarity('الصفحة', 'تصميم الصفحة')").fetch_one(&pool).await.unwrap();
    assert!(similar > 0.3, "similarity of Arabic words was {similar}");
    sqlx::raw_sql(
        "CREATE TABLE t (body text NOT NULL);
         CREATE INDEX t_trgm ON t USING gin (body gin_trgm_ops);
         INSERT INTO t SELECT 'filler ' || g FROM generate_series(1, 2000) g;
         INSERT INTO t VALUES ('تصميم الصفحة الرئيسية'), ('Fix the header');
         ANALYZE t;",
    )
    .execute(&pool)
    .await
    .unwrap();
    let hits: Vec<String> =
        sqlx::query_scalar("SELECT body FROM t WHERE body ILIKE '%الصفحة%'").fetch_all(&pool).await.unwrap();
    assert_eq!(hits, vec!["تصميم الصفحة الرئيسية".to_string()]);
    let mut conn = pool.acquire().await.unwrap();
    sqlx::query("SET enable_seqscan = off").execute(&mut *conn).await.unwrap();
    let plan: Vec<String> = sqlx::query_scalar("EXPLAIN SELECT body FROM t WHERE body ILIKE '%الصفحة%'")
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert!(plan.iter().any(|l| l.contains("t_trgm")), "trigram index not used: {plan:#?}");
}

#[tokio::test]
async fn positions_sort_bytewise() {
    let pool = test_database().await;
    sqlx::raw_sql(r#"CREATE TABLE p (pos text COLLATE "C" NOT NULL)"#).execute(&pool).await.unwrap();
    // Mixed case and digits: a linguistic collation would order these differently.
    let keys = ["a0", "B", "a", "Zz", "a1", "0", "b"];
    for k in keys {
        sqlx::query("INSERT INTO p VALUES ($1)").bind(k).execute(&pool).await.unwrap();
    }
    let sorted: Vec<String> = sqlx::query_scalar("SELECT pos FROM p ORDER BY pos").fetch_all(&pool).await.unwrap();
    let mut expected: Vec<String> = keys.iter().map(|s| s.to_string()).collect();
    expected.sort(); // Rust sorts strings by bytes.
    assert_eq!(sorted, expected);
}

#[tokio::test]
async fn boot_refuses_a_non_utf8_database() {
    let (pool, _) = empty_database().await;
    // The fresh cluster is UTF-8, so the check passes here; a SQL_ASCII database must be refused.
    ob_server::db::check_ctype(&pool).await.unwrap();
    let mut admin = <sqlx::PgConnection as sqlx::Connection>::connect(&ob_server::testing::admin_url()).await.unwrap();
    let name = format!("ob_ascii_{}", uuid::Uuid::new_v4().simple());
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE {name} TEMPLATE template0 ENCODING 'SQL_ASCII' LC_CTYPE 'C' LC_COLLATE 'C'"
    )))
    .execute(&mut admin)
    .await
    .unwrap();
    let url = ob_server::testing::admin_url();
    let url = format!("{}/{name}", url.rsplit_once('/').unwrap().0);
    let ascii = ob_server::db::connect(&url, 1).await.unwrap();
    assert!(matches!(ob_server::db::check_ctype(&ascii).await, Err(ob_server::db::DbSetupError::Ctype(_))));
}
