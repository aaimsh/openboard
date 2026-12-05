//! What the screens show, computed from the shown snapshot. Pure functions, so the rules behind
//! each screen (what counts as overdue, who can be assigned, what search finds) are tested here.
use chrono::{Days, NaiveDate};
use ob_shared::access::{Level, Person, ProjectFacts, project_level};
use ob_shared::fold::fold;
use ob_shared::model::{Priority, TaskStatus, WorkspaceRole};
use ob_shared::records::{
    LabelRecord, LaneRecord, ModuleRecord, PersonRecord, PinRecord, ProjectRecord, Snapshot, TaskRecord,
};
use ob_shared::search::score::{MAX_OTHER_RESULTS, TaskText, module_matches, project_matches, query_words, score_task};
use uuid::Uuid;

pub fn me(snap: &Snapshot) -> Option<&PersonRecord> {
    snap.people.get(&snap.me)
}

pub fn my_role(snap: &Snapshot) -> Option<WorkspaceRole> {
    me(snap).map(|p| p.role)
}

/// `person`'s level in `project`, by the one access rule.
pub fn level_of(snap: &Snapshot, person: Uuid, project: Uuid) -> Level {
    let (Some(p), Some(proj)) = (snap.people.get(&person), snap.projects.get(&project)) else { return Level::None };
    let project_role =
        snap.project_members.iter().find(|m| m.project_id == project && m.user_id == person).map(|m| m.role);
    project_level(
        Person { role: p.role, deactivated: p.deactivated, project_role },
        ProjectFacts { visibility: proj.visibility, archived: proj.archived_at.is_some() },
    )
}

/// The signed-in person's level in `project`.
pub fn level(snap: &Snapshot, project: Uuid) -> Level {
    level_of(snap, snap.me, project)
}

fn by_position<T>(items: &mut [&T], pos: impl Fn(&T) -> &str) {
    items.sort_by(|a, b| pos(a).cmp(pos(b)));
}

/// Projects the person can see, in sidebar order: active ones, then archived ones.
pub fn projects(snap: &Snapshot) -> (Vec<&ProjectRecord>, Vec<&ProjectRecord>) {
    let mut all: Vec<&ProjectRecord> = snap.projects.values().filter(|p| level(snap, p.id) > Level::None).collect();
    by_position(&mut all, |p| &p.position);
    all.into_iter().partition(|p| p.archived_at.is_none())
}

pub fn lanes(snap: &Snapshot, project: Uuid) -> Vec<&LaneRecord> {
    let mut v: Vec<&LaneRecord> = snap.lanes.values().filter(|l| l.project_id == project).collect();
    by_position(&mut v, |l| &l.position);
    v
}

pub fn labels(snap: &Snapshot, project: Uuid) -> Vec<&LabelRecord> {
    let mut v: Vec<&LabelRecord> = snap.labels.values().filter(|l| l.project_id == project).collect();
    by_position(&mut v, |l| &l.position);
    v
}

pub fn modules(snap: &Snapshot, project: Uuid) -> Vec<&ModuleRecord> {
    let mut v: Vec<&ModuleRecord> = snap.modules.values().filter(|l| l.project_id == project).collect();
    by_position(&mut v, |l| &l.position);
    v
}

pub fn status(snap: &Snapshot, task: &TaskRecord) -> TaskStatus {
    snap.lanes.get(&task.lane_id).map(|l| l.status).unwrap_or(TaskStatus::Todo)
}

/// `WEB-12`; a task the server has not numbered yet shows `WEB-…`.
pub fn task_ref(snap: &Snapshot, task: &TaskRecord) -> String {
    let key = snap.projects.get(&task.project_id).map(|p| p.key.as_str()).unwrap_or("?");
    if task.number > 0 { format!("{key}-{}", task.number) } else { format!("{key}-…") }
}

pub fn is_open(snap: &Snapshot, task: &TaskRecord) -> bool {
    task.archived_at.is_none() && status(snap, task) != TaskStatus::Done
}

pub fn is_overdue(snap: &Snapshot, task: &TaskRecord, today: NaiveDate) -> bool {
    is_open(snap, task) && task.due_date.is_some_and(|d| d < today)
}

/// People who can be assigned in `project`: not deactivated, and able to edit it.
pub fn assignable(snap: &Snapshot, project: Uuid) -> Vec<&PersonRecord> {
    let mut v: Vec<&PersonRecord> =
        snap.people.values().filter(|p| !p.deactivated && level_of(snap, p.id, project) >= Level::Edit).collect();
    v.sort_by_key(|p| p.name.to_lowercase());
    v
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AssigneeFilter {
    #[default]
    Anyone,
    Me,
    Unassigned,
    Person(Uuid),
}

/// The board's filters. Empty matches everything.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub assignee: AssigneeFilter,
    pub label: Option<Uuid>,
    pub module: Option<Uuid>,
    pub priority: Option<Priority>,
}

