//! `POST /workspaces/{ws}/import?mode=merge|replace`: loads an OpenBoard (Mac app) export file, in one
//! transaction, with one `import.done` event (clients reload their snapshot).
//!
//! - Ids: the file's ids become UUIDv5 names under the workspace id, so importing the same file
//!   again updates the same items (merge) and two workspaces never share an id.
//! - merge: adds the file's items and overwrites those with the same id; everything else stays.
//!   replace: deletes every project in the workspace first.
//! - Order: each container's items follow the file's sort order, then the server's own items in
//!   their order; positions are spread again.
//! - A task keeps its number unless another task in the project has it; then it takes the next.
//!   A task's lane is its own lane if that is in its project, else the first lane of its status.
//! - Cycles are not part of OpenBoard Online: they, and pins of cycles, are counted and skipped.
//! - Pins in the file become the importing person's pins.
use std::collections::{HashMap, HashSet};

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use ob_shared::legacy::{self, ExportFile};
use ob_shared::model::{DEFAULT_LANES, DEFAULT_PROJECT_ICON, PROJECT_COLORS, PinKind, TaskStatus, Visibility};
use ob_shared::position::{key_between, spread};
use ob_shared::records::Theme;
use ob_shared::rules::icon::normalized_icon;
use ob_shared::rules::keys::{normalized_key, suggested_key, unique_key};
use ob_shared::rules::text::normalized_theme_colors;
use ob_shared::wire::EventKind;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::audit;
use crate::auth::{Member, Session};
use crate::error::{ApiError, ApiResult};
use crate::events::{Events, Scope};
use crate::service::projects::{key_taken, lock_workspace_projects, project_search_text};
use crate::service::tasks::task_search_text;
use crate::state::AppState;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Merge,
    Replace,
}

#[derive(Deserialize)]
pub struct ImportQuery {
    #[serde(default)]
    pub mode: Mode,
    /// Who can see the imported projects that are new. Default: open to members.
    pub visibility: Option<Visibility>,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    pub projects: u32,
    pub lanes: u32,
    pub labels: u32,
    pub modules: u32,
    pub tasks: u32,
    pub history: u32,
    pub pins: u32,
    /// Cycles are not part of OpenBoard Online.
    pub skipped_cycles: u32,
    /// Pins of cycles, or of items that are not in their project.
    pub skipped_pins: u32,
    /// Tasks whose number was taken by another task in the project.
    pub renumbered: u32,
}

fn invalid(message: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "import_invalid", message)
}

/// The file's id `legacy` for an item of kind `kind`, as this workspace's UUID.
pub fn mapped(ws: Uuid, kind: &str, legacy: &str) -> Uuid {
    Uuid::new_v5(&ws, format!("{kind}:{legacy}").as_bytes())
}

fn millis(value: i64) -> Option<DateTime<Utc>> {
    if value > 0 { DateTime::from_timestamp_millis(value) } else { None }
}

fn non_empty_or(value: &str, fallback: &str) -> String {
    if value.trim().is_empty() { fallback.to_string() } else { value.trim().to_string() }
}

/// A temporary position, unique in any container and outside the key alphabet, used while a
/// container's items are re-ordered.
fn parked(id: Uuid) -> String {
    format!("~{id}")
}

pub async fn run(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Query(q): Query<ImportQuery>,
    body: String,
) -> ApiResult<Json<ImportSummary>> {
    let me = Member::load(&state, session, ws).await?;
    me.write()?.staff()?;
    let file = legacy::parse(&body).map_err(|e| invalid(e.0))?;
    let mut tx = state.pool.begin().await?;
    lock_workspace_projects(&mut tx, ws).await?;
    let summary = load(&mut tx, ws, me.user_id, &file, q.mode, q.visibility.unwrap_or(Visibility::Open)).await?;
    audit::write(
        &mut tx,
        Some(ws),
        Some(me.user_id),
        "workspace.import",
        match q.mode {
            Mode::Merge => "merge",
            Mode::Replace => "replace",
        },
        serde_json::to_value(&summary).expect("summary serializes"),
    )
    .await?;
    let mut events = Events::new(ws, Some(me.user_id));
    events.push(Scope::All, EventKind::ImportDone, &summary);
    events.commit(tx, &state).await?;
    Ok(Json(summary))
}

