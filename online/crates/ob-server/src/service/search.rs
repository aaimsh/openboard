//! Cmd-K search over what the person can see: active projects, their modules and open or done
//! (not archived) tasks. Access is filtered in SQL; scoring is the shared table over folded text.
use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use chrono::{DateTime, Utc};
use ob_shared::fold::fold;
use ob_shared::records::{ModuleRecord, ProjectRecord, TaskRecord};
use ob_shared::search::score::{MAX_OTHER_RESULTS, TaskText, module_matches, project_matches, query_words, score_task};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::access::visible_projects;
use crate::auth::{Member, Session};
use crate::error::ApiResult;
use crate::repo;
use crate::state::AppState;

#[derive(Deserialize)]
pub struct SearchQuery {
    pub q: String,
    #[serde(default)]
    pub limit: Option<u32>,
}

#[derive(Serialize, Default)]
pub struct SearchResults {
    pub projects: Vec<ProjectRecord>,
    pub tasks: Vec<TaskRecord>,
    pub modules: Vec<ModuleRecord>,
}

type TaskRow = (Uuid, Uuid, i64, String, String, Option<Uuid>, String, DateTime<Utc>, Vec<String>);

pub async fn search(
    State(state): State<AppState>,
    session: Session,
    Path(ws): Path<Uuid>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<SearchResults>> {
    let me = Member::load(&state, session, ws).await?;
    let words = query_words(&q.q);
    if words.is_empty() {
        return Ok(Json(SearchResults::default()));
    }
    let limit = q.limit.unwrap_or(20).clamp(1, 100) as usize;
    let mut conn = state.pool.acquire().await?;
    let visible: Vec<Uuid> = visible_projects(&mut conn, ws, me.user_id).await?.into_iter().map(|(id, _)| id).collect();
    let projects: Vec<ProjectRecord> =
        repo::projects(&mut conn, &visible).await?.into_iter().filter(|p| p.archived_at.is_none()).collect();
    let active: Vec<Uuid> = projects.iter().map(|p| p.id).collect();
    let folded: HashMap<Uuid, (String, String)> =
        projects.iter().map(|p| (p.id, (fold(&p.name), fold(&p.key)))).collect();

    let mut results = SearchResults::default();
    for p in &projects {
        let (name, key) = &folded[&p.id];
        if project_matches(&words, name, key, &fold(&p.notes)) && results.projects.len() < MAX_OTHER_RESULTS {
            results.projects.push(p.clone());
        }
    }
    let modules = repo::modules(&mut conn, &active).await?;
    let module_names: HashMap<Uuid, String> = modules.iter().map(|m| (m.id, fold(&m.name))).collect();
    for m in &modules {
        let (name, key) = &folded[&m.project_id];
        if module_matches(&words, &fold(&format!("{} {}", m.name, m.description)), name, key)
            && results.modules.len() < MAX_OTHER_RESULTS
        {
            results.modules.push(m.clone());
        }
    }

    let rows: Vec<TaskRow> = sqlx::query_as(
        "SELECT t.id, t.project_id, t.number, t.title, t.notes, t.module_id, l.status, t.created_at,
                coalesce((SELECT array_agg(lb.name) FROM task_label tl JOIN label lb ON lb.id = tl.label_id WHERE tl.task_id = t.id), '{}')
         FROM task t JOIN lane l ON l.id = t.lane_id
         WHERE t.project_id = ANY($1) AND t.archived_at IS NULL",
    )
    .bind(&active)
    .fetch_all(&mut *conn)
    .await?;
    let mut scored: Vec<(i64, DateTime<Utc>, i64, Uuid)> = Vec::new();
    for (id, project, number, title, notes, module, status, created_at, labels) in rows {
        let (pname, pkey) = &folded[&project];
        let task_id = format!("{pkey}-{number}");
        let title = fold(&title);
        let notes = fold(&notes);
        let labels: Vec<String> = labels.iter().map(|l| fold(l)).collect();
        let text = TaskText {
            id: &task_id,
            title: &title,
            notes: &notes,
            labels: labels.iter().map(String::as_str).collect(),
            module: module.and_then(|m| module_names.get(&m)).map(String::as_str),
            project_name: pname,
            project_key: pkey,
            done: status == "done",
        };
        if let Some(score) = score_task(&words, &text) {
            scored.push((score, created_at, number, id));
        }
    }
    // Higher score first; then newer; tasks made at the same moment by their number, which only grows.
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    let ids: Vec<Uuid> = scored.iter().take(limit).map(|s| s.3).collect();
    let mut tasks: HashMap<Uuid, TaskRecord> =
        repo::tasks_by_id(&mut conn, &ids).await?.into_iter().map(|t| (t.id, t)).collect();
    results.tasks = ids.iter().filter_map(|id| tasks.remove(id)).collect();
    Ok(Json(results))
}
