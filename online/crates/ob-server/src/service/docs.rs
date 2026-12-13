//! Docs: pages in the workspace or in a project, nested, with autosaved text, one editor at a
//! time, and revisions.
//!
//! Who sees and edits a page is `ob_visible_docs` and `ob_doc_level`, the SQL twin of
//! `ob_shared::access::doc_level`. Hidden answers 404; visible but read-only answers 403.
//!
//! Lock order: the workspace's page tree (creating, moving, archiving, restoring, deleting), the
//! page row, then the event counter.
use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use ob_shared::access::{Level, can_create_workspace_doc};
use ob_shared::chat::{Mention, plain_text, scan};
use ob_shared::docs::{LEASE_SECONDS, UNTITLED, doc_content, doc_title, folds_into, lease_until, would_cycle};
use ob_shared::fold::fold;
use ob_shared::position::place;
use ob_shared::records::{Deleted, DocLease, DocRecord, MessageRecord, RevisionNote, RevisionRecord};
use ob_shared::wire::EventKind;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::access::require;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};
use crate::realtime::hub::LiveNote;
use crate::repo;
use crate::service::chat::MENTIONS_SHOWN;
use crate::state::AppState;

// --- Access ---

fn parse_level(level: &str) -> Level {
    match level {
        "manage" => Level::Manage,
        "edit" => Level::Edit,
        "view" => Level::View,
        _ => Level::None,
    }
}

/// The pages a person can see.
pub async fn visible_doc_ids(conn: &mut PgConnection, ws: Uuid, user: Uuid) -> ApiResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar("SELECT doc_id FROM ob_visible_docs($1, $2)").bind(ws).bind(user).fetch_all(conn).await?)
}

/// What the person may do with a page now, and what they could do with it if it weren't archived
/// (for restoring it). `None` for a hidden or missing page.
async fn levels(conn: &mut PgConnection, ws: Uuid, user: Uuid, doc: Uuid) -> ApiResult<(Level, Level)> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT ob_doc_level(m.role, m.deactivated_at IS NOT NULL, d.project_id IS NOT NULL, coalesce(vp.level, 'none'),
                             coalesce(p.archived_at IS NOT NULL, false), d.archived_at IS NOT NULL),
                ob_doc_level(m.role, m.deactivated_at IS NOT NULL, d.project_id IS NOT NULL, coalesce(vp.level, 'none'),
                             coalesce(p.archived_at IS NOT NULL, false), false)
         FROM doc d
         JOIN workspace_member m ON m.workspace_id = d.workspace_id AND m.user_id = $2
         LEFT JOIN project p ON p.id = d.project_id
         LEFT JOIN ob_visible_projects($1, $2) vp ON vp.project_id = d.project_id
         WHERE d.id = $3 AND d.workspace_id = $1",
    )
    .bind(ws)
    .bind(user)
    .bind(doc)
    .fetch_optional(conn)
    .await?;
    Ok(row.map(|(now, live)| (parse_level(&now), parse_level(&live))).unwrap_or((Level::None, Level::None)))
}

/// What the person may do with the page now.
pub async fn level(conn: &mut PgConnection, ws: Uuid, user: Uuid, doc: Uuid) -> ApiResult<Level> {
    Ok(levels(conn, ws, user, doc).await?.0)
}

/// Needs at least `need` on the page. Hidden or missing is 404; too little is 403, saying why.
pub(crate) async fn require_doc(conn: &mut PgConnection, me: &Member, id: Uuid, need: Level) -> ApiResult<DocRecord> {
    let (level, live) = levels(conn, me.ws, me.user_id, id).await?;
    if level == Level::None {
        return Err(ApiError::not_found());
    }
    let doc = repo::doc(conn, id).await?;
    if level < need {
        let archived_project = match doc.project_id {
            Some(project) => {
                sqlx::query_scalar::<_, bool>("SELECT archived_at IS NOT NULL FROM project WHERE id = $1")
                    .bind(project)
                    .fetch_one(&mut *conn)
                    .await?
            }
            None => false,
        };
        return Err(ApiError::forbidden(if archived_project {
            "This project is archived, so its pages are read-only."
        } else if doc.archived_at.is_some() && live >= need {
            "This page is archived. Restore it to change it."
        } else {
            "You can read this page but not change it."
        }));
    }
    if need > Level::View {
        me.write()?;
    }
    Ok(doc)
}

