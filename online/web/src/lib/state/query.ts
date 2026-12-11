// What the screens show, computed from the shown snapshot (ob_client::query). Pure functions, so
// the rules behind each screen (what counts as overdue, who can be assigned, what search finds)
// are tested here.
//
// Rust reads its maps in id order and sorts stably, so records that tie keep id order; these
// sorts end with the id for the same order.
import type { InviteRecord } from '../types/InviteRecord'
import type { LabelRecord } from '../types/LabelRecord'
import type { LaneRecord } from '../types/LaneRecord'
import type { ModuleRecord } from '../types/ModuleRecord'
import type { PersonRecord } from '../types/PersonRecord'
import type { PinRecord } from '../types/PinRecord'
import type { Priority } from '../types/Priority'
import type { ProjectRecord } from '../types/ProjectRecord'
import type { ProjectRole } from '../types/ProjectRole'
import type { Snapshot } from '../types/Snapshot'
import type { TaskRecord } from '../types/TaskRecord'
import type { TaskStatus } from '../types/TaskStatus'
import type { WorkspaceRole } from '../types/WorkspaceRole'
import { Level, projectLevel } from './access'
import { fold } from './fold'
import { MAX_OTHER_RESULTS, moduleMatches, projectMatches, queryWords, scoreTask } from './score'
import { compareAscii, compareText, words } from './text'
import { addDays, compareMaybeTimes, compareTimes } from './time'

export function me(snap: Snapshot): PersonRecord | undefined {
  return snap.people[snap.me]
}

export function myRole(snap: Snapshot): WorkspaceRole | undefined {
  return me(snap)?.role
}

function projectRoleOf(snap: Snapshot, project: string, person: string) {
  return snap.project_members.find((m) => m.project_id === project && m.user_id === person)?.role ?? null
}

/** `person`'s level in `project`, by the one access rule. */
export function levelOf(snap: Snapshot, person: string, project: string): Level {
  const p = snap.people[person]
  const proj = snap.projects[project]
  if (p === undefined || proj === undefined) return Level.None
  return projectLevel(
    { role: p.role, deactivated: p.deactivated, projectRole: projectRoleOf(snap, project, person) },
    { visibility: proj.visibility, archived: proj.archived_at !== null },
  )
}

/** The level without an archive's cap: what someone may do once the project is unarchived.
 * Archiving doesn't take anyone's work items away; losing this level does. */
export function lastingLevelOf(snap: Snapshot, person: string, project: string): Level {
  const p = snap.people[person]
  const proj = snap.projects[project]
  if (p === undefined || proj === undefined) return Level.None
  return projectLevel(
    { role: p.role, deactivated: p.deactivated, projectRole: projectRoleOf(snap, project, person) },
    { visibility: proj.visibility, archived: false },
  )
}

/** The signed-in person's level in `project`. */
export function level(snap: Snapshot, project: string): Level {
  return levelOf(snap, snap.me, project)
}

type Placed = { id: string; position: string }

function byPosition<T extends Placed>(records: T[]): T[] {
  return records.sort((a, b) => compareAscii(a.position, b.position) || compareAscii(a.id, b.id))
}

/** Projects the person can see, in sidebar order: active ones, then archived ones. */
export function projects(snap: Snapshot): [ProjectRecord[], ProjectRecord[]] {
  const all = byPosition(Object.values(snap.projects).filter((p) => level(snap, p.id) > Level.None))
  return [all.filter((p) => p.archived_at === null), all.filter((p) => p.archived_at !== null)]
}

export function lanes(snap: Snapshot, project: string): LaneRecord[] {
  return byPosition(Object.values(snap.lanes).filter((l) => l.project_id === project))
}

export function labels(snap: Snapshot, project: string): LabelRecord[] {
  return byPosition(Object.values(snap.labels).filter((l) => l.project_id === project))
}

export function modules(snap: Snapshot, project: string): ModuleRecord[] {
  return byPosition(Object.values(snap.modules).filter((m) => m.project_id === project))
}

