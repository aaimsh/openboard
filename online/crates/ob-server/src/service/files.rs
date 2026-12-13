//! Files put in the workspace: images shown in text, and any other file linked to from it
//! (`@[name](image:<id>)`, `@[name](file:<id>)`). A file is kept where it was put, and whoever can
//! see that place reads it:
//! - a project (its work items' notes and comments, its pages, its channel): who can see the project;
//!   anyone who can see it puts files there (as anyone who can see a work item comments on it),
//!   until it is archived;
//! - a channel: who can see the channel; whoever can post in it puts files there;
//! - neither: the workspace's pages, for the owner, admins and members (not guests).
//!
//! Hidden or missing answers 404. Only PNG, JPEG, GIF, WebP and AVIF, known by their first bytes
//! (not by what the browser says), are images, served as themselves to show in the page; every other
//! file is served as bytes to download, never as something the browser would run or show.
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use ob_shared::access::Level;
use ob_shared::model::WorkspaceRole;
use ob_shared::records::FileRecord;
use serde::Deserialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::access::project_level;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::repo;
use crate::service::chat::{can_see, check_can_post};
use crate::state::AppState;

/// The longest file name kept (in characters); a longer one keeps its end (the extension).
pub const MAX_FILE_NAME: usize = 200;

/// The image types shown in the page, by their first bytes.
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && (&bytes[8..12] == b"avif" || &bytes[8..12] == b"avis") {
        Some("image/avif")
    } else {
        None
    }
}

/// A file's name as kept: its last path part, without control characters or the brackets a
/// mention can't hold, trimmed; at most [`MAX_FILE_NAME`] characters, keeping its end.
pub fn file_name(value: &str) -> Option<String> {
    let last = value.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last.chars().filter(|c| !c.is_control() && !matches!(c, '[' | ']')).collect();
    let name = cleaned.trim();
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    let count = name.chars().count();
    Some(if count > MAX_FILE_NAME { name.chars().skip(count - MAX_FILE_NAME).collect() } else { name.to_string() })
}

/// Where a file goes or is: a project, a channel, or the workspace's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Project(Uuid),
    Channel(Uuid),
    Workspace,
}

impl Place {
    fn of(project: Option<Uuid>, channel: Option<Uuid>) -> ApiResult<Self> {
        match (project, channel) {
            (Some(p), None) => Ok(Place::Project(p)),
            (None, Some(c)) => Ok(Place::Channel(c)),
            (None, None) => Ok(Place::Workspace),
            (Some(_), Some(_)) => Err(ApiError::invalid("A file goes in a project or a channel, not both.")),
        }
    }
}

/// Whether the person can read files kept in `place`.
async fn can_read(conn: &mut PgConnection, me: &Member, place: Place) -> ApiResult<bool> {
    Ok(match place {
        Place::Project(p) => project_level(conn, me.ws, me.user_id, p).await? != Level::None,
        Place::Channel(c) => can_see(conn, me.ws, me.user_id, c).await?,
        Place::Workspace => me.role != WorkspaceRole::Guest,
    })
}

