//! Which events a person may receive, decided in SQL against their access *now*, at delivery time.
//! The rules match the `scope` comment in migration 0004:
//! - `all`: every active member; for a guest, `member.*` events only about people they can see.
//! - `staff`: owner, admins and members (not guests).
//! - `admins`: owner and admins.
//! - `project`: whoever can see the project now.
//! - `channel`: whoever can see the channel now.
//! - `user`: that person only.
use chrono::{DateTime, Utc};
use ob_shared::wire::EventEnvelope;
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::ApiResult;

/// The most events read in one query; delivery pages through larger gaps.
pub const PAGE: i64 = 500;

type EventRow = (i64, DateTime<Utc>, Option<Uuid>, String, Option<Uuid>, String, serde_json::Value);

/// Events after `after` (at most `limit`) that `user` may receive, in seq order. `in_app` is
/// false for an API token, which gets none of the owner's and admins' own events (invites).
pub async fn visible_events(
    pool: &PgPool,
    ws: Uuid,
    user: Uuid,
    in_app: bool,
    after: i64,
    limit: i64,
) -> ApiResult<Vec<EventEnvelope>> {
    let rows: Vec<EventRow> = sqlx::query_as(
        "WITH me AS (
             SELECT role FROM workspace_member
             WHERE workspace_id = $1 AND user_id = $2 AND deactivated_at IS NULL
         )
         SELECT e.seq, e.at, e.actor_id, e.scope, e.scope_id, e.kind, e.data
         FROM event e CROSS JOIN me
         WHERE e.workspace_id = $1 AND e.seq > $3
           AND CASE e.scope
               WHEN 'all' THEN
                   me.role <> 'guest'
                   OR e.kind NOT LIKE 'member.%'
                   OR (e.data ->> 'user_id')::uuid IN (SELECT ob_visible_people($1, $2))
               WHEN 'staff' THEN me.role <> 'guest'
               WHEN 'admins' THEN me.role IN ('owner', 'admin') AND $5
               WHEN 'project' THEN e.scope_id IN (SELECT project_id FROM ob_visible_projects($1, $2))
               WHEN 'channel' THEN e.scope_id IN (SELECT channel_id FROM ob_visible_channels($1, $2))
               WHEN 'user' THEN e.scope_id = $2
               ELSE false
           END
         ORDER BY e.seq
         LIMIT $4",
    )
    .bind(ws)
    .bind(user)
    .bind(after)
    .bind(limit)
    .bind(in_app)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(seq, at, actor, scope, scope_id, kind, data)| EventEnvelope {
            seq,
            at,
            actor,
            scope,
            scope_id,
            kind,
            data,
        })
        .collect())
}

/// The workspace's head and how far the log has been pruned.
pub async fn log_bounds(pool: &PgPool, ws: Uuid) -> ApiResult<(i64, i64)> {
    Ok(sqlx::query_as("SELECT event_seq, events_pruned_seq FROM workspace WHERE id = $1")
        .bind(ws)
        .fetch_one(pool)
        .await?)
}

/// A cursor the log can continue from: not before what was pruned, not past the head.
pub fn cursor_is_usable(after: i64, head: i64, pruned: i64) -> bool {
    after >= pruned && after <= head
}

/// Deletes events older than `retention`, by seq, so the kept log has no holes. Returns how many
/// were deleted.
pub async fn prune(pool: &PgPool, retention: chrono::Duration) -> ApiResult<u64> {
    let cutoff = Utc::now() - retention;
    let mut tx = pool.begin().await?;
    // The newest seq per workspace whose event is older than the cutoff; everything up to it goes.
    let marks: Vec<(Uuid, i64)> =
        sqlx::query_as("SELECT workspace_id, max(seq) FROM event WHERE at < $1 GROUP BY workspace_id")
            .bind(cutoff)
            .fetch_all(&mut *tx)
            .await?;
    let mut deleted = 0;
    for (ws, through) in marks {
        deleted += sqlx::query("DELETE FROM event WHERE workspace_id = $1 AND seq <= $2")
            .bind(ws)
            .bind(through)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        sqlx::query("UPDATE workspace SET events_pruned_seq = greatest(events_pruned_seq, $2) WHERE id = $1")
            .bind(ws)
            .bind(through)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::cursor_is_usable;

    #[test]
    fn cursors_before_the_pruned_log_or_past_the_head_are_refused() {
        assert!(cursor_is_usable(0, 0, 0));
        assert!(cursor_is_usable(5, 9, 5));
        assert!(!cursor_is_usable(4, 9, 5), "event 5 is gone");
        assert!(!cursor_is_usable(10, 9, 0), "a cursor from another server");
    }
}