export function status(snap: Snapshot, task: TaskRecord): TaskStatus {
  return snap.lanes[task.lane_id]?.status ?? 'todo'
}

/** `WEB-12`; a work item the server has not numbered yet shows `WEB-…`. */
export function taskRef(snap: Snapshot, task: TaskRecord): string {
  return refFor(snap.projects[task.project_id]?.key ?? '?', task.number)
}

/** A work item's id from its project's key and its number (0 until the server numbers it). */
export function refFor(key: string, number: number): string {
  return number > 0 ? `${key}-${number}` : `${key}-…`
}

export function isOpen(snap: Snapshot, task: TaskRecord): boolean {
  return task.archived_at === null && status(snap, task) !== 'done'
}

export function isOverdue(snap: Snapshot, task: TaskRecord, today: string): boolean {
  return isOpen(snap, task) && task.due_date !== null && task.due_date < today
}

/** People who can be assigned in `project`: not deactivated, and able to edit it. */
export function assignable(snap: Snapshot, project: string): PersonRecord[] {
  return byName(Object.values(snap.people).filter((p) => !p.deactivated && levelOf(snap, p.id, project) >= Level.Edit))
}

/** People by name, as Rust sorts them (lowercase, by code point), then id. */
function byName(people: PersonRecord[]): PersonRecord[] {
  return people
    .map((p) => [p.name.toLowerCase(), p] as const)
    .sort(([a, p], [b, q]) => compareText(a, b) || compareAscii(p.id, q.id))
    .map(([, p]) => p)
}

export type AssigneeFilter = 'anyone' | 'me' | 'unassigned' | { person: string }

/** The board's filters. Left out matches everything. */
export interface Filter {
  assignee?: AssigneeFilter
  label?: string | null
  module?: string | null
  priority?: Priority | null
}

export function filterIsEmpty(f: Filter): boolean {
  return (
    (f.assignee ?? 'anyone') === 'anyone' &&
    (f.label ?? null) === null &&
    (f.module ?? null) === null &&
    (f.priority ?? null) === null
  )
}

export function filterMatches(f: Filter, me: string, t: TaskRecord): boolean {
  const assignee = f.assignee ?? 'anyone'
  const who =
    assignee === 'anyone'
      ? true
      : assignee === 'me'
        ? t.assignee_id === me
        : assignee === 'unassigned'
          ? t.assignee_id === null
          : t.assignee_id === assignee.person
  return (
    who &&
    (f.label == null || t.label_ids.includes(f.label)) &&
    (f.module == null || t.module_id === f.module) &&
    (f.priority == null || t.priority === f.priority)
  )
}

/** How much finished work Done lanes show (Settings, Board; the Display menu). */
export type DoneWindow = 'week' | 'month' | 'all'

export const DONE_WINDOWS: readonly DoneWindow[] = ['week', 'month', 'all']

export const DONE_WINDOW_TITLES: Readonly<Record<DoneWindow, string>> = {
  week: 'Last 7 days',
  month: 'Last 30 days',
  all: 'All work items',
}

/** Work finished before this is hidden; null shows it all. */
export function doneSince(window: DoneWindow, now: number): string | null {
  const days = window === 'week' ? 7 : window === 'month' ? 30 : null
  return days === null ? null : new Date(now - days * 86_400_000).toISOString()
}

export interface LaneView {
  lane: LaneRecord
  /** Cards in the lane before filtering. */
  total: number
  cards: TaskRecord[]
  /** Finished work the done window hides, of the cards the filters let through. */
  hidden: number
}

/** The project's board: its lanes in order with their cards in order, archived cards left out.
 * Done lanes leave out work finished before `since` (work with no finish time stays). */
export function board(snap: Snapshot, project: string, filter: Filter, since: string | null): LaneView[] {
  const views = lanes(snap, project).map((lane): LaneView => ({ lane, total: 0, cards: [], hidden: 0 }))
  const byLane = new Map(views.map((v) => [v.lane.id, v]))
  for (const t of Object.values(snap.tasks)) {
    if (t.archived_at !== null) continue
    const view = byLane.get(t.lane_id)
    if (view === undefined) continue
    view.total++
    if (!filterMatches(filter, snap.me, t)) continue
    const old =
      view.lane.status === 'done' &&
      since !== null &&
      t.completed_at !== null &&
      compareTimes(t.completed_at, since) < 0
    if (old) view.hidden++
    else view.cards.push(t)
  }
  for (const v of views) byPosition(v.cards)
  return views
}

