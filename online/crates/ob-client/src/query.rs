//! What the screens show, computed from the shown snapshot. Pure functions, so the rules behind
//! each screen (what counts as overdue, who can be assigned, what search finds) are tested here.
use chrono::{DateTime, Days, NaiveDate, Utc};
use ob_shared::access::{Level, Person, ProjectFacts, project_level};
use ob_shared::fold::fold;
use ob_shared::model::{Priority, ProjectRole, TaskStatus, Visibility, WorkspaceRole};
use ob_shared::records::{
    InviteRecord, LabelRecord, LaneRecord, ModuleRecord, PersonRecord, PinRecord, ProjectRecord, Snapshot, TaskRecord,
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

/// The level without an archive's cap: what someone may do once the project is unarchived.
/// Archiving doesn't take anyone's work items away; losing this level does.
pub fn lasting_level_of(snap: &Snapshot, person: Uuid, project: Uuid) -> Level {
    let (Some(p), Some(proj)) = (snap.people.get(&person), snap.projects.get(&project)) else { return Level::None };
    let project_role =
        snap.project_members.iter().find(|m| m.project_id == project && m.user_id == person).map(|m| m.role);
    project_level(
        Person { role: p.role, deactivated: p.deactivated, project_role },
        ProjectFacts { visibility: proj.visibility, archived: false },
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

/// How much finished work Done lanes show (Settings, Board; the Display menu).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoneWindow {
    Week,
    Month,
    #[default]
    All,
}

impl DoneWindow {
    pub const ALL: [DoneWindow; 3] = [DoneWindow::Week, DoneWindow::Month, DoneWindow::All];

    /// Work finished before this is hidden; `None` shows it all.
    pub fn since(self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            DoneWindow::Week => Some(now - chrono::Duration::days(7)),
            DoneWindow::Month => Some(now - chrono::Duration::days(30)),
            DoneWindow::All => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            DoneWindow::Week => "Last 7 days",
            DoneWindow::Month => "Last 30 days",
            DoneWindow::All => "All work items",
        }
    }
}

pub struct LaneView<'a> {
    pub lane: &'a LaneRecord,
    /// Cards in the lane before filtering.
    pub total: usize,
    pub cards: Vec<&'a TaskRecord>,
    /// Finished work the done window hides, of the cards the filters let through.
    pub hidden: usize,
}

/// The project's board: its lanes in order with their cards in order, archived cards left out.
/// Done lanes leave out work finished before `done_since` (work with no finish time stays).
pub fn board<'a>(
    snap: &'a Snapshot,
    project: Uuid,
    filter: &Filter,
    done_since: Option<DateTime<Utc>>,
) -> Vec<LaneView<'a>> {
    lanes(snap, project)
        .into_iter()
        .map(|lane| {
            let mut all: Vec<&TaskRecord> =
                snap.tasks.values().filter(|t| t.lane_id == lane.id && t.archived_at.is_none()).collect();
            by_position(&mut all, |t| &t.position);
            let total = all.len();
            let matching: Vec<&TaskRecord> = all.into_iter().filter(|t| filter.matches(snap.me, t)).collect();
            let old = |t: &TaskRecord| {
                lane.status == TaskStatus::Done
                    && done_since.is_some_and(|since| t.completed_at.is_some_and(|at| at < since))
            };
            let hidden = matching.iter().filter(|t| old(t)).count();
            let cards = matching.into_iter().filter(|t| !old(t)).collect();
            LaneView { lane, total, cards, hidden }
        })
        .collect()
}

