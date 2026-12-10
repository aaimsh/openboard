// The client's state (ob_client::store): the replica the server's events keep current, the
// person's changes that are on their way, and what the page shows: the replica with those changes
// on top.
//
// Pure: no requests and no clock. The live session feeds it updates and carries out the commands
// it returns.
//
// A change's life: `begin` shows it at once and returns the request to send. If the server
// refuses, it is taken back and the refusal kept as a notice. If the server accepts, its answer
// names the seq of the event it wrote (`x-ob-seq`), and the change stays shown until the replica
// has reached that seq (the event may arrive before or after the answer), so the page never
// flickers back to the old state.
//
// What is shown is a new snapshot after every change and never changes once shown; it shares
// with the replica every table and record that is the same (see snapshot.ts).
import { ApiError } from '../api'
import type { ChannelBundle } from '../types/ChannelBundle'
import type { EventEnvelope } from '../types/EventEnvelope'
import type { ProjectBundle } from '../types/ProjectBundle'
import type { Snapshot } from '../types/Snapshot'
import { Level } from './access'
import { applyOp, projectOf, type Op } from './ops'
import { level, myRole } from './query'
import { addBundle, addChannelBundle, applyEvent } from './replica'
import { share } from './snapshot'
import { trim } from './text'
import { timeAt } from './time'

/** How long an accepted change waits for its event before it is dropped anyway (it may have been
 * filtered away). */
export const ACK_WAIT = 15_000

/** Loading the snapshot or opening the live connection; live; dropped (what was shown stays,
 * read-only, and the session retries); or signed out (elsewhere, or deactivated). */
export type Conn = 'connecting' | 'live' | 'offline' | 'signed-out'

/** From the live session to the store. Times are milliseconds since 1970. */
export type Update =
  /** `retryAt`: when an offline session tries again. */
  | { type: 'status'; conn: Conn; retryAt?: number }
  | { type: 'snapshot'; snapshot: Snapshot }
  /** Events in order: one, or a burst that is shown once. */
  | { type: 'events'; events: readonly EventEnvelope[] }
  | { type: 'bundle'; bundle: ProjectBundle }
  /** A private channel or direct message this person was let into. */
  | { type: 'channel-bundle'; bundle: ChannelBundle }
  /** The server took a change: the seq of the event it wrote, if it wrote one. */
  | { type: 'done'; op: number; seq: number | null }
  /** The server refused a change, or it never got there. */
  | { type: 'failed'; op: number; error: ApiError }

export type PerformCmd = { type: 'perform'; op: number; change: Op }

/** From the store to the live session. */
export type Cmd =
  | { type: 'reload' }
  | { type: 'fetch-bundle'; project: string }
  | { type: 'fetch-channel'; channel: string }
  | PerformCmd

/** Something to tell the person. */
export type Notice =
  /** A change was refused; it has been taken back. */
  | { type: 'refused'; message: string; op: Op }
  /** Someone saved the notes while this person's save was on its way. Both texts are kept. */
  | { type: 'notes-conflict'; task: string; mine: string; theirs: string; theirsVersion: number }

/** Why a change was not even sent. */
export type Refusal = 'not-loaded' | 'offline' | 'not-allowed'

export const REFUSALS: Readonly<Record<Refusal, string>> = {
  'not-loaded': 'Still loading.',
  offline: 'Offline: nothing can be changed until the connection is back.',
  'not-allowed': 'You can view this, not change it.',
}

interface Pending {
  id: number
  op: Op
  /** When it was made. */
  at: number
  /** When the server accepted it. */
  ackedAt: number | null
  /** The seq of the event the server wrote for it. */
  seq: number | null
}

export class Store {
  #replica: Snapshot | null = null
  #shown: Snapshot | null = null
  #pending: Pending[] = []
  #conn: Conn = 'connecting'
  #retryAt: number | null = null
  #notices: Notice[] = []
  #nextOp = 0
  #listeners = new Set<() => void>()
  /** Bumped on every change to what is shown or to the connection. */
  revision = 0

