//! Comments on work items: written by whoever can see the work item (as a project's channel takes
//! messages from whoever can see the project), edited and deleted by their authors, read-only while
//! the work item or its project is archived. Their text is a message's (`ob_shared::chat`):
//! Markdown with mentions of people, work items, pages and files.
//!
//! Comments are not in the snapshot. A work item's are read when its sheet opens; the project's
//! events (`comment.*`) keep them current, and an edit or deletion rewrites the earlier events of
//! its comment, as a message's do, so the old text doesn't stay in the log clients catch up from.
use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use ob_shared::access::Level;
use ob_shared::chat::{Mention, mentioned_people, message_body, plain_text, scan};
use ob_shared::fold::fold;
use ob_shared::records::CommentRecord;
use ob_shared::wire::EventKind;
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::access::{Owner, require};
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};
use crate::service::chat::MENTIONS_SHOWN;
use crate::service::search::contains_pattern;
use crate::state::AppState;

/// The most comments a work item's list returns (the newest).
pub const MAX_COMMENTS: i64 = 500;

#[derive(sqlx::FromRow)]
struct CommentRow {
    id: Uuid,
    task_id: Uuid,
    project_id: Uuid,
    author_id: Uuid,
    body: String,
    created_at: chrono::DateTime<chrono::Utc>,
    edited_at: Option<chrono::DateTime<chrono::Utc>>,
    deleted_at: Option<chrono::DateTime<chrono::Utc>>,
}

const COMMENT: &str =
    "SELECT c.id, c.task_id, c.project_id, c.author_id, c.body, c.created_at, c.edited_at, c.deleted_at FROM comment c";

impl From<CommentRow> for CommentRecord {
    fn from(r: CommentRow) -> Self {
        let mentions = mentioned_people(&r.body);
        CommentRecord {
            id: r.id,
            task_id: r.task_id,
            project_id: r.project_id,
            author_id: r.author_id,
            body: r.body,
            mentions,
            created_at: r.created_at,
            edited_at: r.edited_at,
            deleted_at: r.deleted_at,
        }
    }
}

pub async fn comment(conn: &mut PgConnection, id: Uuid) -> ApiResult<CommentRecord> {
    let row: Option<CommentRow> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{COMMENT} WHERE c.id = $1"))).bind(id).fetch_optional(conn).await?;
    row.map(Into::into).ok_or_else(ApiError::not_found)
}

async fn comments_by_id(conn: &mut PgConnection, ids: &[Uuid]) -> ApiResult<Vec<CommentRecord>> {
    let rows: Vec<CommentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{COMMENT} WHERE c.id = ANY($1)")))
        .bind(ids)
        .fetch_all(conn)
        .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Writing: the person can see the work item, and neither it nor its project is archived.
async fn check_can_write(conn: &mut PgConnection, me: &Member, task: Uuid, project: Uuid) -> ApiResult<()> {
    me.write()?;
    let (task_archived, project_archived): (bool, bool) = sqlx::query_as(
        "SELECT t.archived_at IS NOT NULL, p.archived_at IS NOT NULL FROM task t JOIN project p ON p.id = t.project_id
         WHERE t.id = $1 AND p.id = $2",
    )
    .bind(task)
    .bind(project)
    .fetch_one(&mut *conn)
    .await?;
    if project_archived {
        return Err(ApiError::forbidden("This project is archived: its comments are read-only."));
    }
    if task_archived {
        return Err(ApiError::forbidden("This work item is archived: its comments are read-only."));
    }
    Ok(())
}

fn search_text(body: &str) -> String {
    fold(&plain_text(body))
}

/// A work item's comments, oldest first (the newest [`MAX_COMMENTS`]).
pub async fn list(
    State(state): State<AppState>,
    session: Session,
    Path(task): Path<Uuid>,
) -> ApiResult<Json<Vec<CommentRecord>>> {
    let (me, project) = crate::service::structure::edit_owner(&state, session, Owner::Task, task).await?;
    let mut conn = state.pool.acquire().await?;
    require(&mut conn, &me, project, Level::View).await?;
    let mut rows: Vec<CommentRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{COMMENT} WHERE c.task_id = $1 ORDER BY c.created_at DESC, c.id DESC LIMIT $2"
    )))
    .bind(task)
    .bind(MAX_COMMENTS)
    .fetch_all(&mut *conn)
    .await?;
    rows.reverse();
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}