impl Filter {
    pub fn is_empty(&self) -> bool {
        *self == Filter::default()
    }

    pub fn matches(&self, me: Uuid, t: &TaskRecord) -> bool {
        let assignee = match self.assignee {
            AssigneeFilter::Anyone => true,
            AssigneeFilter::Me => t.assignee_id == Some(me),
            AssigneeFilter::Unassigned => t.assignee_id.is_none(),
            AssigneeFilter::Person(p) => t.assignee_id == Some(p),
        };
        assignee
            && self.label.is_none_or(|l| t.label_ids.contains(&l))
            && self.module.is_none_or(|m| t.module_id == Some(m))
            && self.priority.is_none_or(|p| t.priority == p)
    }
}

pub struct LaneView<'a> {
    pub lane: &'a LaneRecord,
    /// Cards in the lane before filtering.
    pub total: usize,
    pub cards: Vec<&'a TaskRecord>,
}

/// The project's board: its lanes in order with their cards in order, archived cards left out.
pub fn board<'a>(snap: &'a Snapshot, project: Uuid, filter: &Filter) -> Vec<LaneView<'a>> {
    lanes(snap, project)
        .into_iter()
        .map(|lane| {
            let mut all: Vec<&TaskRecord> =
                snap.tasks.values().filter(|t| t.lane_id == lane.id && t.archived_at.is_none()).collect();
            by_position(&mut all, |t| &t.position);
            let total = all.len();
            let cards = all.into_iter().filter(|t| filter.matches(snap.me, t)).collect();
            LaneView { lane, total, cards }
        })
        .collect()
}

/// A project's archived tasks, most recently archived first.
pub fn archived_tasks(snap: &Snapshot, project: Uuid) -> Vec<&TaskRecord> {
    let mut v: Vec<&TaskRecord> =
        snap.tasks.values().filter(|t| t.project_id == project && t.archived_at.is_some()).collect();
    v.sort_by(|a, b| b.archived_at.cmp(&a.archived_at).then(b.number.cmp(&a.number)));
    v
}

fn active_project(snap: &Snapshot, project: Uuid) -> bool {
    snap.projects.get(&project).is_some_and(|p| p.archived_at.is_none()) && level(snap, project) > Level::None
}

fn sort_by_due(v: &mut [&TaskRecord]) {
    v.sort_by(|a, b| a.due_date.cmp(&b.due_date).then(a.created_at.cmp(&b.created_at)));
}

/// Open work assigned to the signed-in person, in active projects, soonest due first.
pub fn assigned_to_me(snap: &Snapshot) -> Vec<&TaskRecord> {
    let mut v: Vec<&TaskRecord> = snap
        .tasks
        .values()
        .filter(|t| t.assignee_id == Some(snap.me) && is_open(snap, t) && active_project(snap, t.project_id))
        .collect();
    v.sort_by(|a, b| match (a.due_date, b.due_date) {
        (Some(x), Some(y)) => x.cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => b.updated_at.cmp(&a.updated_at),
    });
    v
}

pub struct ProjectProgress<'a> {
    pub project: &'a ProjectRecord,
    pub level: Level,
    pub open: usize,
    /// Done out of all non-archived, rounded down to a whole percent.
    pub percent: u32,
}

pub struct Home<'a> {
    pub assigned: Vec<&'a TaskRecord>,
    pub overdue: Vec<&'a TaskRecord>,
    pub due_this_week: Vec<&'a TaskRecord>,
    pub in_progress: Vec<&'a TaskRecord>,
    pub projects: Vec<ProjectProgress<'a>>,
}

/// Home: the person's work and every active project they can see. "This week" is today and the
/// next 7 days.
pub fn home(snap: &Snapshot, today: NaiveDate) -> Home<'_> {
    let open: Vec<&TaskRecord> =
        snap.tasks.values().filter(|t| is_open(snap, t) && active_project(snap, t.project_id)).collect();
    let week_end = today.checked_add_days(Days::new(7)).unwrap_or(today);
    let mut overdue: Vec<&TaskRecord> =
        open.iter().copied().filter(|t| t.due_date.is_some_and(|d| d < today)).collect();
    sort_by_due(&mut overdue);
    let mut due_this_week: Vec<&TaskRecord> =
        open.iter().copied().filter(|t| t.due_date.is_some_and(|d| d >= today && d <= week_end)).collect();
    sort_by_due(&mut due_this_week);
    let mut in_progress: Vec<&TaskRecord> =
        open.iter().copied().filter(|t| status(snap, t) == TaskStatus::Doing).collect();
    in_progress.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    let projects = projects(snap)
        .0
        .into_iter()
        .map(|p| {
            let tasks: Vec<&TaskRecord> =
                snap.tasks.values().filter(|t| t.project_id == p.id && t.archived_at.is_none()).collect();
            let done = tasks.iter().filter(|t| status(snap, t) == TaskStatus::Done).count();
            let percent = if tasks.is_empty() { 0 } else { (done * 100 / tasks.len()) as u32 };
            ProjectProgress { project: p, level: level(snap, p.id), open: tasks.len() - done, percent }
        })
        .collect();
    Home { assigned: assigned_to_me(snap), overdue, due_this_week, in_progress, projects }
}