struct Ids {
    projects: HashMap<String, Uuid>,
}

async fn load(
    tx: &mut PgConnection,
    ws: Uuid,
    me: Uuid,
    file: &ExportFile,
    mode: Mode,
    visibility: Visibility,
) -> ApiResult<ImportSummary> {
    let mut summary = ImportSummary { skipped_cycles: file.cycles.len() as u32, ..Default::default() };
    if mode == Mode::Replace {
        sqlx::query("DELETE FROM project WHERE workspace_id = $1").bind(ws).execute(&mut *tx).await?;
    }
    let ids = Ids { projects: file.projects.iter().map(|p| (p.id.clone(), mapped(ws, "project", &p.id))).collect() };
    // Items may also belong to a project already in the workspace (an earlier import).
    let existing: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>("SELECT id FROM project WHERE workspace_id = $1")
        .bind(ws)
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .collect();
    let project_of = |what: &str, name: &str, legacy_project: &str| -> ApiResult<Uuid> {
        let id = mapped(ws, "project", legacy_project);
        if ids.projects.contains_key(legacy_project) || existing.contains(&id) {
            Ok(id)
        } else {
            Err(invalid(format!("{what} '{name}' belongs to a project that is not in the file or the workspace.")))
        }
    };
    // Check every reference before writing anything, so the message names the first problem.
    let mut lane_projects = Vec::new();
    for lane in &file.lanes {
        lane_projects.push(project_of("Lane", &lane.name, &lane.project_id)?);
    }
    let mut backlogs = HashSet::new();
    for (lane, project) in file.lanes.iter().zip(&lane_projects) {
        if lane.status == TaskStatus::Backlog && !backlogs.insert(*project) {
            return Err(invalid(format!("Lane '{}' is a second Backlog in its project.", lane.name)));
        }
    }
    for label in &file.labels {
        project_of("Label", &label.name, &label.project_id)?;
    }
    for module in &file.modules {
        project_of("Module", &module.name, &module.project_id)?;
    }
    for task in &file.tasks {
        project_of("Task", &task.title, &task.project_id)?;
    }

    // Projects, in the file's order, after the workspace's own.
    let mut order: Vec<usize> = (0..file.projects.len()).collect();
    order.sort_by_key(|&i| (file.projects[i].sort_order, file.projects[i].created_at));
    let mut last: Option<String> =
        sqlx::query_scalar("SELECT max(position COLLATE \"C\") FROM project WHERE workspace_id = $1")
            .bind(ws)
            .fetch_one(&mut *tx)
            .await?;
    for (n, &i) in order.iter().enumerate() {
        let p = &file.projects[i];
        let id = ids.projects[&p.id];
        let wanted = normalized_key(&p.key).unwrap_or_else(|_| suggested_key(&p.name));
        let taken: HashSet<String> = key_taken(tx, ws, Some(id)).await?.into_iter().collect();
        let key = unique_key(&wanted, &|k| taken.contains(k));
        // Version 8 files mean "no icon" by an empty one; older ones never left it empty on purpose.
        let icon =
            if file.version >= 8 { p.icon.trim().to_string() } else { non_empty_or(&p.icon, DEFAULT_PROJECT_ICON) };
        // An icon that isn't an emoji or a symbol name can't be drawn: the default instead.
        let icon = normalized_icon(&icon).unwrap_or_else(|_| DEFAULT_PROJECT_ICON.to_string());
        let color = non_empty_or(&p.color, PROJECT_COLORS[n % PROJECT_COLORS.len()]);
        let theme = Theme {
            colors: normalized_theme_colors(&p.theme_colors)
                .map_err(|_| invalid(format!("Project '{}' has an invalid theme.", p.name)))?,
            mode: p.theme_mode,
            intensity: p.theme_intensity.clamp(0, 100),
            grain: p.theme_grain.clamp(0, 100),
        };
        let name = p.name.trim();
        let position = key_between(last.as_deref(), None)?;
        let inserted: bool = sqlx::query_scalar(
            "INSERT INTO project (id, workspace_id, key, name, notes, icon, color, theme, visibility, position, created_by,
                                  created_at, archived_at, search_norm)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, coalesce($12, now()), CASE WHEN $13 THEN now() END, $14)
             ON CONFLICT (id) DO UPDATE SET key = EXCLUDED.key, name = EXCLUDED.name, notes = EXCLUDED.notes,
                 icon = EXCLUDED.icon, color = EXCLUDED.color, theme = EXCLUDED.theme,
                 archived_at = CASE WHEN $13 THEN coalesce(project.archived_at, now()) END,
                 search_norm = EXCLUDED.search_norm
             RETURNING (xmax = 0)",
        )
        .bind(id)
        .bind(ws)
        .bind(&key)
        .bind(name)
        .bind(&p.notes)
        .bind(&icon)
        .bind(&color)
        .bind(sqlx::types::Json(&theme))
        .bind(visibility.as_str())
        .bind(&position)
        .bind(me)
        .bind(millis(p.created_at))
        .bind(p.archived)
        .bind(project_search_text(name, &key, &p.notes))
        .fetch_one(&mut *tx)
        .await?;
        if inserted {
            last = Some(position);
        }
        summary.projects += 1;
    }
    let touched: Vec<Uuid> = {
        let mut all: Vec<Uuid> = ids.projects.values().copied().collect();
        for project in lane_projects.iter().copied().chain(
            file.labels
                .iter()
                .map(|l| mapped(ws, "project", &l.project_id))
                .chain(file.modules.iter().map(|m| mapped(ws, "project", &m.project_id)))
                .chain(file.tasks.iter().map(|t| mapped(ws, "project", &t.project_id))),
        ) {
            if !all.contains(&project) {
                all.push(project);
            }
        }
        all.sort();
        all
    };
    // Lock what this import rewrites, in id order, then park every position in it.
    sqlx::query("SELECT 1 FROM project WHERE id = ANY($1) ORDER BY id FOR UPDATE")
        .bind(&touched)
        .execute(&mut *tx)
        .await?;
    for table in ["lane", "label", "module", "task"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE {table} SET position = '~' || id::text WHERE project_id = ANY($1)"
        )))
        .bind(&touched)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE pin SET position = '~' || id::text WHERE user_id = $1 AND project_id = ANY($2)")
        .bind(me)
        .bind(&touched)
        .execute(&mut *tx)
        .await?;

    // Lanes.
    for (lane, project) in file.lanes.iter().zip(&lane_projects) {
        let id = mapped(ws, "lane", &lane.id);
        sqlx::query(
            "INSERT INTO lane (id, project_id, name, status, position) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, status = EXCLUDED.status
             WHERE lane.project_id = EXCLUDED.project_id",
        )
        .bind(id)
        .bind(project)
        .bind(lane.name.trim())
        .bind(lane.status.as_str())
        .bind(parked(id))
        .execute(&mut *tx)
        .await?;
        summary.lanes += 1;
    }
    for &project in &touched {
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM lane WHERE project_id = $1")
            .bind(project)
            .fetch_one(&mut *tx)
            .await?;
        let backlog: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM lane WHERE project_id = $1 AND status = 'backlog')")
                .bind(project)
                .fetch_one(&mut *tx)
                .await?;
        // Files from before lanes get the default lanes; every project has a Backlog.
        let missing: Vec<(&str, TaskStatus)> = if count == 0 {
            DEFAULT_LANES.to_vec()
        } else if !backlog {
            vec![DEFAULT_LANES[0]]
        } else {
            Vec::new()
        };
        for (name, status) in missing {
            let id = Uuid::new_v5(&project, format!("default-lane:{}", status.as_str()).as_bytes());
            sqlx::query("INSERT INTO lane (id, project_id, name, status, position) VALUES ($1, $2, $3, $4, $5)")
                .bind(id)
                .bind(project)
                .bind(name)
                .bind(status.as_str())
                .bind(parked(id))
                .execute(&mut *tx)
                .await?;
        }
    }
    let file_lanes: HashMap<Uuid, (bool, i64)> = file
        .lanes
        .iter()
        .map(|l| (mapped(ws, "lane", &l.id), (l.status == TaskStatus::Backlog, l.sort_order)))
        .collect();
    respread(tx, "lane", &touched, &|id, status: &str| {
        // The Backlog first, then the file's lanes in its order, then the server's own.
        let backlog = status == "backlog";
        match file_lanes.get(&id) {
            Some((_, order)) => (!backlog, 0, *order),
            None => (!backlog, 1, 0),
        }
    })
    .await?;

    // Labels and modules.
    for label in &file.labels {
        let id = mapped(ws, "label", &label.id);
        let project = mapped(ws, "project", &label.project_id);
        sqlx::query(
            "INSERT INTO label (id, project_id, name, color, position) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, color = EXCLUDED.color
             WHERE label.project_id = EXCLUDED.project_id",
        )
        .bind(id)
        .bind(project)
        .bind(label.name.trim())
        .bind(non_empty_or(&label.color, "gray"))
        .bind(parked(id))
        .execute(&mut *tx)
        .await?;
        summary.labels += 1;
    }
    let file_labels: HashMap<Uuid, (i64, String)> =
        file.labels.iter().map(|l| (mapped(ws, "label", &l.id), (l.sort_order, l.name.trim().to_string()))).collect();
    respread_named(tx, "label", &touched, &file_labels).await?;
    for module in &file.modules {
        let id = mapped(ws, "module", &module.id);
        let project = mapped(ws, "project", &module.project_id);
        let name = module.name.trim();
        sqlx::query(
            "INSERT INTO module (id, project_id, name, description, position, search_norm) VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, description = EXCLUDED.description,
                 search_norm = EXCLUDED.search_norm
             WHERE module.project_id = EXCLUDED.project_id",
        )
        .bind(id)
        .bind(project)
        .bind(name)
        .bind(&module.description)
        .bind(parked(id))
        .bind(ob_shared::fold::fold(&format!("{name}\n{}", module.description)))
        .execute(&mut *tx)
        .await?;
        summary.modules += 1;
    }
    let file_modules: HashMap<Uuid, (i64, String)> =
        file.modules.iter().map(|m| (mapped(ws, "module", &m.id), (m.sort_order, m.name.trim().to_string()))).collect();
    respread_named(tx, "module", &touched, &file_modules).await?;

    // Tasks: numbered ones first, so the others get numbers above every number in use.
    let lanes: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT id, project_id, status, position FROM lane WHERE project_id = ANY($1) ORDER BY project_id, position",
    )
    .bind(&touched)
    .fetch_all(&mut *tx)
    .await?;
    let lane_by_id: HashMap<Uuid, (Uuid, TaskStatus)> = lanes
        .iter()
        .map(|(id, project, status, _)| (*id, (*project, TaskStatus::parse(status).unwrap_or(TaskStatus::Todo))))
        .collect();
    let modules: HashMap<Uuid, Uuid> =
        sqlx::query_as::<_, (Uuid, Uuid)>("SELECT id, project_id FROM module WHERE project_id = ANY($1)")
            .bind(&touched)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
    let labels: HashMap<Uuid, Uuid> =
        sqlx::query_as::<_, (Uuid, Uuid)>("SELECT id, project_id FROM label WHERE project_id = ANY($1)")
            .bind(&touched)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
    let mut numbers: HashMap<(Uuid, i64), Uuid> =
        sqlx::query_as::<_, (Uuid, i64, Uuid)>("SELECT project_id, number, id FROM task WHERE project_id = ANY($1)")
            .bind(&touched)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|(p, n, id)| ((p, n), id))
            .collect();
    let mut tasks: Vec<&legacy::Task> = file.tasks.iter().collect();
    tasks.sort_by_key(|t| t.number <= 0);
    let mut renumber = Vec::new();
    let mut placed_numbers: HashMap<Uuid, i64> = HashMap::new();
    for task in &tasks {
        let id = mapped(ws, "task", &task.id);
        let project = mapped(ws, "project", &task.project_id);
        if task.number > 0 && numbers.get(&(project, task.number)).is_none_or(|owner| *owner == id) {
            numbers.insert((project, task.number), id);
            placed_numbers.insert(id, task.number);
        } else {
            if task.number > 0 {
                summary.renumbered += 1;
            }
            renumber.push(id);
        }
    }
    // Keep the numbers an earlier import gave these tasks; take new ones for the rest.
    let mut next: HashMap<Uuid, i64> = HashMap::new();
    for &project in &touched {
        let top = numbers.keys().filter(|(p, _)| *p == project).map(|(_, n)| *n).max().unwrap_or(0);
        let stored: i64 = sqlx::query_scalar("SELECT next_number FROM project WHERE id = $1")
            .bind(project)
            .fetch_one(&mut *tx)
            .await?;
        next.insert(project, stored.max(top + 1));
    }
    for id in renumber {
        let task = tasks.iter().find(|t| mapped(ws, "task", &t.id) == id).expect("task");
        let project = mapped(ws, "project", &task.project_id);
        let existing = numbers.iter().find(|(_, owner)| **owner == id).map(|((_, n), _)| *n);
        let number = match existing {
            Some(n) => n,
            None => {
                let n = next[&project];
                next.insert(project, n + 1);
                numbers.insert((project, n), id);
                n
            }
        };
        placed_numbers.insert(id, number);
    }
    for (project, n) in &next {
        sqlx::query("UPDATE project SET next_number = $2 WHERE id = $1")
            .bind(project)
            .bind(n)
            .execute(&mut *tx)
            .await?;
    }
    let now = Utc::now();
    for task in &file.tasks {
        let id = mapped(ws, "task", &task.id);
        let project = mapped(ws, "project", &task.project_id);
        let own_lane = (!task.lane_id.is_empty()).then(|| mapped(ws, "lane", &task.lane_id));
        let lane = own_lane
            .filter(|l| lane_by_id.get(l).is_some_and(|(p, _)| *p == project))
            .or_else(|| {
                lanes.iter().find(|(_, p, s, _)| *p == project && s == task.status.as_str()).map(|(id, ..)| *id)
            })
            .or_else(|| lanes.iter().find(|(_, p, ..)| *p == project).map(|(id, ..)| *id))
            .expect("every project has lanes");
        let status = lane_by_id[&lane].1;
        let completed_at = match (task.status, status) {
            (TaskStatus::Done, TaskStatus::Done) => task.completed_at.and_then(millis).or(Some(now)),
            (_, TaskStatus::Done) => Some(now),
            _ => None,
        };
        let module =
            task.module_id.as_ref().map(|m| mapped(ws, "module", m)).filter(|m| modules.get(m) == Some(&project));
        let due = task
            .due_date
            .as_deref()
            .map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d"))
            .transpose()
            .map_err(|_| invalid(format!("Task '{}' has a due date that is not a date.", task.title)))?;
        let title = task.title.trim();
        sqlx::query(
            "INSERT INTO task (id, project_id, lane_id, number, title, notes, kind, priority, due_date, position,
                               module_id, created_by, created_at, completed_at, archived_at, search_norm)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, coalesce($13, now()), $14, $15, $16)
             ON CONFLICT (id) DO UPDATE SET lane_id = EXCLUDED.lane_id, number = EXCLUDED.number,
                 title = EXCLUDED.title, notes = EXCLUDED.notes,
                 notes_version = task.notes_version + (task.notes IS DISTINCT FROM EXCLUDED.notes)::int,
                 kind = EXCLUDED.kind, priority = EXCLUDED.priority, due_date = EXCLUDED.due_date,
                 module_id = EXCLUDED.module_id, completed_at = EXCLUDED.completed_at,
                 archived_at = EXCLUDED.archived_at, search_norm = EXCLUDED.search_norm, updated_at = now()
             WHERE task.project_id = EXCLUDED.project_id",
        )
        .bind(id)
        .bind(project)
        .bind(lane)
        .bind(placed_numbers[&id])
        .bind(title)
        .bind(&task.notes)
        .bind(task.kind.as_str())
        .bind(task.priority.as_str())
        .bind(due)
        .bind(parked(id))
        .bind(module)
        .bind(me)
        .bind(millis(task.created_at))
        .bind(completed_at)
        .bind(task.archived_at.and_then(millis))
        .bind(task_search_text(title, &task.notes))
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM task_label WHERE task_id = $1").bind(id).execute(&mut *tx).await?;
        let mut seen = HashSet::new();
        for label in task.label_ids.iter().map(|l| mapped(ws, "label", l)) {
            if labels.get(&label) == Some(&project) && seen.insert(label) {
                sqlx::query("INSERT INTO task_label (project_id, task_id, label_id) VALUES ($1, $2, $3)")
                    .bind(project)
                    .bind(id)
                    .bind(label)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        summary.tasks += 1;
    }
    let file_tasks: HashMap<Uuid, i64> = file.tasks.iter().map(|t| (mapped(ws, "task", &t.id), t.sort_order)).collect();
    respread(tx, "task", &touched, &|id, _| match file_tasks.get(&id) {
        Some(order) => (false, 0, *order),
        None => (false, 1, 0),
    })
    .await?;

    // History in the file replaces what the workspace had for those tasks.
    let with_history: HashSet<Uuid> = file.history.iter().map(|c| mapped(ws, "task", &c.task_id)).collect();
    let in_file: HashSet<Uuid> = file_tasks.keys().copied().collect();
    for task in with_history.iter().filter(|t| in_file.contains(t)) {
        sqlx::query("DELETE FROM task_change WHERE task_id = $1").bind(task).execute(&mut *tx).await?;
    }
    for change in &file.history {
        let task = mapped(ws, "task", &change.task_id);
        if in_file.contains(&task) {
            sqlx::query(
                "INSERT INTO task_change (task_id, actor_id, at, field, old_value, new_value)
                 VALUES ($1, NULL, coalesce($2, now()), $3, $4, $5)",
            )
            .bind(task)
            .bind(millis(change.at))
            .bind(&change.field)
            .bind(&change.old_value)
            .bind(&change.new_value)
            .execute(&mut *tx)
            .await?;
            summary.history += 1;
        }
    }

    // Pins become the importing person's.
    let mut file_pins: HashMap<Uuid, (i64, String)> = HashMap::new();
    for pin in &file.pins {
        let project = mapped(ws, "project", &pin.project_id);
        let Some(kind) = pin.pin_kind() else {
            summary.skipped_pins += 1;
            continue;
        };
        let item = mapped(ws, if kind == PinKind::Task { "task" } else { "module" }, &pin.item_id);
        let table = if kind == PinKind::Task { "task" } else { "module" };
        let in_project: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT 1 FROM {table} WHERE id = $1 AND project_id = $2)"
        )))
        .bind(item)
        .bind(project)
        .fetch_one(&mut *tx)
        .await?;
        if !in_project || !touched.contains(&project) {
            summary.skipped_pins += 1;
            continue;
        }
        let id = Uuid::new_v5(&me, format!("pin:{}", mapped(ws, "pin", &pin.id)).as_bytes());
        let column = if kind == PinKind::Task { "task_id" } else { "module_id" };
        sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM pin WHERE user_id = $1 AND {column} = $2 AND id <> $3")))
            .bind(me)
            .bind(item)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "INSERT INTO pin (id, workspace_id, user_id, project_id, kind, {column}, position)
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (id) DO NOTHING"
        )))
        .bind(id)
        .bind(ws)
        .bind(me)
        .bind(project)
        .bind(kind.as_str())
        .bind(item)
        .bind(parked(id))
        .execute(&mut *tx)
        .await?;
        file_pins.insert(id, (pin.sort_order, pin.id.clone()));
        summary.pins += 1;
    }
    let pins: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT id, project_id, position FROM pin WHERE user_id = $1 AND project_id = ANY($2)
         ORDER BY project_id, position COLLATE \"C\"",
    )
    .bind(me)
    .bind(&touched)
    .fetch_all(&mut *tx)
    .await?;
    let mut by_project: HashMap<Uuid, Vec<(Uuid, String)>> = HashMap::new();
    for (id, project, position) in pins {
        by_project.entry(project).or_default().push((id, position));
    }
    for (_, mut items) in by_project {
        items.sort_by(|(a, pa), (b, pb)| {
            let rank = |id: &Uuid, pos: &String| match file_pins.get(id) {
                Some((order, legacy)) => (0, *order, legacy.clone()),
                None => (1, 0, pos.clone()),
            };
            rank(a, pa).cmp(&rank(b, pb))
        });
        for ((id, _), key) in items.iter().zip(spread(items.len())) {
            sqlx::query("UPDATE pin SET position = $2 WHERE id = $1").bind(id).bind(key).execute(&mut *tx).await?;
        }
    }
    Ok(summary)
}

