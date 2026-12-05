//! M1.2: what the schema itself enforces.
use ob_server::testing::test_database;
use sqlx::PgPool;
use uuid::Uuid;

async fn exec(pool: &PgPool, sql: &str, ids: &[Uuid]) -> Result<u64, sqlx::Error> {
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql.to_string()));
    for id in ids {
        q = q.bind(*id);
    }
    q.execute(pool).await.map(|r| r.rows_affected())
}

fn is_violation(result: Result<u64, sqlx::Error>, constraint_hint: &str) {
    match result {
        Err(sqlx::Error::Database(e)) => {
            let text = format!("{} {}", e.message(), e.constraint().unwrap_or(""));
            assert!(text.contains(constraint_hint), "expected {constraint_hint}, got: {text}");
        }
        other => panic!("expected a violation of {constraint_hint}, got {other:?}"),
    }
}

async fn user(pool: &PgPool, name: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO app_user (id, email, email_norm, name, password_hash) VALUES ($1, $2, $2, $3, 'x')")
        .bind(id)
        .bind(format!("{name}@example.com"))
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn workspace(pool: &PgPool) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO workspace (id, name, slug) VALUES ($1, 'Team', $2)")
        .bind(id)
        .bind(format!("team-{}", &id.simple().to_string()[..8]))
        .execute(pool)
        .await
        .unwrap();
    id
}

async fn member(pool: &PgPool, ws: Uuid, user: Uuid, role: &str) {
    sqlx::query("INSERT INTO workspace_member (workspace_id, user_id, role) VALUES ($1, $2, $3)")
        .bind(ws)
        .bind(user)
        .bind(role)
        .execute(pool)
        .await
        .unwrap();
}

async fn project(pool: &PgPool, ws: Uuid, key: &str) -> (Uuid, Uuid) {
    let id = Uuid::new_v4();
    let lane = Uuid::new_v4();
    sqlx::query("INSERT INTO project (id, workspace_id, key, name, position) VALUES ($1, $2, $3, $3, $3)")
        .bind(id)
        .bind(ws)
        .bind(key)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO lane (id, project_id, name, status, position) VALUES ($1, $2, 'To Do', 'todo', 'V')")
        .bind(lane)
        .bind(id)
        .execute(pool)
        .await
        .unwrap();
    (id, lane)
}

async fn task(pool: &PgPool, project: Uuid, lane: Uuid, number: i64) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO task (id, project_id, lane_id, number, title, position) VALUES ($1, $2, $3, $4, 'T', 'V')")
        .bind(id)
        .bind(project)
        .bind(lane)
        .bind(number)
        .execute(pool)
        .await
        .map(|_| id)
}

#[tokio::test]
async fn only_one_owner_per_workspace() {
    let pool = test_database().await;
    let ws = workspace(&pool).await;
    let (a, b) = (user(&pool, "a").await, user(&pool, "b").await);
    member(&pool, ws, a, "owner").await;
    is_violation(
        exec(&pool, "INSERT INTO workspace_member (workspace_id, user_id, role) VALUES ($1, $2, 'owner')", &[ws, b])
            .await,
        "workspace_member_one_owner",
    );
    member(&pool, ws, b, "admin").await;
    is_violation(
        exec(&pool, "UPDATE workspace_member SET role = 'owner' WHERE workspace_id = $1 AND user_id = $2", &[ws, b])
            .await,
        "workspace_member_one_owner",
    );
    // Another workspace has its own owner.
    let other = workspace(&pool).await;
    member(&pool, other, b, "owner").await;
}

#[tokio::test]
async fn owner_cannot_be_deactivated() {
    let pool = test_database().await;
    let ws = workspace(&pool).await;
    let a = user(&pool, "a").await;
    member(&pool, ws, a, "owner").await;
    is_violation(
        exec(
            &pool,
            "UPDATE workspace_member SET deactivated_at = now() WHERE workspace_id = $1 AND user_id = $2",
            &[ws, a],
        )
        .await,
        "owner_is_active",
    );
}

#[tokio::test]
async fn second_backlog_lane_is_rejected() {
    let pool = test_database().await;
    let ws = workspace(&pool).await;
    let (p, _) = project(&pool, ws, "WEB").await;
    let sql = |position: &str| {
        format!(
            "INSERT INTO lane (id, project_id, name, status, position) \
             VALUES (gen_random_uuid(), $1, 'Backlog', 'backlog', '{position}')"
        )
    };
    exec(&pool, &sql("1"), &[p]).await.unwrap();
    // A distinct position, so only the one-backlog rule can refuse it.
    is_violation(exec(&pool, &sql("2"), &[p]).await, "lane_one_backlog");
    let (q, _) = project(&pool, ws, "APP").await;
    exec(&pool, &sql("1"), &[q]).await.unwrap();
}