/// Whether the person can put files in `place`: hidden is 404, seen but not allowed 403.
async fn check_can_put(conn: &mut PgConnection, me: &Member, place: Place) -> ApiResult<()> {
    me.write()?;
    if !can_read(conn, me, place).await? {
        return Err(ApiError::not_found());
    }
    match place {
        Place::Project(p) => {
            let archived: bool = sqlx::query_scalar("SELECT archived_at IS NOT NULL FROM project WHERE id = $1")
                .bind(p)
                .fetch_one(&mut *conn)
                .await?;
            if archived {
                return Err(ApiError::forbidden("This project is archived: nothing can be added to it."));
            }
        }
        Place::Channel(c) => {
            let channel = repo::channel(conn, c).await?;
            check_can_post(conn, me, &channel).await?;
        }
        Place::Workspace => {}
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Upload {
    pub name: String,
    #[serde(default)]
    pub project: Option<Uuid>,
    #[serde(default)]
    pub channel: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct FileRow {
    id: Uuid,
    workspace_id: Uuid,
    name: String,
    content_type: String,
    size: i64,
    image: bool,
    project_id: Option<Uuid>,
    channel_id: Option<Uuid>,
    uploaded_by: Option<Uuid>,
    created_at: chrono::DateTime<chrono::Utc>,
}

impl From<FileRow> for FileRecord {
    fn from(r: FileRow) -> Self {
        FileRecord {
            id: r.id,
            name: r.name,
            content_type: r.content_type,
            size: r.size,
            image: r.image,
            project_id: r.project_id,
            channel_id: r.channel_id,
            uploaded_by: r.uploaded_by,
            created_at: r.created_at,
        }
    }
}

const FILE: &str = "SELECT id, workspace_id, name, content_type, size, image, project_id, channel_id, uploaded_by, \
                    created_at FROM file";

/// Puts a file in the workspace: the request's body is the file, `?name=` its name, and `project`
/// or `channel` where it goes (neither: the workspace's pages).
pub async fn upload(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Query(q): Query<Upload>,
    body: Bytes,
) -> ApiResult<(StatusCode, Json<FileRecord>)> {
    let me = Member::load(&state, session, ws).await?;
    let place = Place::of(q.project, q.channel)?;
    let name = file_name(&q.name).ok_or_else(|| ApiError::invalid_field("name", "A file needs a name."))?;
    if body.is_empty() {
        return Err(ApiError::invalid("This file is empty."));
    }
    let mut tx = state.pool.begin().await?;
    check_can_put(&mut tx, &me, place).await?;
    let image = image_type(&body);
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO file (id, workspace_id, project_id, channel_id, name, content_type, size, image, data, uploaded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(ws)
    .bind(q.project)
    .bind(q.channel)
    .bind(&name)
    .bind(image.unwrap_or("application/octet-stream"))
    .bind(body.len() as i64)
    .bind(image.is_some())
    .bind(body.as_ref())
    .bind(me.user_id)
    .execute(&mut *tx)
    .await?;
    let row: FileRow =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("{FILE} WHERE id = $1"))).bind(id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(row.into())))
}

/// The file, if the person can read it. Hidden or missing is 404.
async fn readable(state: &AppState, session: Session, id: Uuid) -> ApiResult<FileRow> {
    let row: Option<FileRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{FILE} WHERE id = $1")))
        .bind(id)
        .fetch_optional(&state.pool)
        .await?;
    let row = row.ok_or_else(ApiError::not_found)?;
    let me = Member::load(state, session, row.workspace_id).await?;
    let mut conn = state.pool.acquire().await?;
    if !can_read(&mut conn, &me, Place::of(row.project_id, row.channel_id)?).await? {
        return Err(ApiError::not_found());
    }
    Ok(row)
}

/// What is known of a file: its name, size and kind.
pub async fn info(
    State(state): State<AppState>,
    session: Session,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<FileRecord>> {
    Ok(Json(readable(&state, session, id).await?.into()))
}

/// The file itself: an image to show, else bytes to download under its name. `/files/<id>/<name>`
/// is the same file (a name in the address, for people and for saving it).
pub async fn download(state: State<AppState>, session: Session, Path(id): Path<Uuid>) -> ApiResult<Response> {
    send(state, session, id).await
}

pub async fn download_named(
    state: State<AppState>,
    session: Session,
    Path((id, _name)): Path<(Uuid, String)>,
) -> ApiResult<Response> {
    send(state, session, id).await
}

async fn send(State(state): State<AppState>, session: Session, id: Uuid) -> ApiResult<Response> {
    let row = readable(&state, session, id).await?;
    let data: Vec<u8> =
        sqlx::query_scalar("SELECT data FROM file WHERE id = $1").bind(id).fetch_one(&state.pool).await?;
    let mut headers = HeaderMap::new();
    let kind = if row.image { row.content_type.as_str() } else { "application/octet-stream" };
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(kind).unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    let disposition = format!(
        "{}; filename=\"{}\"; filename*=UTF-8''{}",
        if row.image { "inline" } else { "attachment" },
        ascii_name(&row.name),
        percent(&row.name)
    );
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        headers.insert(header::CONTENT_DISPOSITION, value);
    }
    // A file never changes; who may read it can, so only the browser keeps it.
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=31536000, immutable"));
    // Shown on its own (opened in a tab), it runs nothing.
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; sandbox"),
    );
    Ok((StatusCode::OK, headers, data).into_response())
}

/// The name in plain ASCII, for browsers that read only `filename=`.
fn ascii_name(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' { c } else { '_' }).collect()
}

/// RFC 8187's encoding of the name, for `filename*=`.
fn percent(name: &str) -> String {
    let mut out = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_are_known_by_their_first_bytes() {
        assert_eq!(image_type(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(image_type(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(image_type(b"GIF89a.."), Some("image/gif"));
        assert_eq!(image_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(image_type(b"\0\0\0\x1cftypavif"), Some("image/avif"));
        assert_eq!(image_type(b"<svg xmlns='http://www.w3.org/2000/svg'/>"), None);
        assert_eq!(image_type(b"%PDF-1.7"), None);
        assert_eq!(image_type(b""), None);
    }

    #[test]
    fn names_keep_their_last_part_and_end() {
        assert_eq!(file_name("C:\\Users\\x\\report.pdf").as_deref(), Some("report.pdf"));
        assert_eq!(file_name("../../etc/passwd").as_deref(), Some("passwd"));
        assert_eq!(file_name(" [draft] plan\n.md ").as_deref(), Some("draft plan.md"));
        assert_eq!(file_name("صورة الفريق.png").as_deref(), Some("صورة الفريق.png"));
        assert_eq!(file_name("  "), None);
        assert_eq!(file_name("a/.."), None);
        let long = format!("{}.png", "a".repeat(300));
        let kept = file_name(&long).unwrap();
        assert_eq!(kept.chars().count(), MAX_FILE_NAME);
        assert!(kept.ends_with(".png"));
    }

    #[test]
    fn download_names_are_encoded() {
        assert_eq!(percent("a b.png"), "a%20b.png");
        assert_eq!(percent("ص.png"), "%D8%B5.png");
        assert_eq!(ascii_name("ص \"x\".png"), "_ _x_.png");
    }
}