/// Spreads positions again in each container of `table` (lanes and labels and modules per
/// project, tasks per lane), sorted by `rank(id, status)` and then by the old position.
async fn respread(
    tx: &mut PgConnection,
    table: &str,
    projects: &[Uuid],
    rank: &(dyn Fn(Uuid, &str) -> (bool, u8, i64) + Sync),
) -> ApiResult<()> {
    let (container, status) = match table {
        "task" => ("lane_id", "''"),
        "lane" => ("project_id", "status"),
        _ => ("project_id", "''"),
    };
    let rows: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT id, {container}, {status}::text, position FROM {table} WHERE project_id = ANY($1)"
    )))
    .bind(projects)
    .fetch_all(&mut *tx)
    .await?;
    let mut groups: HashMap<Uuid, Vec<(Uuid, String, String)>> = HashMap::new();
    for (id, group, status, position) in rows {
        groups.entry(group).or_default().push((id, status, position));
    }
    for (_, mut items) in groups {
        items.sort_by(|a, b| (rank(a.0, &a.1), &a.2).cmp(&(rank(b.0, &b.1), &b.2)));
        for ((id, ..), key) in items.iter().zip(spread(items.len())) {
            sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {table} SET position = $2 WHERE id = $1")))
                .bind(id)
                .bind(key)
                .execute(&mut *tx)
                .await?;
        }
    }
    Ok(())
}