pub enum Pinned<'a> {
    Task(&'a TaskRecord),
    Module(&'a ModuleRecord),
}

/// The person's pins they can still see, by project order then pin order.
pub fn pinned(snap: &Snapshot) -> Vec<(&PinRecord, Pinned<'_>)> {
    let order = |p: Uuid| snap.projects.get(&p).map(|x| x.position.as_str()).unwrap_or("~");
    let mut pins: Vec<&PinRecord> = snap.pins.values().filter(|p| level(snap, p.project_id) > Level::None).collect();
    pins.sort_by(|a, b| order(a.project_id).cmp(order(b.project_id)).then(a.position.cmp(&b.position)));
    pins.into_iter()
        .filter_map(|p| {
            let item = match p.kind {
                ob_shared::model::PinKind::Task => {
                    snap.tasks.get(&p.item_id).filter(|t| t.archived_at.is_none()).map(Pinned::Task)
                }
                ob_shared::model::PinKind::Module => snap.modules.get(&p.item_id).map(Pinned::Module),
            }?;
            Some((p, item))
        })
        .collect()
}

pub fn pin_of(snap: &Snapshot, item: Uuid) -> Option<&PinRecord> {
    snap.pins.values().find(|p| p.item_id == item)
}

#[derive(Default)]
pub struct SearchResults<'a> {
    pub projects: Vec<&'a ProjectRecord>,
    pub tasks: Vec<&'a TaskRecord>,
    pub modules: Vec<&'a ModuleRecord>,
}

impl SearchResults<'_> {
    pub fn is_empty(&self) -> bool {
        self.projects.is_empty() && self.tasks.is_empty() && self.modules.is_empty()
    }
}

/// The ⌘K search over what this person can see, with the Mac app's scoring and Arabic folding.
/// Archived tasks and projects are left out.
pub fn search<'a>(snap: &'a Snapshot, query: &str, task_limit: usize) -> SearchResults<'a> {
    let words = query_words(query);
    if words.is_empty() {
        return SearchResults::default();
    }
    let visible: Vec<&ProjectRecord> = projects(snap).0;
    let mut out = SearchResults::default();
    for p in &visible {
        if project_matches(&words, &fold(&p.name), &fold(&p.key), &fold(&p.notes))
            && out.projects.len() < MAX_OTHER_RESULTS
        {
            out.projects.push(p);
        }
    }
    let mut scored: Vec<(i64, &TaskRecord)> = Vec::new();
    for t in snap.tasks.values().filter(|t| t.archived_at.is_none()) {
        let Some(p) = visible.iter().find(|p| p.id == t.project_id) else { continue };
        let id = fold(&task_ref(snap, t));
        let title = fold(&t.title);
        let notes = fold(&t.notes);
        let labels: Vec<String> =
            t.label_ids.iter().filter_map(|l| snap.labels.get(l)).map(|l| fold(&l.name)).collect();
        let module = t.module_id.and_then(|m| snap.modules.get(&m)).map(|m| fold(&m.name));
        let (pname, pkey) = (fold(&p.name), fold(&p.key));
        let text = TaskText {
            id: &id,
            title: &title,
            notes: &notes,
            labels: labels.iter().map(String::as_str).collect(),
            module: module.as_deref(),
            project_name: &pname,
            project_key: &pkey,
            done: status(snap, t) == TaskStatus::Done,
        };
        if let Some(score) = score_task(&words, &text) {
            scored.push((score, t));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.updated_at.cmp(&a.1.updated_at)));
    out.tasks = scored.into_iter().take(task_limit).map(|x| x.1).collect();
    for m in snap.modules.values() {
        let Some(p) = visible.iter().find(|p| p.id == m.project_id) else { continue };
        let text = fold(&format!("{}\n{}", m.name, m.description));
        if module_matches(&words, &text, &fold(&p.name), &fold(&p.key)) && out.modules.len() < MAX_OTHER_RESULTS {
            out.modules.push(m);
        }
    }
    out
}

/// Initials for an avatar: the first letter of the first two words.
pub fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect()
}