/// The member acting on a page, through the page's workspace.
pub(crate) async fn member_for_doc(state: &AppState, session: Session, doc: Uuid) -> ApiResult<Member> {
    let ws: Option<Uuid> =
        sqlx::query_scalar("SELECT workspace_id FROM doc WHERE id = $1").bind(doc).fetch_optional(&state.pool).await?;
    Member::load(state, session, ws.ok_or_else(ApiError::not_found)?).await
}

/// Workspace pages are for the owner, admins and members; a project's pages for whoever sees it.
fn scope(doc: &DocRecord) -> Scope {
    match doc.project_id {
        Some(project) => Scope::Project(project),
        None => Scope::Staff,
    }
}

/// Serialises changes to the shape of a workspace's page tree.
async fn lock_tree(conn: &mut PgConnection, ws: Uuid) -> ApiResult<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 12))").bind(ws).execute(conn).await?;
    Ok(())
}

/// The folded title and text, as people read them (mentions by their names).
fn search_text(title: &str, content: &str) -> String {
    fold(&format!("{title}\n{}", plain_text(content)))
}

/// The live pages directly under `parent` in a place, in order, without `except`.
async fn siblings(
    conn: &mut PgConnection,
    ws: Uuid,
    project: Option<Uuid>,
    parent: Option<Uuid>,
    except: Option<Uuid>,
) -> ApiResult<Vec<(Uuid, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, position FROM doc
         WHERE workspace_id = $1 AND project_id IS NOT DISTINCT FROM $2 AND parent_id IS NOT DISTINCT FROM $3
           AND archived_at IS NULL AND id IS DISTINCT FROM $4
         ORDER BY position, id",
    )
    .bind(ws)
    .bind(project)
    .bind(parent)
    .bind(except)
    .fetch_all(conn)
    .await?)
}

fn position_among(list: &[(Uuid, String)], after: Option<Uuid>, before: Option<Uuid>) -> ApiResult<String> {
    let list: Vec<(Uuid, &str)> = list.iter().map(|(id, p)| (*id, p.as_str())).collect();
    Ok(place(&list, after, before, false)?)
}

/// A parent for a page of `project`: a page there the person can edit (so not archived).
async fn check_parent(conn: &mut PgConnection, me: &Member, project: Option<Uuid>, parent: Uuid) -> ApiResult<()> {
    let p = require_doc(conn, me, parent, Level::Edit).await?;
    if p.project_id != project {
        return Err(ApiError::invalid_field("parent_id", "A page goes under a page of the same place."));
    }
    Ok(())
}

/// Who holds the page's lease now, other than `me`, if anyone. A holder who can no longer edit
/// the page holds nothing.
async fn someone_else_editing(conn: &mut PgConnection, ws: Uuid, doc: Uuid, me: Uuid) -> ApiResult<Option<Uuid>> {
    let holder: Option<Uuid> = sqlx::query_scalar(
        "SELECT editing_user_id FROM doc WHERE id = $1 AND editing_until > now() AND editing_user_id <> $2",
    )
    .bind(doc)
    .bind(me)
    .fetch_optional(&mut *conn)
    .await?;
    match holder {
        Some(holder) if level(conn, ws, holder, doc).await? >= Level::Edit => Ok(Some(holder)),
        _ => Ok(None),
    }
}

async fn name_of(conn: &mut PgConnection, user: Uuid) -> ApiResult<String> {
    Ok(sqlx::query_scalar("SELECT name FROM app_user WHERE id = $1").bind(user).fetch_one(conn).await?)
}

