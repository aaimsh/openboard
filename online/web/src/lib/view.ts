// A workspace's screens and their addresses, after `/w/<workspace>`:
//
//   (nothing)          Home
//   /assigned          Assigned to me
//   /pinned            Pinned
//   /members           Members (the owner and admins only)
//   /invites           Invites (the owner and admins only)
//   /audit             the audit log (the owner and admins only)
//   /account           the person's own account
//   /settings          this browser's settings
//   /p/WEB             the board of the project with key WEB
//   /p/WEB/overview    its Overview
//   /p/WEB/docs        its pages
//   /p/WEB/archive     its archive
//   /p/WEB/labels      its labels and modules
//   /p/WEB/access      its members and access
//   /c/<id>            a channel or direct message, by its id
//   /d/<id>            a page, the workspace's or a project's, by its id
//
// Anything else is Not found, and so is a project, channel or page the person can't see, as the
// server answers: an address can't tell whether a hidden one exists. The owner's and admins'
// screens are Not found for everyone else. A project's key can change, so an old link to it finds
// nothing, like an old `WEB-12` mention; but a key that changed while the page was open (the
// project on screen, an address Back goes to) still finds its project, and the address takes the
// key it has now.
//
// A work item opens over whichever screen is open: `?item=WEB-12` after any of them. An item that
// isn't there, or that the person can't see, is Not found in the same way.
import type { Launch } from './settings'
import type { ProjectRecord } from './types/ProjectRecord'
import type { Snapshot } from './types/Snapshot'
import type { TaskRecord } from './types/TaskRecord'
import { Level } from './state/access'
import { parseUuid } from './state/chat-rules'
import { level, refFor } from './state/query'
import { parseRef } from './state/rules'
import { trim } from './state/text'

export type Tab = 'board' | 'overview' | 'docs' | 'archive' | 'labels' | 'access'

export type View =
  | { kind: 'home' }
  | { kind: 'assigned' }
  | { kind: 'pinned' }
  | { kind: 'members' }
  | { kind: 'invites' }
  | { kind: 'audit' }
  | { kind: 'account' }
  | { kind: 'settings' }
  | { kind: 'project'; key: string; tab: Tab }
  | { kind: 'channel'; id: string }
  | { kind: 'doc'; id: string }
  | { kind: 'not-found' }

/** A screen that has an address. */
export type Place = Exclude<View, { kind: 'not-found' }>

const TABS: Readonly<Record<string, Tab>> = {
  overview: 'overview',
  docs: 'docs',
  archive: 'archive',
  labels: 'labels',
  access: 'access',
}
const SCREENS = ['assigned', 'pinned', 'members', 'invites', 'audit', 'account', 'settings'] as const
const STAFF_ONLY: ReadonlySet<View['kind']> = new Set(['members', 'invites', 'audit'])

export function viewOf(path: readonly string[]): View {
  const [first, key, tab, ...rest] = path
  if (first === undefined) return { kind: 'home' }
  const screen = SCREENS.find((s) => s === first)
  if (path.length === 1 && screen !== undefined) return { kind: screen }
  if (first === 'p' && key !== undefined && rest.length === 0) {
    if (tab === undefined) return { kind: 'project', key, tab: 'board' }
    if (Object.hasOwn(TABS, tab)) return { kind: 'project', key, tab: TABS[tab]! }
  }
  // A channel's or page's id, written as the server writes ids.
  const id = (first === 'c' || first === 'd') && key !== undefined && path.length === 2 ? parseUuid(key) : null
  if (id !== null) return first === 'c' ? { kind: 'channel', id } : { kind: 'doc', id }
  return { kind: 'not-found' }
}

/** The address of a screen, after `/w/<workspace>` (`workspacePath` puts them together). */
export function pathOf(view: Place): string[] {
  switch (view.kind) {
    case 'home':
      return []
    case 'assigned':
    case 'pinned':
    case 'members':
    case 'invites':
    case 'audit':
    case 'account':
    case 'settings':
      return [view.kind]
    case 'project':
      return view.tab === 'board' ? ['p', view.key] : ['p', view.key, view.tab]
    case 'channel':
      return ['c', view.id]
    case 'doc':
      return ['d', view.id]
  }
}