/** A project's Overview: the Mac app's numbers, with the prototype's per lane and per person. */
export interface Overview {
  /** Work items that are not archived. */
  total: number
  open: number
  inProgress: number
  overdue: number
  done: number
  /** Done, in progress, to do, backlog: the progress bar's parts. */
  byStatus: [TaskStatus, number][]
  /** Done out of all, rounded half up to a whole percent (the Mac app's). */
  percentDone: number
  /** Open work due within 7 days, overdue work too, soonest first; at most `OVERVIEW_LIST`. */
  dueSoon: TaskRecord[]
  /** Finished work, last finished first; at most `OVERVIEW_LIST`. */
  recentlyCompleted: TaskRecord[]
  /** Each lane with its work items. */
  perLane: [LaneRecord, number][]
  /** Each person who can be assigned, with their open work. */
  perPerson: [PersonRecord, number][]
  /** Each label: done, all. */
  labels: [LabelRecord, number, number][]
  /** Each module: done, all. */
  modules: [ModuleRecord, number, number][]
}

/** How many work items the Overview's lists show. */
export const OVERVIEW_LIST = 8

export function overview(snap: Snapshot, project: string, today: string): Overview {
  const tasks = Object.values(snap.tasks).filter((t) => t.project_id === project && t.archived_at === null)
  const isDone = (t: TaskRecord) => status(snap, t) === 'done'
  const open = tasks.filter((t) => !isDone(t))
  const count = (s: TaskStatus) => tasks.filter((t) => status(snap, t) === s).length
  const done = tasks.length - open.length
  const horizon = addDays(today, 7)
  const dueSoon = open
    .filter((t) => t.due_date !== null && t.due_date <= horizon)
    .sort(
      (a, b) =>
        compareAscii(a.due_date!, b.due_date!) ||
        compareTimes(a.created_at, b.created_at) ||
        a.number - b.number ||
        compareAscii(a.id, b.id),
    )
    .slice(0, OVERVIEW_LIST)
  const recentlyCompleted = tasks
    .filter(isDone)
    .sort(
      (a, b) => compareMaybeTimes(b.completed_at, a.completed_at) || b.number - a.number || compareAscii(a.id, b.id),
    )
    .slice(0, OVERVIEW_LIST)
  const progress = (of: (t: TaskRecord) => boolean) => {
    const all = tasks.filter(of)
    return [all.filter(isDone).length, all.length] as const
  }
  return {
    total: tasks.length,
    open: open.length,
    inProgress: count('doing'),
    overdue: open.filter((t) => t.due_date !== null && t.due_date < today).length,
    done,
    byStatus: (['done', 'doing', 'todo', 'backlog'] as const).map((s) => [s, count(s)]),
    percentDone: tasks.length === 0 ? 0 : Math.floor((done * 200 + tasks.length) / (tasks.length * 2)),
    dueSoon,
    recentlyCompleted,
    perLane: lanes(snap, project).map((l) => [l, tasks.filter((t) => t.lane_id === l.id).length]),
    perPerson: assignable(snap, project).map((p) => [p, open.filter((t) => t.assignee_id === p.id).length]),
    labels: labels(snap, project).map((l) => [l, ...progress((t) => t.label_ids.includes(l.id))]),
    modules: modules(snap, project).map((m) => [m, ...progress((t) => t.module_id === m.id)]),
  }
}

/** The owner and admins import an OpenBoard file into the workspace. */
export function canImport(snap: Snapshot): boolean {
  const role = myRole(snap)
  return role === 'owner' || role === 'admin'
}