/// The refusal for a save while someone else holds the lease, with the page as it is.
async fn editing_refusal(conn: &mut PgConnection, doc: &DocRecord, holder: Uuid) -> ApiResult<ApiError> {
    let name = name_of(conn, holder).await?;
    Ok(ApiError::conflict("editing", format!("{name} is editing this page."))
        .with_details(json!({ "user_id": holder, "content": doc.content, "version": doc.version })))
}

/// Tells the page's watchers that nobody is editing it any more.
pub fn released(state: &AppState, ws: Uuid, docs: &[Uuid]) {
    for doc in docs {
        state.hub.doc_lease(ws, *doc, None, None);
    }
}

// --- Pages ---

#[derive(Deserialize)]
pub struct NewDoc {
    #[serde(default)]
    pub id: Option<Uuid>,
    #[serde(default)]
    pub project_id: Option<Uuid>,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub after: Option<Uuid>,
    #[serde(default)]
    pub before: Option<Uuid>,
}

pub async fn create(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Json(body): Json<NewDoc>,
) -> ApiResult<(StatusCode, Json<DocRecord>)> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?;
    let mut tx = state.pool.begin().await?;
    match body.project_id {
        None if !can_create_workspace_doc(me.role) => {
            return Err(ApiError::forbidden("Guests can't make workspace pages."));
        }
        None => {}
        Some(project) => {
            // Hidden first (404), then why it can't be changed.
            require(&mut tx, &me, project, Level::View).await?;
            let archived: bool = sqlx::query_scalar("SELECT archived_at IS NOT NULL FROM project WHERE id = $1")
                .bind(project)
                .fetch_one(&mut *tx)
                .await?;
            if archived {
                return Err(ApiError::forbidden("This project is archived, so its pages are read-only."));
            }
            require(&mut tx, &me, project, Level::Edit).await?;
        }
    }
    let title = doc_title(body.title.as_deref().unwrap_or(UNTITLED))?;
    let content = doc_content(&body.content)?;
    if let Some(id) = body.id {
        let existing: Option<(Uuid, Option<Uuid>)> =
            sqlx::query_as("SELECT workspace_id, created_by FROM doc WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        match existing {
            Some((w, by)) if w == ws && by == Some(me.user_id) => {
                return Ok((StatusCode::OK, Json(repo::doc(&mut tx, id).await?)));
            }
            Some(_) => return Err(ApiError::conflict("id_taken", "That id is already used.")),
            None => {}
        }
    }
    lock_tree(&mut tx, ws).await?;
    if let Some(parent) = body.parent_id {
        check_parent(&mut tx, &me, body.project_id, parent).await?;
    }
    let list = siblings(&mut tx, ws, body.project_id, body.parent_id, None).await?;
    let position = position_among(&list, body.after, body.before)?;
    let id = body.id.unwrap_or_else(Uuid::new_v4);
    sqlx::query(
        "INSERT INTO doc (id, workspace_id, project_id, parent_id, title, content, search_text, position, created_by,
                          updated_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)",
    )
    .bind(id)
    .bind(ws)
    .bind(body.project_id)
    .bind(body.parent_id)
    .bind(&title)
    .bind(&content)
    .bind(search_text(&title, &content))
    .bind(&position)
    .bind(me.user_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO doc_revision (id, workspace_id, doc_id, version, content, actor_id, note)
         VALUES ($1, $2, $3, 1, $4, $5, 'created')",
    )
    .bind(Uuid::new_v4())
    .bind(ws)
    .bind(id)
    .bind(&content)
    .bind(me.user_id)
    .execute(&mut *tx)
    .await?;
    let record = repo::doc(&mut tx, id).await?;
    let mut events = Events::new(ws, Some(me.user_id));
    events.push(scope(&record), EventKind::DocCreated, &record);
    events.commit(tx, &state).await?;
    Ok((StatusCode::CREATED, Json(record)))
}