  /** What the page shows: the replica with the changes on their way. */
  get shown(): Snapshot | null {
    return this.#shown
  }

  /** The server's state as this client last heard it. */
  get replica(): Snapshot | null {
    return this.#replica
  }

  get conn(): Conn {
    return this.#conn
  }

  /** When the session tries to connect again, while offline. */
  get retryAt(): number | null {
    return this.#retryAt
  }

  /** Changes can be made only while live. */
  get writable(): boolean {
    return this.#conn === 'live' && this.#replica !== null
  }

  get pendingCount(): number {
    return this.#pending.length
  }

  /** Every change has its answer: one the server took is saved even before its event comes; a
   * refused one was taken back and the person told. Signing out waits for this. */
  get allSaved(): boolean {
    return this.#pending.every((p) => p.ackedAt !== null)
  }

  /** The notices not taken yet. */
  get notices(): readonly Notice[] {
    return this.#notices
  }

  takeNotices(): Notice[] {
    const notices = this.#notices
    this.#notices = []
    return notices
  }

  /** Calls `listener` after every change; returns what stops it. */
  listen(listener: () => void): () => void {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }

  /** Shows `op` at once and returns the command that sends it, or why it can't be made. */
  begin(op: Op, now: number): PerformCmd | Refusal {
    const shown = this.#shown
    if (shown === null) return 'not-loaded'
    if (this.#conn !== 'live') return 'offline'
    if (!allowed(shown, op)) return 'not-allowed'
    const id = ++this.#nextOp
    this.#pending.push({ id, op, at: now, ackedAt: null, seq: null })
    this.#recompute()
    return { type: 'perform', op: id, change: op }
  }

  /** Takes one update from the session. Returns what the session should do next. */
  receive(update: Update, now: number): Cmd[] {
    const cmds: Cmd[] = []
    switch (update.type) {
      case 'status':
        this.#conn = update.conn
        this.#retryAt = update.retryAt ?? null
        this.#changed()
        break
      case 'snapshot':
        this.#replica = update.snapshot
        this.#settle()
        this.#recompute()
        break
      case 'bundle':
        if (this.#replica !== null) {
          addBundle(this.#replica, update.bundle)
          this.#recompute()
        }
        break
      case 'channel-bundle':
        if (this.#replica !== null) {
          addChannelBundle(this.#replica, update.bundle)
          this.#recompute()
        }
        break
      case 'events': {
        const replica = this.#replica
        if (replica === null) break
        let changed = false
        const ask = (cmd: Cmd) => {
          if (!cmds.some((c) => JSON.stringify(c) === JSON.stringify(cmd))) cmds.push(cmd)
        }
        for (const ev of update.events) {
          const applied = applyEvent(replica, ev)
          if (applied.type === 'ignored') continue
          changed = true
          if (applied.type === 'needs-project') ask({ type: 'fetch-bundle', project: applied.project })
          else if (applied.type === 'needs-channel') ask({ type: 'fetch-channel', channel: applied.channel })
          else if (applied.type === 'needs-resync' || applied.type === 'malformed') ask({ type: 'reload' })
        }
        if (changed) {
          this.#settle()
          this.#recompute()
        }
        break
      }
      case 'done': {
        const p = this.#pending.find((x) => x.id === update.op)
        if (p === undefined) break
        p.ackedAt = now
        p.seq = update.seq
        this.#settle()
        this.#recompute()
        break
      }
      case 'failed': {
        const i = this.#pending.findIndex((x) => x.id === update.op)
        if (i < 0) break
        const [p] = this.#pending.splice(i, 1)
        this.#notices.push(refusalNotice(p!.op, update.error))
        this.#recompute()
        break
      }
    }
    return cmds
  }

  /** Time passes: accepted changes whose event never came are dropped. Returns what to send. */
  tick(now: number): Cmd[] {
    const before = this.#pending.length
    this.#pending = this.#pending.filter((p) => p.ackedAt === null || now - p.ackedAt < ACK_WAIT)
    if (this.#pending.length !== before) this.#recompute()
    return []
  }

  /** Drops accepted changes the replica already shows: it has reached the seq of their event, or
   * they wrote none. */
  #settle(): void {
    const head = this.#replica?.head_seq ?? 0
    this.#pending = this.#pending.filter((p) => p.ackedAt === null || (p.seq !== null && p.seq > head))
  }

  #recompute(): void {
    const replica = this.#replica
    if (replica === null) {
      this.#shown = null
    } else {
      // From here on, the replica copies a table before it changes it: the new snapshot shares
      // them all.
      share(replica)
      const shown = { ...replica }
      share(shown)
      // Each change shows with its own time (the Rust client gives them all the time of the
      // recompute), so showing it again makes the same records.
      for (const p of this.#pending) applyOp(p.op, shown, timeAt(p.at))
      this.#shown = shown
    }
    this.#changed()
  }

  #changed(): void {
    this.revision++
    for (const listener of this.#listeners) listener()
  }
}

/** The access check the server will make, so a viewer's click is refused here first. */
function allowed(snap: Snapshot, op: Op): boolean {
  const role = myRole(snap)
  const project = projectOf(op, snap)
  const at = (needed: Level) => project !== null && level(snap, project) >= needed
  const staff = role === 'owner' || role === 'admin'
  const roleOf = (user: string) => snap.people[user]?.role
  // Nobody does this to their own account, and only the owner to the owner's.
  const canTouch = (user: string) => staff && user !== snap.me && roleOf(user) !== undefined && roleOf(user) !== 'owner'
  switch (op.type) {
    case 'CreateProject':
      return role !== undefined && role !== 'guest'
    case 'Pin':
    case 'Unpin':
    case 'MovePin':
      return at(Level.View)
    case 'ArchiveProject':
    case 'UnarchiveProject':
    case 'UpdateProject':
    case 'DeleteProject':
      return at(Level.Manage)
    // The workspace's order, which guests don't share; an archived project keeps its place.
    case 'MoveProject':
      return role !== undefined && role !== 'guest' && snap.projects[op.id]?.archived_at === null && at(Level.View)
    case 'SetRole':
      return (
        canTouch(op.user) &&
        op.role !== 'owner' &&
        // Only the owner makes admins.
        (op.role !== 'admin' || role === 'owner' || roleOf(op.user) === 'admin')
      )
    case 'Deactivate':
    case 'Reactivate':
      return canTouch(op.user)
    case 'SetProjectMember': {
      const theirs = roleOf(op.user)
      return at(Level.Manage) && theirs !== undefined && !(theirs === 'guest' && op.role === 'manager')
    }
    case 'RemoveProjectMember':
      return (
        at(Level.Manage) &&
        snap.project_members.some((m) => m.project_id === op.project_id && m.user_id === op.user)
      )
    case 'Rename':
      return trim(op.name) !== ''
    case 'RevokeInvite':
      return staff && snap.invites[op.id]?.revoked_at === null
    default:
      return at(Level.Edit)
  }
}

function refusalNotice(op: Op, e: ApiError): Notice {
  const details = e.details
  if (
    op.type === 'UpdateTask' &&
    e.code === 'notes_conflict' &&
    op.patch.notes !== undefined &&
    details !== null &&
    typeof details === 'object'
  ) {
    const d = details as { notes?: unknown; notes_version?: unknown }
    return {
      type: 'notes-conflict',
      task: op.id,
      mine: op.patch.notes,
      theirs: typeof d.notes === 'string' ? d.notes : '',
      theirsVersion: typeof d.notes_version === 'number' ? d.notes_version : 0,
    }
  }
  const message = e.status === 0 ? 'The server could not be reached; the change was not saved.' : e.message
  return { type: 'refused', message, op }
}

/** A call's failure in words: the server's own message for a refusal. */
export function errorText(e: ApiError): string {
  return e.status === 0 ? 'The server could not be reached. Try again when the connection is back.' : e.message
}