/** A project's archived work items, most recently archived first. */
export function archivedTasks(snap: Snapshot, project: string): TaskRecord[] {
  return Object.values(snap.tasks)
    .filter((t) => t.project_id === project && t.archived_at !== null)
    .sort((a, b) => compareMaybeTimes(b.archived_at, a.archived_at) || b.number - a.number || compareAscii(a.id, b.id))
}

function activeProject(snap: Snapshot, project: string): boolean {
  const p = snap.projects[project]
  return p !== undefined && p.archived_at === null && level(snap, project) > Level.None
}

function byDue(a: TaskRecord, b: TaskRecord): number {
  return (
    compareAscii(a.due_date ?? '', b.due_date ?? '') ||
    compareTimes(a.created_at, b.created_at) ||
    compareAscii(a.id, b.id)
  )
}

/** Open work assigned to the signed-in person, in active projects, soonest due first. */
export function assignedToMe(snap: Snapshot): TaskRecord[] {
  return Object.values(snap.tasks)
    .filter((t) => t.assignee_id === snap.me && isOpen(snap, t) && activeProject(snap, t.project_id))
    .sort((a, b) => {
      if (a.due_date !== null && b.due_date !== null) {
        return compareAscii(a.due_date, b.due_date) || compareAscii(a.id, b.id)
      }
      if (a.due_date !== null) return -1
      if (b.due_date !== null) return 1
      return compareTimes(b.updated_at, a.updated_at) || compareAscii(a.id, b.id)
    })
}

export interface ProjectProgress {
  project: ProjectRecord
  level: Level
  open: number
  /** Done out of all not archived, rounded down to a whole percent. */
  percent: number
}

export interface Home {
  assigned: TaskRecord[]
  overdue: TaskRecord[]
  dueThisWeek: TaskRecord[]
  inProgress: TaskRecord[]
  projects: ProjectProgress[]
}

/** Home: the person's work and every active project they can see. "This week" is today and the
 * next 7 days. */
export function home(snap: Snapshot, today: string): Home {
  const open = Object.values(snap.tasks).filter((t) => isOpen(snap, t) && activeProject(snap, t.project_id))
  const weekEnd = addDays(today, 7)
  const overdue = open.filter((t) => t.due_date !== null && t.due_date < today).sort(byDue)
  const dueThisWeek = open
    .filter((t) => t.due_date !== null && t.due_date >= today && t.due_date <= weekEnd)
    .sort(byDue)
  const inProgress = open
    .filter((t) => status(snap, t) === 'doing')
    .sort((a, b) => compareTimes(b.updated_at, a.updated_at) || compareAscii(a.id, b.id))
  const counts = new Map<string, { all: number; done: number }>()
  for (const t of Object.values(snap.tasks)) {
    if (t.archived_at !== null) continue
    const c = counts.get(t.project_id) ?? { all: 0, done: 0 }
    c.all++
    if (status(snap, t) === 'done') c.done++
    counts.set(t.project_id, c)
  }
  const progress = projects(snap)[0].map((p): ProjectProgress => {
    const { all, done } = counts.get(p.id) ?? { all: 0, done: 0 }
    const percent = all === 0 ? 0 : Math.floor((done * 100) / all)
    return { project: p, level: level(snap, p.id), open: all - done, percent }
  })
  return { assigned: assignedToMe(snap), overdue, dueThisWeek, inProgress, projects: progress }
}

export type Pinned = { pin: PinRecord } & (
  | { kind: 'task'; task: TaskRecord }
  | { kind: 'module'; module: ModuleRecord }
)

/** The person's pins they can still see, by project order then pin order. */
export function pinned(snap: Snapshot): Pinned[] {
  const order = (p: string) => snap.projects[p]?.position ?? '~'
  const pins = Object.values(snap.pins)
    .filter((p) => level(snap, p.project_id) > Level.None)
    .sort(
      (a, b) =>
        compareAscii(order(a.project_id), order(b.project_id)) ||
        compareAscii(a.project_id, b.project_id) ||
        compareAscii(a.position, b.position) ||
        compareAscii(a.id, b.id),
    )
  const out: Pinned[] = []
  for (const pin of pins) {
    if (pin.kind === 'task') {
      const task = snap.tasks[pin.item_id]
      if (task !== undefined && task.archived_at === null) out.push({ pin, kind: 'task', task })
    } else {
      const module = snap.modules[pin.item_id]
      if (module !== undefined) out.push({ pin, kind: 'module', module })
    }
  }
  return out
}