/// A project's Overview: the Mac app's numbers, with the prototype's per lane and per person.
pub struct Overview<'a> {
    /// Work items that are not archived.
    pub total: usize,
    pub open: usize,
    pub in_progress: usize,
    pub overdue: usize,
    pub done: usize,
    /// Done, in progress, to do, backlog: the progress bar's parts.
    pub by_status: Vec<(TaskStatus, usize)>,
    /// Done out of all, rounded to a whole percent (the Mac app's).
    pub percent_done: u32,
    /// Open work due within 7 days, overdue work too, soonest first; at most 8.
    pub due_soon: Vec<&'a TaskRecord>,
    /// Finished work, last finished first; at most 8.
    pub recently_completed: Vec<&'a TaskRecord>,
    /// Each lane with its work items.
    pub per_lane: Vec<(&'a LaneRecord, usize)>,
    /// Each person who can be assigned, with their open work.
    pub per_person: Vec<(&'a PersonRecord, usize)>,
    /// Each label: done, all.
    pub labels: Vec<(&'a LabelRecord, usize, usize)>,
    /// Each module: done, all.
    pub modules: Vec<(&'a ModuleRecord, usize, usize)>,
}

/// How many work items the Overview's lists show.
pub const OVERVIEW_LIST: usize = 8;

pub fn overview(snap: &Snapshot, project: Uuid, today: NaiveDate) -> Overview<'_> {
    let tasks: Vec<&TaskRecord> =
        snap.tasks.values().filter(|t| t.project_id == project && t.archived_at.is_none()).collect();
    let is_done = |t: &TaskRecord| status(snap, t) == TaskStatus::Done;
    let open: Vec<&TaskRecord> = tasks.iter().copied().filter(|t| !is_done(t)).collect();
    let count = |s: TaskStatus| tasks.iter().filter(|t| status(snap, t) == s).count();
    let done = tasks.len() - open.len();
    let horizon = today.checked_add_days(Days::new(7)).unwrap_or(today);
    let mut due_soon: Vec<&TaskRecord> =
        open.iter().copied().filter(|t| t.due_date.is_some_and(|d| d <= horizon)).collect();
    due_soon.sort_by(|a, b| {
        a.due_date.cmp(&b.due_date).then(a.created_at.cmp(&b.created_at)).then(a.number.cmp(&b.number))
    });
    due_soon.truncate(OVERVIEW_LIST);
    let mut recently_completed: Vec<&TaskRecord> = tasks.iter().copied().filter(|t| is_done(t)).collect();
    recently_completed.sort_by(|a, b| b.completed_at.cmp(&a.completed_at).then(b.number.cmp(&a.number)));
    recently_completed.truncate(OVERVIEW_LIST);
    let progress = |of: &dyn Fn(&TaskRecord) -> bool| {
        let all: Vec<&&TaskRecord> = tasks.iter().filter(|t| of(t)).collect();
        (all.iter().filter(|t| is_done(t)).count(), all.len())
    };
    Overview {
        total: tasks.len(),
        open: open.len(),
        in_progress: count(TaskStatus::Doing),
        overdue: open.iter().filter(|t| t.due_date.is_some_and(|d| d < today)).count(),
        done,
        by_status: [TaskStatus::Done, TaskStatus::Doing, TaskStatus::Todo, TaskStatus::Backlog]
            .into_iter()
            .map(|s| (s, count(s)))
            .collect(),
        percent_done: if tasks.is_empty() { 0 } else { ((done * 200 + tasks.len()) / (tasks.len() * 2)) as u32 },
        due_soon,
        recently_completed,
        per_lane: lanes(snap, project)
            .into_iter()
            .map(|l| (l, tasks.iter().filter(|t| t.lane_id == l.id).count()))
            .collect(),
        per_person: assignable(snap, project)
            .into_iter()
            .map(|p| (p, open.iter().filter(|t| t.assignee_id == Some(p.id)).count()))
            .collect(),
        labels: labels(snap, project)
            .into_iter()
            .map(|l| {
                let (d, n) = progress(&|t| t.label_ids.contains(&l.id));
                (l, d, n)
            })
            .collect(),
        modules: modules(snap, project)
            .into_iter()
            .map(|m| {
                let (d, n) = progress(&|t| t.module_id == Some(m.id));
                (m, d, n)
            })
            .collect(),
    }
}

/// The owner and admins import an OpenBoard file into the workspace.
pub fn can_import(snap: &Snapshot) -> bool {
    my_role(snap).is_some_and(WorkspaceRole::is_staff)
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
    pins.sort_by(|a, b| {
        order(a.project_id)
            .cmp(order(b.project_id))
            .then(a.project_id.cmp(&b.project_id))
            .then(a.position.cmp(&b.position))
    });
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

/// The person's pins they can still see, by project in the workspace's order (Pinned), each
/// project's in their own order.
pub fn pinned_by_project(snap: &Snapshot) -> Vec<(&ProjectRecord, Vec<(&PinRecord, Pinned<'_>)>)> {
    let mut groups: Vec<(&ProjectRecord, Vec<(&PinRecord, Pinned<'_>)>)> = Vec::new();
    for (pin, item) in pinned(snap) {
        let Some(project) = snap.projects.get(&pin.project_id) else { continue };
        match groups.last_mut() {
            Some((p, pins)) if p.id == project.id => pins.push((pin, item)),
            _ => groups.push((project, vec![(pin, item)])),
        }
    }
    groups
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

// --- Members and access (M3) ---

/// Everyone this person can see, by name: the Members screen's rows.
pub fn members(snap: &Snapshot) -> Vec<&PersonRecord> {
    let mut v: Vec<&PersonRecord> = snap.people.values().collect();
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    v
}

/// People who are not deactivated.
pub fn active_count(snap: &Snapshot) -> usize {
    snap.people.values().filter(|p| !p.deactivated).count()
}

/// The projects (not archived) someone can see, in sidebar order, as far as this person knows.
pub fn projects_of(snap: &Snapshot, person: Uuid) -> Vec<&ProjectRecord> {
    let mut v: Vec<&ProjectRecord> = snap
        .projects
        .values()
        .filter(|p| p.archived_at.is_none() && level_of(snap, person, p.id) > Level::None)
        .collect();
    by_position(&mut v, |p| &p.position);
    v
}

/// Invites that still work, newest first.
pub fn open_invites(snap: &Snapshot, now: DateTime<Utc>) -> Vec<&InviteRecord> {
    let mut v: Vec<&InviteRecord> = snap.invites.values().filter(|i| i.is_open(now)).collect();
    v.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
    v
}

/// Why someone has the level they have in a project (the access tab's "Why" column).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Deactivated,
    Owner,
    Admin,
    ProjectRole,
    GuestNotAdded,
    OpenProject,
    MemberNotAdded,
}

impl Why {
    pub fn text(self) -> &'static str {
        match self {
            Why::Deactivated => "Deactivated",
            Why::Owner => "Workspace owner",
            Why::Admin => "Workspace admin",
            Why::ProjectRole => "Project role",
            Why::GuestNotAdded => "Guest, not added",
            Why::OpenProject => "Member, open project",
            Why::MemberNotAdded => "Member, not added",
        }
    }
}

/// One person in a project's access tab.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessRow<'a> {
    pub person: &'a PersonRecord,
    pub why: Why,
    /// Their row in the project's member list.
    pub role: Option<ProjectRole>,
    pub level: Level,
}

/// Everyone this person can see, with what they can do in `project` and why.
pub fn access_rows(snap: &Snapshot, project: Uuid) -> Vec<AccessRow<'_>> {
    let open = snap.projects.get(&project).is_some_and(|p| p.visibility == Visibility::Open);
    members(snap)
        .into_iter()
        .map(|person| {
            let role = project_role(snap, project, person.id);
            let why = if person.deactivated {
                Why::Deactivated
            } else if person.role == WorkspaceRole::Owner {
                Why::Owner
            } else if person.role == WorkspaceRole::Admin {
                Why::Admin
            } else if role.is_some() {
                Why::ProjectRole
            } else if person.role == WorkspaceRole::Guest {
                Why::GuestNotAdded
            } else if open {
                Why::OpenProject
            } else {
                Why::MemberNotAdded
            };
            AccessRow { person, why, role, level: level_of(snap, person.id, project) }
        })
        .collect()
}

pub fn project_role(snap: &Snapshot, project: Uuid, person: Uuid) -> Option<ProjectRole> {
    snap.project_members.iter().find(|m| m.project_id == project && m.user_id == person).map(|m| m.role)
}

/// Who can be added to a project: active, not in it yet, and not the owner or an admin (they
/// manage every project already).
pub fn addable(snap: &Snapshot, project: Uuid) -> Vec<&PersonRecord> {
    members(snap)
        .into_iter()
        .filter(|p| !p.deactivated && !p.role.is_staff() && project_role(snap, project, p.id).is_none())
        .collect()
}