/// Labels and modules: the file's in its order (sort order, then name), then the server's own.
async fn respread_named(
    tx: &mut PgConnection,
    table: &str,
    projects: &[Uuid],
    file: &HashMap<Uuid, (i64, String)>,
) -> ApiResult<()> {
    let rows: Vec<(Uuid, Uuid, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT id, project_id, position FROM {table} WHERE project_id = ANY($1)"
    )))
    .bind(projects)
    .fetch_all(&mut *tx)
    .await?;
    let mut groups: HashMap<Uuid, Vec<(Uuid, String)>> = HashMap::new();
    for (id, project, position) in rows {
        groups.entry(project).or_default().push((id, position));
    }
    for (_, mut items) in groups {
        let rank = |id: &Uuid, pos: &String| match file.get(id) {
            Some((order, name)) => (0, *order, name.clone()),
            None => (1, 0, pos.clone()),
        };
        items.sort_by_key(|(id, pos)| rank(id, pos));
        for ((id, _), key) in items.iter().zip(spread(items.len())) {
            sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE {table} SET position = $2 WHERE id = $1")))
                .bind(id)
                .bind(key)
                .execute(&mut *tx)
                .await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_ids_map_to_the_same_uuid_in_a_workspace_and_differ_across_workspaces() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        assert_eq!(mapped(a, "task", "t1"), mapped(a, "task", "t1"));
        assert_ne!(mapped(a, "task", "t1"), mapped(b, "task", "t1"));
        assert_ne!(mapped(a, "task", "x"), mapped(a, "lane", "x"));
        assert!(parked(a).starts_with('~'), "outside the key alphabet, so it never meets a real key");
    }
}