/** The person's pins they can still see, by project in the workspace's order (Pinned), each
 * project's in their own order. */
export function pinnedByProject(snap: Snapshot): { project: ProjectRecord; pins: Pinned[] }[] {
  const groups: { project: ProjectRecord; pins: Pinned[] }[] = []
  for (const p of pinned(snap)) {
    const project = snap.projects[p.pin.project_id]
    if (project === undefined) continue
    const lastGroup = groups[groups.length - 1]
    if (lastGroup !== undefined && lastGroup.project.id === project.id) lastGroup.pins.push(p)
    else groups.push({ project, pins: [p] })
  }
  return groups
}

/** The pin of `item`, if this person pinned it. */
export function pinOf(snap: Snapshot, item: string): PinRecord | undefined {
  let found: PinRecord | undefined
  for (const p of Object.values(snap.pins)) {
    if (p.item_id === item && (found === undefined || p.id < found.id)) found = p
  }
  return found
}

export interface SearchResults {
  projects: ProjectRecord[]
  tasks: TaskRecord[]
  modules: ModuleRecord[]
}

export function searchIsEmpty(r: SearchResults): boolean {
  return r.projects.length === 0 && r.tasks.length === 0 && r.modules.length === 0
}

/** Folded text kept per record, as search reads it: a record that changes is a new object. */
export function foldedText<T extends object>(texts: (record: T) => string[]): (record: T) => string[] {
  const folded = new WeakMap<T, string[]>()
  return (record) => {
    let f = folded.get(record)
    if (f === undefined) {
      f = texts(record).map(fold)
      folded.set(record, f)
    }
    return f
  }
}

const projectText = foldedText((p: ProjectRecord) => [p.name, p.key, p.notes])
const taskText = foldedText((t: TaskRecord) => [t.title, t.notes])
const labelName = foldedText((l: LabelRecord) => [l.name])
const moduleName = foldedText((m: ModuleRecord) => [m.name])
const moduleText = foldedText((m: ModuleRecord) => [`${m.name}\n${m.description}`])

/** The Cmd-K search over what this person can see, with the Mac app's scoring and Arabic
 * folding. Archived work items and projects are left out. */
export function search(snap: Snapshot, query: string, taskLimit: number): SearchResults {
  const out: SearchResults = { projects: [], tasks: [], modules: [] }
  const words = queryWords(query)
  if (words.length === 0) return out
  const visible = new Map(projects(snap)[0].map((p) => [p.id, p]))
  for (const p of visible.values()) {
    const [name, key, notes] = projectText(p) as [string, string, string]
    if (out.projects.length < MAX_OTHER_RESULTS && projectMatches(words, name, key, notes)) out.projects.push(p)
  }
  const scored: [number, TaskRecord][] = []
  for (const t of Object.values(snap.tasks)) {
    if (t.archived_at !== null) continue
    const p = visible.get(t.project_id)
    if (p === undefined) continue
    const [title, notes] = taskText(t) as [string, string]
    const [projectName, projectKey] = projectText(p) as [string, string]
    const labelNames = t.label_ids.flatMap((l) => {
      const label = snap.labels[l]
      return label === undefined ? [] : labelName(label)
    })
    const module = t.module_id === null ? undefined : snap.modules[t.module_id]
    const score = scoreTask(words, {
      id: fold(taskRef(snap, t)),
      title,
      notes,
      labels: labelNames,
      module: module === undefined ? null : moduleName(module)[0]!,
      projectName,
      projectKey,
      done: status(snap, t) === 'done',
    })
    if (score !== null) scored.push([score, t])
  }
  scored.sort(([x, a], [y, b]) => y - x || compareTimes(b.updated_at, a.updated_at) || compareAscii(a.id, b.id))
  out.tasks = scored.slice(0, taskLimit).map(([, t]) => t)
  const mods = Object.values(snap.modules).sort((a, b) => compareAscii(a.id, b.id))
  for (const m of mods) {
    const p = visible.get(m.project_id)
    if (p === undefined) continue
    const [projectName, projectKey] = projectText(p) as [string, string]
    if (out.modules.length < MAX_OTHER_RESULTS && moduleMatches(words, moduleText(m)[0]!, projectName, projectKey)) {
      out.modules.push(m)
    }
  }
  return out
}