#[derive(Deserialize)]
pub struct NewComment {
    /// The id for it, which the client shows at once; sending it again doesn't post it twice.
    #[serde(default)]
    pub id: Option<Uuid>,
    pub body: String,
}

pub async fn post(
    State(state): State<AppState>,
    session: Session,
    Path(task): Path<Uuid>,
    Json(body): Json<NewComment>,
) -> ApiResult<(StatusCode, Json<CommentRecord>)> {
    let (me, project) = crate::service::structure::edit_owner(&state, session, Owner::Task, task).await?;
    let mut tx = state.pool.begin().await?;
    require(&mut tx, &me, project, Level::View).await?;
    check_can_write(&mut tx, &me, task, project).await?;
    let text = message_body(&body.body).map_err(|_| match body.body.trim().is_empty() {
        true => ApiError::invalid_field("body", "A comment can't be empty."),
        false => ApiError::invalid_field(
            "body",
            format!("A comment has at most {} characters.", ob_shared::chat::MAX_MESSAGE),
        ),
    })?;
    if let Some(id) = body.id {
        let existing: Option<(Uuid, Uuid)> = sqlx::query_as("SELECT task_id, author_id FROM comment WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        match existing {
            Some((t, by)) if t == task && by == me.user_id => {
                return Ok((StatusCode::OK, Json(comment(&mut tx, id).await?)));
            }
            Some(_) => return Err(ApiError::conflict("id_taken", "That id is already used.")),
            None => {}
        }
    }
    let id = body.id.unwrap_or_else(Uuid::new_v4);
    sqlx::query(
        "INSERT INTO comment (id, workspace_id, project_id, task_id, author_id, body, body_norm)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(me.ws)
    .bind(project)
    .bind(task)
    .bind(me.user_id)
    .bind(&text)
    .bind(search_text(&text))
    .execute(&mut *tx)
    .await?;
    let record = comment(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(project), EventKind::CommentCreated, &record);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(record)))
}

/// The comment, for its author, on a work item they can still see and write on.
async fn own_comment(state: &AppState, session: Session, id: Uuid) -> ApiResult<(Member, CommentRecord)> {
    let row: Option<Uuid> =
        sqlx::query_scalar("SELECT task_id FROM comment WHERE id = $1").bind(id).fetch_optional(&state.pool).await?;
    let task = row.ok_or_else(ApiError::not_found)?;
    let (me, _) = crate::service::structure::edit_owner(state, session, Owner::Task, task).await?;
    let mut conn = state.pool.acquire().await?;
    let record = comment(&mut conn, id).await?;
    require(&mut conn, &me, record.project_id, Level::View).await?;
    if record.author_id != me.user_id {
        return Err(ApiError::forbidden("Only its author can change a comment."));
    }
    check_can_write(&mut conn, &me, record.task_id, record.project_id).await?;
    Ok((me, record))
}

/// The earlier events about a comment carry it as it is now.
async fn rewrite_events(conn: &mut PgConnection, ws: Uuid, record: &CommentRecord) -> ApiResult<()> {
    sqlx::query(
        "UPDATE event SET data = $4
         WHERE workspace_id = $1 AND scope = 'project' AND scope_id = $2 AND data->>'id' = $3
           AND kind IN ('comment.created', 'comment.updated')",
    )
    .bind(ws)
    .bind(record.project_id)
    .bind(record.id.to_string())
    .bind(sqlx::types::Json(record))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct CommentPatch {
    pub body: String,
}

pub async fn edit(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<CommentPatch>,
) -> ApiResult<Json<CommentRecord>> {
    let (me, current) = own_comment(&state, session, id).await?;
    if current.deleted_at.is_some() {
        return Err(ApiError::conflict("deleted", "This comment was deleted."));
    }
    let text = message_body(&body.body)?;
    if text == current.body {
        return Ok(Json(current));
    }
    let mut tx = state.pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE comment SET body = $2, body_norm = $3, edited_at = now() WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(&text)
    .bind(search_text(&text))
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(ApiError::conflict("deleted", "This comment was deleted."));
    }
    let record = comment(&mut tx, id).await?;
    rewrite_events(&mut tx, me.ws, &record).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(record.project_id), EventKind::CommentUpdated, &record);
    events.commit(tx, &state).await?;
    Ok(Json(record))
}