pub async fn get(State(state): State<AppState>, session: Session, Path(id): Path<Uuid>) -> ApiResult<Json<DocRecord>> {
    let me = member_for_doc(&state, session, id).await?;
    let mut conn = state.pool.acquire().await?;
    Ok(Json(require_doc(&mut conn, &me, id, Level::View).await?))
}

#[derive(Deserialize)]
pub struct DocPatch {
    pub title: String,
}

/// Renames a page. Its text and version stay as they are.
pub async fn update(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<DocPatch>,
) -> ApiResult<Json<DocRecord>> {
    let me = member_for_doc(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    let doc = require_doc(&mut tx, &me, id, Level::Edit).await?;
    let title = doc_title(&body.title)?;
    if title == doc.title {
        return Ok(Json(doc));
    }
    sqlx::query("UPDATE doc SET title = $2, search_text = $3 WHERE id = $1")
        .bind(id)
        .bind(&title)
        .bind(search_text(&title, &doc.content))
        .execute(&mut *tx)
        .await?;
    let record = repo::doc(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(scope(&record), EventKind::DocUpdated, &record);
    events.commit(tx, &state).await?;
    Ok(Json(record))
}

#[derive(Deserialize)]
pub struct DocMove {
    /// The new parent; none for the top of its place.
    #[serde(default)]
    pub parent_id: Option<Uuid>,
    #[serde(default)]
    pub after: Option<Uuid>,
    #[serde(default)]
    pub before: Option<Uuid>,
}

/// Puts a page under another page of its place, or at the top, after or before a page there (at
/// the end when neither is given). Never below itself.
pub async fn move_doc(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<DocMove>,
) -> ApiResult<Json<DocRecord>> {
    let me = member_for_doc(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    lock_tree(&mut tx, me.ws).await?;
    let doc = require_doc(&mut tx, &me, id, Level::Edit).await?;
    if let Some(parent) = body.parent_id {
        check_parent(&mut tx, &me, doc.project_id, parent).await?;
        let parents: HashMap<Uuid, Option<Uuid>> = sqlx::query_as::<_, (Uuid, Option<Uuid>)>(
            "SELECT id, parent_id FROM doc WHERE workspace_id = $1 AND project_id IS NOT DISTINCT FROM $2",
        )
        .bind(me.ws)
        .bind(doc.project_id)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
        if would_cycle(id, Some(parent), |p| parents.get(&p).copied().flatten()) {
            return Err(ApiError::invalid_field("parent_id", "A page can't go under itself or a page below it."));
        }
    }
    let list = siblings(&mut tx, me.ws, doc.project_id, body.parent_id, Some(id)).await?;
    let position = position_among(&list, body.after, body.before)?;
    sqlx::query("UPDATE doc SET parent_id = $2, position = $3 WHERE id = $1")
        .bind(id)
        .bind(body.parent_id)
        .bind(&position)
        .execute(&mut *tx)
        .await?;
    let record = repo::doc(&mut tx, id).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(scope(&record), EventKind::DocUpdated, &record);
    events.commit(tx, &state).await?;
    Ok(Json(record))
}

/// The page and every page under it.
async fn subtree(conn: &mut PgConnection, id: Uuid) -> ApiResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "WITH RECURSIVE under(id) AS (
             SELECT $1::uuid
             UNION SELECT d.id FROM doc d JOIN under u ON d.parent_id = u.id
         )
         SELECT id FROM under",
    )
    .bind(id)
    .fetch_all(conn)
    .await?)
}