/** Initials for an avatar: the first letter of the first two words. */
export function initials(name: string): string {
  return words(name)
    .slice(0, 2)
    .map((w) => String.fromCodePoint(w.codePointAt(0)!))
    .join('')
}

// --- Members and access (M3) ---

/** Everyone this person can see, by name: the rows of Members. */
export function members(snap: Snapshot): PersonRecord[] {
  return byName(Object.values(snap.people))
}

/** People who are not deactivated. */
export function activeCount(snap: Snapshot): number {
  return Object.values(snap.people).filter((p) => !p.deactivated).length
}

/** The projects (not archived) someone can see, in sidebar order, as far as this person knows. */
export function projectsOf(snap: Snapshot, person: string): ProjectRecord[] {
  return byPosition(
    Object.values(snap.projects).filter((p) => p.archived_at === null && levelOf(snap, person, p.id) > Level.None),
  )
}

/** An invite that still works at `now`: not revoked, not expired, not used up. */
export function inviteIsOpen(invite: InviteRecord, now: string): boolean {
  return invite.revoked_at === null && compareTimes(invite.expires_at, now) > 0 && invite.uses < invite.max_uses
}

/** Invites that still work, newest first. */
export function openInvites(snap: Snapshot, now: string): InviteRecord[] {
  return Object.values(snap.invites)
    .filter((i) => inviteIsOpen(i, now))
    .sort((a, b) => compareTimes(b.created_at, a.created_at) || compareAscii(a.id, b.id))
}

/** Why someone has the level they have in a project (the access tab's "Why" column). */
export type Why =
  | 'deactivated'
  | 'owner'
  | 'admin'
  | 'project-role'
  | 'guest-not-added'
  | 'open-project'
  | 'member-not-added'

export const WHY_TEXT: Readonly<Record<Why, string>> = {
  deactivated: 'Deactivated',
  owner: 'Workspace owner',
  admin: 'Workspace admin',
  'project-role': 'Project role',
  'guest-not-added': 'Guest, not added',
  'open-project': 'Member, open project',
  'member-not-added': 'Member, not added',
}

/** One person in a project's access tab. */
export interface AccessRow {
  person: PersonRecord
  why: Why
  /** Their row in the project's member list. */
  role: ProjectRole | null
  level: Level
}

/** Everyone this person can see, with what they can do in `project` and why. */
export function accessRows(snap: Snapshot, project: string): AccessRow[] {
  const open = snap.projects[project]?.visibility === 'open'
  return members(snap).map((person) => {
    const role = projectRole(snap, project, person.id)
    const why: Why = person.deactivated
      ? 'deactivated'
      : person.role === 'owner'
        ? 'owner'
        : person.role === 'admin'
          ? 'admin'
          : role !== null
            ? 'project-role'
            : person.role === 'guest'
              ? 'guest-not-added'
              : open
                ? 'open-project'
                : 'member-not-added'
    return { person, why, role, level: levelOf(snap, person.id, project) }
  })
}

/** Someone's row in a project's member list, if they have one. */
export function projectRole(snap: Snapshot, project: string, person: string): ProjectRole | null {
  return projectRoleOf(snap, project, person)
}

/** Who can be added to a project: active, not in it yet, and not the owner or an admin (they
 * manage every project already). */
export function addable(snap: Snapshot, project: string): PersonRecord[] {
  return members(snap).filter(
    (p) => !p.deactivated && p.role !== 'owner' && p.role !== 'admin' && projectRole(snap, project, p.id) === null,
  )
}