/// The comment keeps its place, author and time, and loses its text.
pub async fn delete(State(state): State<AppState>, session: Session, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let (me, current) = own_comment(&state, session, id).await?;
    if current.deleted_at.is_some() {
        return Ok(StatusCode::NO_CONTENT);
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "UPDATE comment SET body = '', body_norm = '', deleted_at = now() WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let record = comment(&mut tx, id).await?;
    rewrite_events(&mut tx, me.ws, &record).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(Scope::Project(record.project_id), EventKind::CommentDeleted, &record);
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Comments in projects the person can see whose stored text has `pattern`, newest first, that
/// `keep` says mention what is asked about.
async fn mentioning(
    conn: &mut PgConnection,
    me: &Member,
    pattern: String,
    norm: bool,
    keep: impl Fn(&Mention) -> bool,
) -> ApiResult<Vec<CommentRecord>> {
    let column = if norm { "c.body_norm" } else { "c.body" };
    let ids: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT c.id FROM comment c
         WHERE c.workspace_id = $1 AND c.project_id IN (SELECT project_id FROM ob_visible_projects($1, $2))
           AND c.deleted_at IS NULL AND {column} LIKE $3
         ORDER BY c.created_at DESC, c.id DESC
         LIMIT $4"
    )))
    .bind(me.ws)
    .bind(me.user_id)
    .bind(pattern)
    .bind((MENTIONS_SHOWN * 4) as i64)
    .fetch_all(&mut *conn)
    .await?;
    let mut found: HashMap<Uuid, CommentRecord> =
        comments_by_id(conn, &ids).await?.into_iter().map(|c| (c.id, c)).collect();
    Ok(ids
        .iter()
        .filter_map(|id| found.remove(id))
        .filter(|c| scan(&c.body).iter().any(|f| keep(&f.mention)))
        .take(MENTIONS_SHOWN)
        .collect())
}

/// The comments that mention a work item (`@WEB-14`), newest first, on work items the person can
/// see (its "Mentioned in").
pub async fn task_mentions(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<CommentRecord>>> {
    let (me, project) = crate::service::structure::edit_owner(&state, session, Owner::Task, id).await?;
    let mut conn = state.pool.acquire().await?;
    require(&mut conn, &me, project, Level::View).await?;
    let (key, number): (String, i64) =
        sqlx::query_as("SELECT p.key, t.number FROM task t JOIN project p ON p.id = t.project_id WHERE t.id = $1")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
    let pattern = contains_pattern(&fold(&format!("@{key}-{number}")));
    let list = mentioning(
        &mut conn,
        &me,
        pattern,
        true,
        |m| matches!(m, Mention::Task { key: k, number: n } if *k == key && *n == number),
    )
    .await?;
    Ok(Json(list))
}

/// The comments that mention a page, newest first, on work items the person can see.
pub async fn doc_mentions(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<CommentRecord>>> {
    let me = crate::service::docs::member_for_doc(&state, session, id).await?;
    let mut conn = state.pool.acquire().await?;
    crate::service::docs::require_doc(&mut conn, &me, id, Level::View).await?;
    let pattern = contains_pattern(&format!("(doc:{id})"));
    let list =
        mentioning(&mut conn, &me, pattern, false, |m| matches!(m, Mention::Doc { id: d, .. } if *d == id)).await?;
    Ok(Json(list))
}