/// Archives a page with the pages under it: they leave the tree and become read-only, and whoever
/// was editing them stops.
pub async fn archive(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<DocRecord>> {
    let me = member_for_doc(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    lock_tree(&mut tx, me.ws).await?;
    let (level, live) = levels(&mut tx, me.ws, me.user_id, id).await?;
    if level == Level::None {
        return Err(ApiError::not_found());
    }
    let doc = repo::doc(&mut tx, id).await?;
    if doc.archived_at.is_some() && live >= Level::Edit {
        return Ok(Json(doc));
    }
    require_doc(&mut tx, &me, id, Level::Edit).await?;
    let pages = subtree(&mut tx, id).await?;
    let held: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM doc WHERE id = ANY($1) AND archived_at IS NULL AND editing_until > now() ORDER BY id",
    )
    .bind(&pages)
    .fetch_all(&mut *tx)
    .await?;
    let archived: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE doc SET archived_at = now(), editing_user_id = NULL, editing_until = NULL
         WHERE id = ANY($1) AND archived_at IS NULL RETURNING id",
    )
    .bind(&pages)
    .fetch_all(&mut *tx)
    .await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    for page in repo::docs(&mut tx, &archived).await? {
        events.push(scope(&page), EventKind::DocUpdated, &page);
    }
    let record = repo::doc(&mut tx, id).await?;
    events.commit(tx, &state).await?;
    released(&state, me.ws, &held);
    Ok(Json(record))
}

