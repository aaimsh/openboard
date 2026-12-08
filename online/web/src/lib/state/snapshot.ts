// Snapshots that can share their tables. What the page shows is a snapshot that never changes
// once shown, so the screens can keep a record and know it is current while it is the same
// object. The replica and the snapshots shown from it share every table and record nothing
// changed; whoever changes a snapshot copies a table it shares before writing to it (`own`), and
// replaces a record instead of writing into it.
import type { Snapshot } from '../types/Snapshot'

/** A snapshot's tables: the maps by id and the lists of rows. */
export type Table =
  | 'people'
  | 'projects'
  | 'project_members'
  | 'lanes'
  | 'labels'
  | 'modules'
  | 'tasks'
  | 'pins'
  | 'invites'
  | 'channels'
  | 'channel_members'
  | 'reads'
  | 'docs'
  | 'leases'

export const TABLES: readonly Table[] = [
  'people',
  'projects',
  'project_members',
  'lanes',
  'labels',
  'modules',
  'tasks',
  'pins',
  'invites',
  'channels',
  'channel_members',
  'reads',
  'docs',
  'leases',
]

/** The tables each snapshot shares with another and so may not write to. */
const shared = new WeakMap<Snapshot, Set<Table>>()

/** Marks all of a snapshot's tables shared: a copy of it (`{ ...snap }`) is about to be shown,
 * or it is that copy. */
export function share(snap: Snapshot): void {
  shared.set(snap, new Set(TABLES))
}

/** The table, this snapshot's own to write to: copied first if it is shared. */
export function own<T extends Table>(snap: Snapshot, table: T): Snapshot[T] {
  const tables = shared.get(snap)
  if (tables?.delete(table)) {
    const value = snap[table]
    snap[table] = (Array.isArray(value) ? [...value] : { ...value }) as Snapshot[T]
  }
  return snap[table]
}
