// The audit log, the owner's and admins' record of who did what to accounts and access (M3's
// ui.rs AuditLog and people.rs). It is read a page at a time, newest first, each time the screen
// opens: rows can't be changed or deleted, and one written while the screen is open shows the
// next time it opens.
import { AUDIT_PAGE, type Call } from './state/calls'
import type { AuditEntry } from './types/AuditEntry'
import type { PersonRecord } from './types/PersonRecord'
import type { Snapshot } from './types/Snapshot'

export const AUDIT_NOTE = "Owner and admins only. Rows can't be changed or deleted."

/** The log as read so far, newest first. */
export interface AuditLog {
  rows: AuditEntry[]
  /** A page is on its way. */
  loading: boolean
  /** Older rows may exist: the last page was a full one. */
  more: boolean
  /** Why the last page didn't come, until another is asked for. */
  failed: string | null
}

export function newAuditLog(): AuditLog {
  return { rows: [], loading: false, more: false, failed: null }
}

export type AuditCall = Extract<Call, { type: 'Audit' }>

/** The call that reads the newest rows, or the page before the oldest row read. Null while a page
 * is on its way, so pages come one at a time and in order, or when there is no row to read back
 * from. */
export function auditCall(log: AuditLog, older: boolean): AuditCall | null {
  if (log.loading) return null
  if (!older) return { type: 'Audit', before: null }
  const oldest = log.rows.at(-1)
  return oldest === undefined ? null : { type: 'Audit', before: oldest.id }
}

/** The log once `call`'s page came: the newest page starts it over, an older one goes after the
 * rows read so far. */
export function withPage(log: AuditLog, call: AuditCall, rows: AuditEntry[]): AuditLog {
  return {
    rows: call.before === null ? rows : [...log.rows, ...rows],
    loading: false,
    more: rows.length === AUDIT_PAGE,
    failed: null,
  }
}

/** Who did it: the person as they are now, "—" for a row the server wrote itself, "someone" for a
 * person this page doesn't know. */
export function actor(row: AuditEntry, snap: Snapshot): PersonRecord | '—' | 'someone' {
  if (row.actor_id === null) return '—'
  return (Object.hasOwn(snap.people, row.actor_id) ? snap.people[row.actor_id] : undefined) ?? 'someone'
}
