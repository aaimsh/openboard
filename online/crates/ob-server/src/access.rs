//! Access checks against the database, through `ob_project_level` (the SQL twin of
//! `ob_shared::access::project_level`). Hidden answers 404; visible but not allowed answers 403.
use ob_shared::access::Level;
use uuid::Uuid;

use crate::auth::Member;
use crate::error::{ApiError, ApiResult};

fn parse(level: &str) -> Level {
    match level {
        "manage" => Level::Manage,
        "edit" => Level::Edit,
        "view" => Level::View,
        _ => Level::None,
    }
}

/// The person's level in a project of the workspace; `None` for a missing project.
pub async fn project_level(conn: &mut sqlx::PgConnection, ws: Uuid, user: Uuid, project: Uuid) -> ApiResult<Level> {
    let level: Option<String> = sqlx::query_scalar(
        "SELECT ob_project_level(m.role, m.deactivated_at IS NOT NULL, pm.role, p.visibility, p.archived_at IS NOT NULL)
         FROM project p
         JOIN workspace_member m ON m.workspace_id = p.workspace_id AND m.user_id = $2
         LEFT JOIN project_member pm ON pm.project_id = p.id AND pm.user_id = $2
         WHERE p.id = $3 AND p.workspace_id = $1",
    )
    .bind(ws)
    .bind(user)
    .bind(project)
    .fetch_optional(conn)
    .await?;
    Ok(level.as_deref().map(parse).unwrap_or(Level::None))
}

/// Needs at least `need` in the project. Hidden is 404, too low is 403.
pub async fn require(conn: &mut sqlx::PgConnection, me: &Member, project: Uuid, need: Level) -> ApiResult<Level> {
    let level = project_level(conn, me.ws, me.user_id, project).await?;
    if level == Level::None {
        return Err(ApiError::not_found());
    }
    if level < need {
        return Err(ApiError::forbidden(match need {
            Level::Manage => "Only the project's managers can do this.",
            Level::Edit => "You can view this project but not change it.",
            _ => "You can't do this.",
        }));
    }
    if need > Level::View {
        me.write()?;
    }
    Ok(level)
}

/// Every project the person can see, with their level.
pub async fn visible_projects(conn: &mut sqlx::PgConnection, ws: Uuid, user: Uuid) -> ApiResult<Vec<(Uuid, Level)>> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as("SELECT project_id, level FROM ob_visible_projects($1, $2)")
        .bind(ws)
        .bind(user)
        .fetch_all(conn)
        .await?;
    Ok(rows.into_iter().map(|(id, l)| (id, parse(&l))).collect())
}

/// The project a task, lane, label or module belongs to, if it is in this workspace.
pub async fn project_of(conn: &mut sqlx::PgConnection, ws: Uuid, table: Owner, id: Uuid) -> ApiResult<Uuid> {
    let sql = match table {
        Owner::Task => {
            "SELECT t.project_id FROM task t JOIN project p ON p.id = t.project_id WHERE t.id = $1 AND p.workspace_id = $2"
        }
        Owner::Lane => {
            "SELECT t.project_id FROM lane t JOIN project p ON p.id = t.project_id WHERE t.id = $1 AND p.workspace_id = $2"
        }
        Owner::Label => {
            "SELECT t.project_id FROM label t JOIN project p ON p.id = t.project_id WHERE t.id = $1 AND p.workspace_id = $2"
        }
        Owner::Module => {
            "SELECT t.project_id FROM module t JOIN project p ON p.id = t.project_id WHERE t.id = $1 AND p.workspace_id = $2"
        }
    };
    let project: Option<Uuid> = sqlx::query_scalar(sql).bind(id).bind(ws).fetch_optional(conn).await?;
    project.ok_or_else(ApiError::not_found)
}

#[derive(Clone, Copy, Debug)]
pub enum Owner {
    Task,
    Lane,
    Label,
    Module,
}
