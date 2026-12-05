//! The append-only audit log.
use uuid::Uuid;

pub async fn write(
    conn: &mut sqlx::PgConnection,
    ws: Option<Uuid>,
    actor: Option<Uuid>,
    action: &str,
    target: &str,
    data: serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO audit_log (workspace_id, actor_id, action, target, data) VALUES ($1, $2, $3, $4, $5)")
        .bind(ws)
        .bind(actor)
        .bind(action)
        .bind(target)
        .bind(data)
        .execute(conn)
        .await?;
    Ok(())
}
