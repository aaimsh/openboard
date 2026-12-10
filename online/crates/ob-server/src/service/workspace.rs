//! The workspace itself: its record, the snapshot a client starts from, and the audit log.
use axum::Json;
use axum::extract::{Path, Query, State};
use chrono::{DateTime, Utc};
use ob_shared::records::{Snapshot, WorkspaceRecord};
use ob_shared::rules::text::required_text;
use ob_shared::wire::EventKind;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::access::visible_projects;
use crate::audit;
use crate::auth::{Member, Session};
use crate::error::ApiResult;
use crate::events::{Events, Scope};
use crate::repo;
use crate::service::chat::visible_channel_ids;
use crate::state::AppState;

pub async fn get(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
) -> ApiResult<Json<WorkspaceRecord>> {
    Member::load(&state, session, ws).await?;
    let mut conn = state.pool.acquire().await?;
    Ok(Json(repo::workspace(&mut conn, ws).await?))
}

#[derive(Deserialize)]
pub struct WorkspacePatch {
    pub name: Option<String>,
}

pub async fn update(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Json(body): Json<WorkspacePatch>,
) -> ApiResult<Json<WorkspaceRecord>> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?.staff()?;
    let mut tx = state.pool.begin().await?;
    let mut events = Events::new(ws, Some(me.user_id));
    if let Some(name) = body.name {
        let name = required_text(&name, "name")?;
        sqlx::query("UPDATE workspace SET name = $2 WHERE id = $1").bind(ws).bind(&name).execute(&mut *tx).await?;
        audit::write(&mut tx, Some(ws), Some(me.user_id), "workspace.renamed", "", json!({ "name": name })).await?;
    }
    let record = repo::workspace(&mut tx, ws).await?;
    events.push(Scope::All, EventKind::WorkspaceUpdated, &record);
    events.commit(tx, &state).await?;
    Ok(Json(record))
}

/// Everything this person may see, as of `head_seq`, read in one repeatable-read transaction:
/// applying the events after `head_seq` gives the state at any later point.
pub async fn snapshot(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
) -> ApiResult<Json<Snapshot>> {
    let me = Member::load(&state, session, ws).await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
    let head: i64 =
        sqlx::query_scalar("SELECT event_seq FROM workspace WHERE id = $1").bind(ws).fetch_one(&mut *tx).await?;
    let ids: Vec<Uuid> = visible_projects(&mut tx, ws, me.user_id).await?.into_iter().map(|(id, _)| id).collect();
    let mut project_members = repo::project_members(&mut tx, &ids).await?;
    project_members.sort();
    let channels = visible_channel_ids(&mut tx, ws, me.user_id).await?;
    let docs = crate::service::docs::visible_doc_ids(&mut tx, ws, me.user_id).await?;
    let snapshot = Snapshot {
        workspace: repo::workspace(&mut tx, ws).await?,
        head_seq: head,
        me: me.user_id,
        people: repo::people(&mut tx, ws, me.user_id).await?.into_iter().map(|p| (p.id, p)).collect(),
        projects: repo::projects(&mut tx, &ids).await?.into_iter().map(|p| (p.id, p)).collect(),
        project_members,
        lanes: repo::lanes(&mut tx, &ids).await?.into_iter().map(|x| (x.id, x)).collect(),
        labels: repo::labels(&mut tx, &ids).await?.into_iter().map(|x| (x.id, x)).collect(),
        modules: repo::modules(&mut tx, &ids).await?.into_iter().map(|x| (x.id, x)).collect(),
        tasks: repo::tasks_in_projects(&mut tx, &ids).await?.into_iter().map(|x| (x.id, x)).collect(),
        pins: repo::pins(&mut tx, ws, me.user_id, &ids).await?.into_iter().map(|x| (x.id, x)).collect(),
        // The owner's and admins' invites, in the app only (not to an API token).
        invites: if me.role.is_staff() && !me.session.is_api() {
            repo::invites(&mut tx, ws, None).await?.into_iter().map(|x| (x.id, x)).collect()
        } else {
            Default::default()
        },
        channel_members: repo::channel_members(&mut tx, &channels).await?,
        reads: repo::read_states(&mut tx, me.user_id, &channels)
            .await?
            .into_iter()
            .map(|r| (r.channel_id, r))
            .collect(),
        channels: repo::channels(&mut tx, &channels).await?.into_iter().map(|c| (c.id, c)).collect(),
        leases: repo::leases(&mut tx, &docs).await?.into_iter().map(|l| (l.doc_id, l)).collect(),
        docs: repo::docs(&mut tx, &docs).await?.into_iter().map(|d| (d.id, d)).collect(),
    };
    tx.commit().await?;
    Ok(Json(snapshot))
}

#[derive(Deserialize)]
pub struct AuditQuery {
    /// Entries before this id (paging backwards from the newest).
    pub before: Option<i64>,
    pub limit: Option<i64>,
}

/// One row of the audit log: who did what to accounts and access. The web app words it.
#[derive(Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct AuditEntry {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub actor_id: Option<Uuid>,
    pub action: String,
    pub target: String,
    pub data: serde_json::Value,
}

/// The owner's and admins' view of who did what to accounts and access, newest first.
pub async fn audit_log(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Query(q): Query<AuditQuery>,
) -> ApiResult<Json<Vec<AuditEntry>>> {
    let me = Member::load(&state, session, ws).await?;
    me.staff()?;
    type Row = (i64, DateTime<Utc>, Option<Uuid>, String, String, serde_json::Value);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT id, at, actor_id, action, target, data FROM audit_log
         WHERE workspace_id = $1 AND ($2::bigint IS NULL OR id < $2) ORDER BY id DESC LIMIT $3",
    )
    .bind(ws)
    .bind(q.before)
    .bind(q.limit.unwrap_or(100).clamp(1, 500))
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, at, actor_id, action, target, data)| AuditEntry { id, at, actor_id, action, target, data })
            .collect(),
    ))
}