/// Restores a page and the pages archived with it. If the page it was under is still archived,
/// it goes to the top of its place.
pub async fn restore(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<DocRecord>> {
    let me = member_for_doc(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    lock_tree(&mut tx, me.ws).await?;
    let (level, live) = levels(&mut tx, me.ws, me.user_id, id).await?;
    if level == Level::None {
        return Err(ApiError::not_found());
    }
    let doc = repo::doc(&mut tx, id).await?;
    let Some(when) = doc.archived_at else {
        return Ok(Json(doc));
    };
    if live < Level::Edit {
        // Says why: an archived project, or only viewing.
        require_doc(&mut tx, &me, id, Level::Edit).await?;
    }
    me.write()?;
    let pages = subtree(&mut tx, id).await?;
    let restored: Vec<Uuid> =
        sqlx::query_scalar("UPDATE doc SET archived_at = NULL WHERE id = ANY($1) AND archived_at = $2 RETURNING id")
            .bind(&pages)
            .bind(when)
            .fetch_all(&mut *tx)
            .await?;
    let parent_archived = match doc.parent_id {
        Some(parent) => {
            sqlx::query_scalar::<_, bool>("SELECT archived_at IS NOT NULL FROM doc WHERE id = $1")
                .bind(parent)
                .fetch_one(&mut *tx)
                .await?
        }
        None => false,
    };
    if parent_archived {
        let list = siblings(&mut tx, me.ws, doc.project_id, None, Some(id)).await?;
        let position = position_among(&list, None, None)?;
        sqlx::query("UPDATE doc SET parent_id = NULL, position = $2 WHERE id = $1")
            .bind(id)
            .bind(&position)
            .execute(&mut *tx)
            .await?;
    } else {
        // Its old place may have been taken meanwhile: put it at the end of its parent's pages.
        let list = siblings(&mut tx, me.ws, doc.project_id, doc.parent_id, Some(id)).await?;
        if list.iter().any(|(_, p)| *p == doc.position) {
            let position = position_among(&list, None, None)?;
            sqlx::query("UPDATE doc SET position = $2 WHERE id = $1")
                .bind(id)
                .bind(&position)
                .execute(&mut *tx)
                .await?;
        }
    }
    let mut events = Events::new(me.ws, Some(me.user_id));
    for page in repo::docs(&mut tx, &restored).await? {
        events.push(scope(&page), EventKind::DocUpdated, &page);
    }
    let record = repo::doc(&mut tx, id).await?;
    events.commit(tx, &state).await?;
    Ok(Json(record))
}

/// Deletes a page for good: only an archived page with no pages under it.
pub async fn delete(State(state): State<AppState>, session: Session, Path(id): Path<Uuid>) -> ApiResult<StatusCode> {
    let me = member_for_doc(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    lock_tree(&mut tx, me.ws).await?;
    let (level, live) = levels(&mut tx, me.ws, me.user_id, id).await?;
    if level == Level::None {
        return Err(ApiError::not_found());
    }
    let doc = repo::doc(&mut tx, id).await?;
    if doc.archived_at.is_none() {
        return Err(ApiError::invalid("Archive a page before deleting it."));
    }
    if live < Level::Edit {
        require_doc(&mut tx, &me, id, Level::Edit).await?;
    }
    me.write()?;
    let under: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM doc WHERE parent_id = $1)")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if under {
        return Err(ApiError::invalid("Move or delete the pages under it first."));
    }
    sqlx::query("DELETE FROM doc WHERE id = $1").bind(id).execute(&mut *tx).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(scope(&doc), EventKind::DocDeleted, Deleted { id });
    events.commit(tx, &state).await?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Text and revisions ---

#[derive(Deserialize)]
pub struct DocContent {
    pub base_version: i64,
    pub content: String,
}

/// Writes new text: a new version, its revision (folded into the person's last one when it is
/// recent), and the event. The page row is locked by the caller.
async fn write_text(
    conn: &mut PgConnection,
    me: &Member,
    doc: &DocRecord,
    content: &str,
    restored: bool,
) -> ApiResult<DocRecord> {
    let now = Utc::now();
    let version: i64 = sqlx::query_scalar(
        "UPDATE doc SET content = $2, search_text = $3, content_version = content_version + 1, updated_by = $4,
                        updated_at = $5,
                        editing_until = CASE WHEN editing_user_id = $4 AND editing_until > $5 THEN $6
                                             ELSE editing_until END
         WHERE id = $1 RETURNING content_version",
    )
    .bind(doc.id)
    .bind(content)
    .bind(search_text(&doc.title, content))
    .bind(me.user_id)
    .bind(now)
    .bind(lease_until(now))
    .fetch_one(&mut *conn)
    .await?;
    let last: Option<(Uuid, Option<Uuid>, DateTime<Utc>, String)> = sqlx::query_as(
        "SELECT id, actor_id, at, note FROM doc_revision WHERE doc_id = $1 ORDER BY at DESC, version DESC LIMIT 1",
    )
    .bind(doc.id)
    .fetch_optional(&mut *conn)
    .await?;
    let fold_into = last.filter(|(_, by, at, note)| {
        let note = RevisionNote::parse(note).unwrap_or(RevisionNote::Edited);
        !restored && folds_into(Some((*by, *at, note)), me.user_id, now)
    });
    match fold_into {
        Some((revision, _, _, _)) => {
            sqlx::query("UPDATE doc_revision SET version = $2, content = $3, at = $4 WHERE id = $1")
                .bind(revision)
                .bind(version)
                .bind(content)
                .bind(now)
                .execute(&mut *conn)
                .await?;
        }
        None => {
            sqlx::query(
                "INSERT INTO doc_revision (id, workspace_id, doc_id, version, content, actor_id, note, at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4())
            .bind(me.ws)
            .bind(doc.id)
            .bind(version)
            .bind(content)
            .bind(me.user_id)
            .bind(if restored { "restored" } else { "edited" })
            .bind(now)
            .execute(&mut *conn)
            .await?;
        }
    }
    repo::doc(conn, doc.id).await
}

/// Saves a page's text. Refused while someone else is editing it, and when `base_version` is not
/// its version (someone saved meanwhile); the refusal carries the page's text and version, so
/// nothing typed is lost.
pub async fn save_content(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
    Json(body): Json<DocContent>,
) -> ApiResult<Json<DocRecord>> {
    let me = member_for_doc(&state, session, id).await?;
    let content = doc_content(&body.content)?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("SELECT 1 FROM doc WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *tx).await?;
    let doc = require_doc(&mut tx, &me, id, Level::Edit).await?;
    if let Some(holder) = someone_else_editing(&mut tx, me.ws, id, me.user_id).await? {
        return Err(editing_refusal(&mut tx, &doc, holder).await?);
    }
    if body.base_version != doc.version {
        return Err(ApiError::conflict("conflict", "Someone saved this page while your change was on its way.")
            .with_details(json!({ "content": doc.content, "version": doc.version, "user_id": doc.updated_by })));
    }
    if content == doc.content {
        return Ok(Json(doc));
    }
    let record = write_text(&mut tx, &me, &doc, &content, false).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(scope(&record), EventKind::DocContent, &record);
    events.commit(tx, &state).await?;
    Ok(Json(record))
}

pub async fn revisions(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<RevisionRecord>>> {
    let me = member_for_doc(&state, session, id).await?;
    let mut conn = state.pool.acquire().await?;
    require_doc(&mut conn, &me, id, Level::View).await?;
    Ok(Json(repo::revisions(&mut conn, id).await?))
}

#[derive(Deserialize)]
pub struct RestoreRevision {
    /// The version the person saw; a newer one answers 409, like a save.
    #[serde(default)]
    pub base_version: Option<i64>,
}

/// Saves an earlier revision's text as a new version, with a revision of its own, so the text it
/// replaces stays in the history.
pub async fn restore_revision(
    State(state): State<AppState>,
    session: Session,
    Path((id, revision)): Path<(Uuid, Uuid)>,
    Json(body): Json<RestoreRevision>,
) -> ApiResult<Json<DocRecord>> {
    let me = member_for_doc(&state, session, id).await?;
    let mut tx = state.pool.begin().await?;
    sqlx::query("SELECT 1 FROM doc WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *tx).await?;
    let doc = require_doc(&mut tx, &me, id, Level::Edit).await?;
    let text: Option<String> = sqlx::query_scalar("SELECT content FROM doc_revision WHERE id = $1 AND doc_id = $2")
        .bind(revision)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    let text = text.ok_or_else(ApiError::not_found)?;
    if let Some(holder) = someone_else_editing(&mut tx, me.ws, id, me.user_id).await? {
        return Err(editing_refusal(&mut tx, &doc, holder).await?);
    }
    if body.base_version.is_some_and(|v| v != doc.version) {
        return Err(ApiError::conflict("conflict", "Someone saved this page while your change was on its way.")
            .with_details(json!({ "content": doc.content, "version": doc.version, "user_id": doc.updated_by })));
    }
    let record = write_text(&mut tx, &me, &doc, &text, true).await?;
    let mut events = Events::new(me.ws, Some(me.user_id));
    events.push(scope(&record), EventKind::DocContent, &record);
    events.commit(tx, &state).await?;
    Ok(Json(record))
}

/// Messages that mention the page, in channels the person can see, newest first.
pub async fn mentions(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<Vec<MessageRecord>>> {
    let me = member_for_doc(&state, session, id).await?;
    let mut conn = state.pool.acquire().await?;
    require_doc(&mut conn, &me, id, Level::View).await?;
    let pattern = crate::service::search::contains_pattern(&format!("(doc:{id})"));
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT m.id FROM message m
         WHERE m.workspace_id = $1 AND m.channel_id IN (SELECT channel_id FROM ob_visible_channels($1, $2))
           AND m.deleted_at IS NULL AND m.body LIKE $3
         ORDER BY m.created_at DESC, m.seq DESC
         LIMIT $4",
    )
    .bind(me.ws)
    .bind(me.user_id)
    .bind(pattern)
    .bind((MENTIONS_SHOWN * 4) as i64)
    .fetch_all(&mut *conn)
    .await?;
    let mut found: HashMap<Uuid, MessageRecord> =
        repo::messages_by_id(&mut conn, &ids).await?.into_iter().map(|m| (m.id, m)).collect();
    let mentions =
        |m: &MessageRecord| scan(&m.body).iter().any(|f| matches!(&f.mention, Mention::Doc { id: d, .. } if *d == id));
    Ok(Json(ids.iter().filter_map(|i| found.remove(i)).filter(mentions).take(MENTIONS_SHOWN).collect()))
}

// --- The lease, from the live connection ---

/// The lease on a page after someone asked to edit it.
#[derive(Debug, PartialEq, Eq)]
pub struct LeaseNow {
    /// Whether the person can see the page; when not, `lease` is `None` and `changed` says
    /// whether a lease they held on it was let go.
    pub visible: bool,
    pub lease: Option<DocLease>,
    /// Its holder changed (taken, or let go).
    pub changed: bool,
}

/// Takes or renews the lease for `user`, if nobody else holds it (or its holder can no longer
/// edit the page). A person who can only read the page gets the lease as it is; one who can't see
/// it gets nothing. Either way, a lease they still held on it is let go.
pub async fn begin_editing(pool: &sqlx::PgPool, ws: Uuid, user: Uuid, doc: Uuid) -> ApiResult<LeaseNow> {
    let mut tx = pool.begin().await?;
    let row: Option<(Option<Uuid>, Option<DateTime<Utc>>)> =
        sqlx::query_as("SELECT editing_user_id, editing_until FROM doc WHERE id = $1 AND workspace_id = $2 FOR UPDATE")
            .bind(doc)
            .bind(ws)
            .fetch_optional(&mut *tx)
            .await?;
    let Some((holder, until)) = row else {
        return Ok(LeaseNow { visible: false, lease: None, changed: false });
    };
    let mine = level(&mut tx, ws, user, doc).await?;
    let now = Utc::now();
    let current = match (holder, until) {
        (Some(holder), Some(until)) if until > now => Some(DocLease { doc_id: doc, user_id: holder, until }),
        _ => None,
    };
    let held_by_me = current.as_ref().is_some_and(|l| l.user_id == user);
    if mine < Level::Edit {
        if held_by_me {
            sqlx::query("UPDATE doc SET editing_user_id = NULL, editing_until = NULL WHERE id = $1")
                .bind(doc)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
        }
        let visible = mine > Level::None;
        let lease = if visible && !held_by_me { current } else { None };
        return Ok(LeaseNow { visible, lease, changed: held_by_me });
    }
    let free = match &current {
        None => true,
        Some(l) if l.user_id == user => true,
        Some(l) => level(&mut tx, ws, l.user_id, doc).await? < Level::Edit,
    };
    if !free {
        return Ok(LeaseNow { visible: true, lease: current, changed: false });
    }
    // Renewing a lease that has most of its time left writes nothing.
    if let Some(l) = &current
        && held_by_me
        && l.until - now > chrono::Duration::seconds(LEASE_SECONDS - 5)
    {
        return Ok(LeaseNow { visible: true, lease: current, changed: false });
    }
    let until = lease_until(now);
    sqlx::query("UPDATE doc SET editing_user_id = $2, editing_until = $3 WHERE id = $1")
        .bind(doc)
        .bind(user)
        .bind(until)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(LeaseNow { visible: true, lease: Some(DocLease { doc_id: doc, user_id: user, until }), changed: !held_by_me })
}

/// Lets go of the leases `user` holds on these pages. Returns the pages let go.
pub async fn end_editing(pool: &sqlx::PgPool, ws: Uuid, user: Uuid, docs: &[Uuid]) -> ApiResult<Vec<Uuid>> {
    Ok(sqlx::query_scalar(
        "UPDATE doc SET editing_user_id = NULL, editing_until = NULL
         WHERE workspace_id = $1 AND editing_user_id = $2 AND id = ANY($3) AND editing_until > now()
         RETURNING id",
    )
    .bind(ws)
    .bind(user)
    .bind(docs)
    .fetch_all(pool)
    .await?)
}

/// For the live connection's frames: the hub note for a page's text from its holder, sent by
/// connection `from`.
pub fn frame_note(ws: Uuid, from: Uuid, lease: &DocLease, content: &str) -> LiveNote {
    LiveNote::DocFrame { ws, from, doc: lease.doc_id, user: lease.user_id, content: content.into(), until: lease.until }
}
