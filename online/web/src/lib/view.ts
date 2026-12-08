// A workspace's screens and their addresses, after `/w/<workspace>`:
//
//   (nothing)          Home
//   /assigned          Assigned to me
//   /pinned            Pinned
//   /p/WEB             the board of the project with key WEB
//   /p/WEB/archive     its archive
//   /p/WEB/labels      its labels and modules
//
// Anything else is Not found, and so is a project the person can't see, as the server answers:
// an address can't tell whether a hidden project exists. A project's key can change, so an old
// link to it finds nothing, like an old `WEB-12` mention.
import type { ProjectRecord } from './types/ProjectRecord'
import type { Snapshot } from './types/Snapshot'
import { Level } from './state/access'
import { level } from './state/query'

export type Tab = 'board' | 'archive' | 'labels'

export type View =
  | { kind: 'home' }
  | { kind: 'assigned' }
  | { kind: 'pinned' }
  | { kind: 'project'; key: string; tab: Tab }
  | { kind: 'not-found' }

/** A screen that has an address. */
export type Place = Exclude<View, { kind: 'not-found' }>

const TABS: Readonly<Record<string, Tab>> = { archive: 'archive', labels: 'labels' }

export function viewOf(path: readonly string[]): View {
  const [first, key, tab, ...rest] = path
  if (first === undefined) return { kind: 'home' }
  if (path.length === 1 && (first === 'assigned' || first === 'pinned')) return { kind: first }
  if (first === 'p' && key !== undefined && rest.length === 0) {
    if (tab === undefined) return { kind: 'project', key, tab: 'board' }
    if (Object.hasOwn(TABS, tab)) return { kind: 'project', key, tab: TABS[tab]! }
  }
  return { kind: 'not-found' }
}

/** The address of a screen, after `/w/<workspace>` (`workspacePath` puts them together). */
export function pathOf(view: Place): string[] {
  switch (view.kind) {
    case 'home':
      return []
    case 'assigned':
    case 'pinned':
      return [view.kind]
    case 'project':
      return view.tab === 'board' ? ['p', view.key] : ['p', view.key, view.tab]
  }
}

/** The project with this key, if the person can see it. Keys are capital letters and digits, so
 * `web` finds WEB. */
export function findProject(snap: Snapshot, key: string): ProjectRecord | undefined {
  const wanted = key.replace(/[a-z]/g, (c) => c.toUpperCase())
  return Object.values(snap.projects).find((p) => p.key === wanted && level(snap, p.id) > Level.None)
}