#[tokio::test]
async fn task_cannot_reference_a_lane_of_another_project() {
    let pool = test_database().await;
    let ws = workspace(&pool).await;
    let (p, lane_p) = project(&pool, ws, "WEB").await;
    let (_, lane_q) = project(&pool, ws, "APP").await;
    task(&pool, p, lane_p, 1).await.unwrap();
    let err = task(&pool, p, lane_q, 2).await.unwrap_err();
    assert!(err.to_string().contains("foreign key"), "{err}");
    // Numbers are unique per project.
    let err = task(&pool, p, lane_p, 1).await.unwrap_err();
    assert!(err.to_string().contains("task_project_id_number_key"), "{err}");
    // A lane with tasks cannot be deleted.
    is_violation(exec(&pool, "DELETE FROM lane WHERE id = $1", &[lane_p]).await, "foreign key");
}

#[tokio::test]
async fn label_of_another_project_cannot_be_attached() {
    let pool = test_database().await;
    let ws = workspace(&pool).await;
    let (p, lane_p) = project(&pool, ws, "WEB").await;
    let (q, _) = project(&pool, ws, "APP").await;
    let t = task(&pool, p, lane_p, 1).await.unwrap();
    let (own, foreign) = (Uuid::new_v4(), Uuid::new_v4());
    let sql = "INSERT INTO label (id, project_id, name, position) VALUES ($1, $2, 'Bug', 'V')";
    exec(&pool, sql, &[own, p]).await.unwrap();
    exec(&pool, sql, &[foreign, q]).await.unwrap();
    let attach = "INSERT INTO task_label (project_id, task_id, label_id) VALUES ($1, $2, $3)";
    exec(&pool, attach, &[p, t, own]).await.unwrap();
    is_violation(exec(&pool, attach, &[p, t, foreign]).await, "foreign key");
    is_violation(exec(&pool, attach, &[q, t, foreign]).await, "foreign key");
}

#[tokio::test]
async fn module_delete_clears_task_module_only() {
    let pool = test_database().await;
    let ws = workspace(&pool).await;
    let (p, lane) = project(&pool, ws, "WEB").await;
    let m = Uuid::new_v4();
    exec(&pool, "INSERT INTO module (id, project_id, name, position) VALUES ($1, $2, 'Launch', 'V')", &[m, p])
        .await
        .unwrap();
    let t = task(&pool, p, lane, 1).await.unwrap();
    exec(&pool, "UPDATE task SET module_id = $1 WHERE id = $2", &[m, t]).await.unwrap();
    exec(&pool, "DELETE FROM module WHERE id = $1", &[m]).await.unwrap();
    let (module, project, lane_now): (Option<Uuid>, Uuid, Uuid) =
        sqlx::query_as("SELECT module_id, project_id, lane_id FROM task WHERE id = $1")
            .bind(t)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((module, project, lane_now), (None, p, lane));
}

#[tokio::test]
async fn audit_rows_cannot_be_updated_or_deleted() {
    let pool = test_database().await;
    let ws = workspace(&pool).await;
    exec(&pool, "INSERT INTO audit_log (workspace_id, action) VALUES ($1, 'invite.created')", &[ws]).await.unwrap();
    is_violation(exec(&pool, "UPDATE audit_log SET action = 'x'", &[]).await, "audit rows cannot be changed");
    is_violation(exec(&pool, "DELETE FROM audit_log", &[]).await, "audit rows cannot be changed");
    is_violation(exec(&pool, "TRUNCATE audit_log", &[]).await, "audit rows cannot be changed");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_log").fetch_one(&pool).await.unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn project_keys_are_checked_and_unique_per_workspace() {
    let pool = test_database().await;
    let ws = workspace(&pool).await;
    project(&pool, ws, "WEB").await;
    let sql =
        "INSERT INTO project (id, workspace_id, key, name, position) VALUES (gen_random_uuid(), $1, 'WEB', 'x', 'V')";
    is_violation(exec(&pool, sql, &[ws]).await, "project_workspace_id_key_key");
    for bad in ["web", "2WEB", "TOOLONG", "WE-B"] {
        let sql = format!(
            "INSERT INTO project (id, workspace_id, key, name, position) VALUES (gen_random_uuid(), $1, '{bad}', 'x', 'V')"
        );
        is_violation(exec(&pool, &sql, &[ws]).await, "project_key_check");
    }
    let other = workspace(&pool).await;
    project(&pool, other, "WEB").await;
}
