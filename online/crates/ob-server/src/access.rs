//! Access checks against the database, through `ob_project_level` (the SQL twin of
//! `ob_shared::access::project_level`). Hidden answers 404; visible but not allowed answers 403.
use std::collections::HashMap;

use ob_shared::access::Level;
use ob_shared::records::UserRef;
use ob_shared::wire::EventKind;
use uuid::Uuid;

use crate::auth::Member;
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};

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

/// Who each guest may see (and each of `also`, whatever their role), by `ob_visible_people`.
/// Taken before and after a change of access, it tells whose people list changed.
pub type PeopleViews = HashMap<Uuid, Vec<Uuid>>;

pub async fn people_views(conn: &mut sqlx::PgConnection, ws: Uuid, also: &[Uuid]) -> ApiResult<PeopleViews> {
    let rows: Vec<(Uuid, Vec<Uuid>)> = sqlx::query_as(
        "SELECT m.user_id, coalesce(array_agg(v.person ORDER BY v.person) FILTER (WHERE v.person IS NOT NULL), '{}')
         FROM workspace_member m
         LEFT JOIN LATERAL ob_visible_people(m.workspace_id, m.user_id) AS v(person) ON true
         WHERE m.workspace_id = $1 AND m.deactivated_at IS NULL AND (m.role = 'guest' OR m.user_id = ANY($2))
         GROUP BY m.user_id",
    )
    .bind(ws)
    .bind(also)
    .fetch_all(conn)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Tells each person whose people list differs between `before` and `after` to reload: events
/// about people they can no longer see don't reach them, and people they can now see have sent
/// none.
pub fn people_changed(events: &mut Events, before: &PeopleViews, after: &PeopleViews) {
    let mut users: Vec<Uuid> = before.keys().chain(after.keys()).copied().collect();
    users.sort();
    users.dedup();
    for user in users {
        if before.get(&user) != after.get(&user) {
            events.push(Scope::User(user), EventKind::AccessPeopleChanged, UserRef { user_id: user });
        }
    }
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