/** The owner's and admins' screens, Not found for everyone else. */
export function staffOnly(view: View): boolean {
  return STAFF_ONLY.has(view.kind)
}

/** Keys are capital letters and digits, so `web` is WEB. */
function capitals(key: string): string {
  return key.replace(/[a-z]/g, (c) => c.toUpperCase())
}

/** The project with this key, if the person can see it. */
export function findProject(snap: Snapshot, key: string): ProjectRecord | undefined {
  const wanted = capitals(key)
  return Object.values(snap.projects).find((p) => p.key === wanted && level(snap, p.id) > Level.None)
}

/** Where the app goes when it opens at Home (Settings' "Open at launch"): the project viewed last,
 * if Settings says so and the person can still see it, not archived; else it stays at Home (null). */
export function launchPlace(snap: Snapshot, launch: Launch, last: string | null): Place | null {
  if (launch !== 'last_project' || last === null || !Object.hasOwn(snap.projects, last)) return null
  const project = snap.projects[last]!
  if (project.archived_at !== null || level(snap, last) === Level.None) return null
  return { kind: 'project', key: project.key, tab: 'board' }
}

/** The work item the address opens over its screen (`?item=WEB-12`), as written. */
export function itemOf(search: string): string | null {
  const item = trim(new URLSearchParams(search).get('item') ?? '')
  return item === '' ? null : item
}

/** The address that opens a work item over the screen that is open. */
export function itemHref(ref: string): string {
  return `?item=${encodeURIComponent(ref)}`
}

/** The work item an id (`WEB-12`) names, archived ones too, if the person can see it. */
export function findTask(snap: Snapshot, ref: string): TaskRecord | undefined {
  return taskBy(snap, ref, findProject)
}

function taskBy(
  snap: Snapshot,
  ref: string,
  project: (snap: Snapshot, key: string) => ProjectRecord | undefined,
): TaskRecord | undefined {
  const parsed = parseRef(ref)
  const p = parsed === null ? undefined : project(snap, parsed[0])
  if (parsed === null || p === undefined) return undefined
  return Object.values(snap.tasks).find((t) => t.project_id === p.id && t.number === parsed[1])
}

/** The keys projects had earlier while this page was open, by the project that had each last. */
export class FormerKeys {
  /** Each project's key when last seen. */
  #now = new Map<string, string>()
  #had = new Map<string, string>()

  /** Notes the keys in a new snapshot. */
  see(snap: Snapshot): void {
    for (const p of Object.values(snap.projects)) {
      const was = this.#now.get(p.id)
      if (was === p.key) continue
      if (was !== undefined) this.#had.set(was, p.id)
      this.#now.set(p.id, p.key)
    }
  }

  /** The project that had this key while the page was open, if no project the person can see has
   * it now (that one is found by it) and they can see this one. */
  project = (snap: Snapshot, key: string): ProjectRecord | undefined => {
    const id = this.#had.get(capitals(key))
    if (id === undefined || !Object.hasOwn(snap.projects, id) || findProject(snap, key) !== undefined) return undefined
    return level(snap, id) > Level.None ? snap.projects[id] : undefined
  }

  /** A work item by its id with a key its project had (`WEB-12` once WEB is SITE). */
  task(snap: Snapshot, ref: string): TaskRecord | undefined {
    return taskBy(snap, ref, this.project)
  }
}

/** The address with the keys the project on screen, and the work item open over the screen, have
 * now, where it names them by keys they had while the page was open; null where it doesn't. */
export function rekeyed(
  snap: Snapshot,
  view: View,
  item: string | null,
  former: FormerKeys,
): { view: View; item: string | null } | null {
  const project = view.kind === 'project' ? former.project(snap, view.key) : undefined
  const task = item === null ? undefined : former.task(snap, item)
  if (project === undefined && task === undefined) return null
  return {
    view: project !== undefined && view.kind === 'project' ? { ...view, key: project.key } : view,
    item: task === undefined ? item : refFor(snap.projects[task.project_id]!.key, task.number),
  }
}
