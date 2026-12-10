// Pages as the page shows them, and this person's editing of them (ob_client::docs).
//
// The tree and the saved text come from the replica (the snapshot and its events). Who edits a
// page is live state beside it: the snapshot's leases, then `doc.lease` and `doc.frame` frames; a
// lease past its time is over. The leases are kept in the replica's table, which changes without
// a new snapshot being shown (a frame comes four times a second while someone types, and nothing
// else in the workspace changes with it): what is shown reads them from the store (`editor`,
// `liveText`), never from the snapshot shown. The text someone else is typing comes in frames and
// shows until their lease ends; the saved text shows then (the server sends a save's event before
// the end of the lease that follows it).
//
// Editing: typing sends the whole text in a frame at most every 250 ms (the first frame takes the
// page when nobody holds it), and saves it 700 ms after the last key, one save at a time, each
// naming the version its text was based on. Leaving the page saves what is left, then lets the
// page go. A save refused because someone saved meanwhile keeps both texts (a `doc-conflict`
// notice); one refused for any other reason keeps the typed text (`doc-unsaved`). Nothing typed is
// dropped.
import type { ApiError } from '../api'
import type { DocLease } from '../types/DocLease'
import type { DocRecord } from '../types/DocRecord'
import type { Snapshot } from '../types/Snapshot'
import type { TaskRecord } from '../types/TaskRecord'
import { Level, canCreateWorkspaceDoc, docLevel } from './access'
import type { Live } from './chat'
import { parseUuid, scan } from './chat-rules'
import { FRAME_EVERY_MS, holder, leaseUntil, tree as placeTree, wouldCycle } from './docs-rules'
import type { Op } from './ops'
import { me, level as projectLevel } from './query'
import { own } from './snapshot'
import type { Notice, PerformCmd, Refusal, SendCmd } from './store'
import { compareAscii, compareText } from './text'
import { compareMaybeTimes, compareTimes, timeAt } from './time'

/** The least time between two frames of the text being typed, in milliseconds. */
export const FRAME_EVERY = FRAME_EVERY_MS
/** How long after the last key the text is saved. */
export const AUTOSAVE_AFTER = 700
/** How long after a save that didn't reach the server it is tried again. */
export const RETRY_AFTER = 2_000

/** `Uuid::nil()`. */
const NIL = '00000000-0000-0000-0000-000000000000'

/** A record by id; nothing for an id that isn't one (an id can come from the address). */
function find<T>(table: Record<string, T>, id: string): T | undefined {
  return Object.hasOwn(table, id) ? table[id] : undefined
}

// --- What the page shows ---

/** What this person may do with a page now: nothing (it's hidden), read it, or edit it. */
export function level(snap: Snapshot, doc: DocRecord): Level {
  return levelAs(snap, doc, doc.archived_at !== null)
}

/** The level the page would have if it weren't archived (for restoring it). */
export function levelUnarchived(snap: Snapshot, doc: DocRecord): Level {
  return levelAs(snap, doc, false)
}

function levelAs(snap: Snapshot, doc: DocRecord, archived: boolean): Level {
  const person = me(snap)
  if (person === undefined) return Level.None
  const projectId = doc.project_id
  const project = projectId === null ? null : projectLevel(snap, projectId)
  const projectArchived = projectId !== null && (find(snap.projects, projectId)?.archived_at ?? null) !== null
  return docLevel(person.role, person.deactivated, { project, projectArchived, archived })
}

/** The page with this id, if this person can see it. */
export function visibleDoc(snap: Snapshot, id: string): DocRecord | undefined {
  const doc = find(snap.docs, id)
  return doc !== undefined && level(snap, doc) > Level.None ? doc : undefined
}

/** Whether this person can change the page now. */
export function canEdit(snap: Snapshot, doc: string): boolean {
  const d = find(snap.docs, doc)
  return d !== undefined && level(snap, d) >= Level.Edit
}

/** Whether this person can make a page in the workspace (`project` null) or a project, under
 * `parent` (a page there they can edit) or at the top. */
export function canCreate(snap: Snapshot, project: string | null, parent: string | null): boolean {
  const person = me(snap)
  const place =
    project === null
      ? person !== undefined && !person.deactivated && canCreateWorkspaceDoc(person.role)
      : // An archived project's managers keep its Manage level (to unarchive it); its pages are
        // read-only all the same, and none is made in it.
        projectLevel(snap, project) >= Level.Edit && find(snap.projects, project)?.archived_at === null
  if (!place) return false
  if (parent === null) return true
  const d = find(snap.docs, parent)
  return d !== undefined && d.project_id === project && level(snap, d) >= Level.Edit
}

/** Who holds a page now, if anyone, of the leases given: a lease past its time is over. */
export function editor(leases: Record<string, DocLease>, doc: string, now: number): string | null {
  return holder(find(leases, doc), now)
}

/** The live pages of a place (the workspace when `project` is null) as a tree, with their depth. */
export function tree(snap: Snapshot, project: string | null): [number, DocRecord][] {
  return placeTree(snap.docs, project, false).map(([depth, id]) => [depth, snap.docs[id]!])
}

/** The archived pages of a place, newest archived first. */
export function archived(snap: Snapshot, project: string | null): DocRecord[] {
  return Object.values(snap.docs)
    .filter((d) => d.project_id === project && d.archived_at !== null)
    .sort(
      (a, b) =>
        compareMaybeTimes(b.archived_at, a.archived_at) || compareText(a.title, b.title) || compareAscii(a.id, b.id),
    )
}

/** Where a page is, for its header: its project (or "Workspace"), then the pages above it. */
export function crumbs(snap: Snapshot, doc: DocRecord): string[] {
  const above: string[] = []
  let at = doc.parent_id
  // A page can't be deeper than the pages there are.
  const pages = Object.keys(snap.docs).length
  for (let i = 0; i < pages && at !== null; i++) {
    const parent = find(snap.docs, at)
    if (parent === undefined) break
    above.push(parent.title)
    at = parent.parent_id
  }
  above.reverse()
  const place = doc.project_id === null ? 'Workspace' : (find(snap.projects, doc.project_id)?.name ?? 'Project')
  return [place, ...above]
}

/** The pages `doc` can move under: the live pages of its place this person can edit, not the page
 * itself or a page below it, in tree order with their depth. */
export function parentsFor(snap: Snapshot, doc: DocRecord): [number, DocRecord][] {
  const parentOf = (id: string) => find(snap.docs, id)?.parent_id ?? null
  return tree(snap, doc.project_id).filter(
    ([, d]) => !wouldCycle(doc.id, d.id, parentOf) && level(snap, d) >= Level.Edit,
  )
}

/** Newest saved first, then by id. */
function byUpdated(a: { updated_at: string; id: string }, b: { updated_at: string; id: string }): number {
  return compareTimes(b.updated_at, a.updated_at) || compareAscii(a.id, b.id)
}

/** The pages and work items whose text mentions a page, of those this person can see (part of its
 * "Mentioned in" list; messages come from the server). Not archived ones. */
export function mentioningDoc(snap: Snapshot, doc: string): [DocRecord[], TaskRecord[]] {
  const names = (text: string) => scan(text).some((f) => f.mention.kind === 'doc' && f.mention.id === doc)
  const pages = Object.values(snap.docs)
    .filter((d) => d.id !== doc && d.archived_at === null && names(d.content))
    .sort(byUpdated)
  const tasks = Object.values(snap.tasks)
    .filter((t) => t.archived_at === null && Object.hasOwn(snap.projects, t.project_id) && names(t.notes))
    .sort(byUpdated)
  return [pages, tasks]
}

/** The pages whose text mentions a work item (not archived): part of its "Mentioned in" list. */
export function pagesMentioningTask(snap: Snapshot, task: TaskRecord): DocRecord[] {
  const project = find(snap.projects, task.project_id)
  if (project === undefined) return []
  const names = (text: string) =>
    scan(text).some(
      (f) => f.mention.kind === 'task' && f.mention.key === project.key && f.mention.number === task.number,
    )
  return Object.values(snap.docs)
    .filter((d) => d.archived_at === null && names(d.content))
    .sort(byUpdated)
}

/** Both texts, for a conflict: theirs, then a blank line, then this person's. */
export function both(theirs: string, mine: string): string {
  const kept = theirs.replace(/\n+$/, '')
  return kept === '' ? mine : `${kept}\n\n${mine}`
}

// --- Live state and editing ---

/** Text someone else is typing in a page, not saved yet. */
export interface LiveText {
  user: string
  content: string
}

/** How this person's text in a page stands, for the page's header: nothing typed since editing
 * began; typed, and being saved or about to be; everything typed saved, at this version; or typed
 * and waiting (offline: it is kept and saved once back). */
export type SaveState =
  | { kind: 'unchanged' }
  | { kind: 'saving' }
  | { kind: 'saved'; version: number }
  | { kind: 'waiting' }

/** How a conflict is settled: their text stays and what this person typed goes, or both stay
 * (theirs, then this person's below it). */
export type Settle = 'theirs' | 'both'

/** This person's editing of a page. The page reads `run`, `text`, `base`, `replaced` and the
 * state; the rest is the store's. */
export class Editing {
  readonly doc: string
  /** Which start of editing this is (each start gets a new one), so an editor can tell a new start
   * from the one it shows. */
  readonly run: number
  /** The text in the editor. */
  text: string
  /** The version `saved` is; the next save names it. */
  base: number
  /** The text at `base`. */
  saved: string
  typedAt: number | null = null
  frameAt: number | null = null
  /** Newer text than the last frame is waiting to go. */
  frameDue = false
  /** The save on its way, with the text it carries. */
  saving: { op: number; text: string } | null = null
  /** A save didn't reach the server: tried again from then. */
  retryAt: number | null = null
  savedAny = false
  /** The person left the page (or someone else took it): no more frames; once what's typed is
   * saved, the page is let go. */
  leaving = false
  /** A conflict is waiting for the person: no saves until it is settled. */
  held = false
  /** Bumped when the text is replaced other than by typing (someone else's save followed, a
   * conflict settled), so the editor shows it. */
  replaced = 0

  constructor(doc: string, run: number, text: string, base: number) {
    this.doc = doc
    this.run = run
    this.text = text
    this.base = base
    this.saved = text
  }

  /** Typed text not saved yet. */
  dirty(): boolean {
    return this.text !== this.saved
  }

  /** Everything typed is saved: nothing new, and no save on its way. */
  allSaved(): boolean {
    return !this.dirty() && this.saving === null
  }

  state(live: boolean): SaveState {
    if (this.dirty() || this.saving !== null) return live ? { kind: 'saving' } : { kind: 'waiting' }
    return this.savedAny ? { kind: 'saved', version: this.base } : { kind: 'unchanged' }
  }

  /** Takes `text` as the page's text at `version` (followed, or a conflict settled). It is not this
   * person's save, so the page shows its version until they save again. */
  replace(text: string, version: number): void {
    this.saved = text
    this.text = text
    this.base = version
    this.savedAny = false
    this.replaced++
  }
}

/** What the pages' editing needs of the store. */
export interface DocsHost {
  shown(): Snapshot | null
  replica(): Snapshot | null
  /** Whether the connection is live. */
  live(): boolean
  /** Shows a change at once and returns the command that sends it, or why it can't be made. */
  begin(op: Op, now: number): PerformCmd | Refusal
  notice(notice: Notice): void
}

/** The pages' live state and this person's editing, beside the store's snapshot. */
export class Docs {
  /** Text others are typing, by page. */
  readonly live = new Map<string, LiveText>()
  /** Pages this person is editing here, and pages left with text still to save. */
  readonly editing = new Map<string, Editing>()
  /** How many times editing started. */
  #runs = 0
  /** Bumped whenever what the pages show changes. */
  revision = 0
  readonly #host: DocsHost

  constructor(host: DocsHost) {
    this.#host = host
  }

  /** The pages being edited, in id order (as Rust keeps them). */
  #docs(): string[] {
    return [...this.editing.keys()].sort(compareAscii)
  }

  /** The page this person is editing here, if they are (not one they left). */
  editingOf(doc: string): Editing | undefined {
    const e = this.editing.get(doc)
    return e !== undefined && !e.leaving ? e : undefined
  }

  /** The lease on a page as shown: the live one, unless a change on its way archived the page (the
   * server lets an archived page go). */
  leaseOf(doc: string, now: number): DocLease | null {
    const shown = this.#host.shown()
    const replica = this.#host.replica()
    if (shown === null || replica === null) return null
    const page = find(shown.docs, doc)
    if (page === undefined) return null
    const there = find(replica.docs, doc)
    if (page.archived_at !== null && (there === undefined || there.archived_at === null)) return null
    return editor(replica.leases, doc, now) === null ? null : replica.leases[doc]!
  }

  /** Who holds a page as shown (`leaseOf`). */
  editorOf(doc: string, now: number): string | null {
    return this.leaseOf(doc, now)?.user_id ?? null
  }

  /** The text someone else is typing in a page, while they hold it. */
  liveText(doc: string, now: number): LiveText | undefined {
    const live = this.live.get(doc)
    const shown = this.#host.shown()
    if (live === undefined || shown === null) return undefined
    return this.editorOf(doc, now) === live.user && live.user !== shown.me ? live : undefined
  }

  /** The person starts editing a page, from its text as shown. Nothing is sent until they type.
   * `false` when they can't: they may only read it, or someone else is editing it. */
  start(doc: string, now: number): boolean {
    const shown = this.#host.shown()
    if (shown === null) return false
    const d = find(shown.docs, doc)
    if (d === undefined) return false
    const who = this.editorOf(doc, now)
    if (level(shown, d) < Level.Edit || (who !== null && who !== shown.me)) return false
    // Back to a page being left (offline too: the person stayed rather than went): its typed text
    // is still here.
    const there = this.editing.get(doc)
    if (there !== undefined) {
      if (!there.held) there.leaving = false
      this.revision++
      return true
    }
    if (!this.#host.live()) return false
    this.#runs++
    this.editing.set(doc, new Editing(doc, this.#runs, d.content, d.version))
    this.revision++
    return true
  }

  /** The person typed: the editor's whole text. It goes to the others at most every 250 ms and is
   * saved 700 ms after the last key. */
  type(doc: string, text: string, now: number): SendCmd[] {
    const e = this.editingOf(doc)
    if (e === undefined || e.text === text) return []
    e.text = text
    e.typedAt = now
    e.frameDue = true
    this.revision++
    return this.#step(doc, now)
  }

  /** The person leaves a page (views it, or goes elsewhere): what isn't saved is saved now, then
   * the page is let go. */
  stop(doc: string, now: number): SendCmd[] {
    const e = this.editing.get(doc)
    if (e === undefined) return []
    e.leaving = true
    this.revision++
    return this.#step(doc, now)
  }

  /** Saves what is typed in every page now, without waiting for the pause, and lets each page go
   * once saved (signing out, closing the tab). */
  saveAllNow(now: number): SendCmd[] {
    return this.#docs().flatMap((doc) => this.stop(doc, now))
  }

  /** Settles a conflict the person was shown (a `doc-conflict` notice). */
  settle(doc: string, how: Settle, mine: string, theirs: string, theirsVersion: number, now: number): SendCmd[] {
    let e = this.editing.get(doc)
    if (e === undefined) {
      this.#runs++
      e = new Editing(doc, this.#runs, '', theirsVersion)
      // Not open in an editor any more: saved, then let go.
      e.leaving = true
      this.editing.set(doc, e)
    }
    e.held = false
    e.replace(theirs, theirsVersion)
    if (how === 'both') {
      e.text = both(theirs, mine)
      e.typedAt = now - AUTOSAVE_AFTER
    }
    this.revision++
    return this.#step(doc, now)
  }

  /** Time passes for the pages: text due goes out, typed text is saved, leases past their time
   * end. */
  tick(now: number): SendCmd[] {
    const cmds = this.#docs().flatMap((doc) => this.#step(doc, now))
    const replica = this.#host.replica()
    if (replica === null) return cmds
    const at = timeAt(now)
    const over = Object.values(replica.leases)
      .filter((l) => compareTimes(l.until, at) <= 0)
      .sort((a, b) => compareAscii(a.doc_id, b.doc_id))
    for (const lease of over) {
      this.#setLease(lease.doc_id, null)
      this.live.delete(lease.doc_id)
      this.#host.notice({ type: 'lease-ended', doc: lease.doc_id, mine: lease.user_id === replica.me })
    }
    return cmds
  }

  /** One page's editing moves on: a frame due goes out, typed text is saved once the person paused
   * (or left), and a page left with everything saved is let go. */
  #step(doc: string, now: number): SendCmd[] {
    const cmds: SendCmd[] = []
    const live = this.#host.live()
    const replica = this.#host.replica()
    if (replica === null) return cmds
    const me = replica.me
    const e = this.editing.get(doc)
    if (e === undefined || e.held) return cmds
    // The text, to the others: the first frame takes the page.
    if (live && e.frameDue && !e.leaving && (e.frameAt === null || now - e.frameAt >= FRAME_EVERY)) {
      e.frameAt = now
      e.frameDue = false
      cmds.push({ type: 'live', live: { kind: 'doc.frame', doc_id: doc, user_id: me, content: e.text, until: null } })
      const other = editor(replica.leases, doc, now)
      if (other === null || other === me) this.#setLease(doc, { doc_id: doc, user_id: me, until: leaseUntil(now) })
    }
    const paused = e.typedAt === null || now - e.typedAt >= AUTOSAVE_AFTER
    const retry = e.retryAt === null || now >= e.retryAt
    if (live && e.dirty() && e.saving === null && retry && (e.leaving || paused)) {
      const text = e.text
      const cmd = this.#host.begin({ type: 'SaveDoc', id: doc, base_version: e.base, content: text }, now)
      if (typeof cmd === 'string') {
        // The page went read-only (or away) here first: what was typed is kept for the person.
        const why = this.#unsavedWhy(doc)
        this.editing.delete(doc)
        this.#host.notice({ type: 'doc-unsaved', doc, mine: e.text, why })
        cmds.push(...this.#letGo(doc, me))
        return cmds
      }
      e.saving = { op: cmd.op, text }
      cmds.push(cmd)
    }
    if (e.leaving && !e.dirty() && e.saving === null) {
      this.editing.delete(doc)
      cmds.push(...this.#letGo(doc, me))
      this.revision++
    }
    return cmds
  }

  /** Lets go of a page this person holds. */
  #letGo(doc: string, me: string): SendCmd[] {
    const replica = this.#host.replica()
    if (replica === null || find(replica.leases, doc)?.user_id !== me) return []
    this.#setLease(doc, null)
    return this.#host.live() ? [{ type: 'live', live: { kind: 'doc.edit', doc_id: doc, editing: false } }] : []
  }

  /** Why typed text can't be saved here, in words. */
  #unsavedWhy(doc: string): string {
    const shown = this.#host.shown()
    if (shown === null) return "The page can't be saved now."
    const d = find(shown.docs, doc)
    if (d === undefined) return 'The page is no longer there for you.'
    if (d.project_id !== null && (find(shown.projects, d.project_id)?.archived_at ?? null) !== null) {
      return 'This project is archived, so its pages are read-only.'
    }
    if (d.archived_at !== null) return 'This page was archived before your change was saved.'
    return 'You can no longer change this page.'
  }

  /** Sets who holds a page, in the replica (leases are live state, not changed by the changes on
   * their way, and are read from there: see `editorOf`). */
  #setLease(doc: string, lease: DocLease | null): void {
    const replica = this.#host.replica()
    if (replica === null) return
    if (lease !== null) own(replica, 'leases')[doc] = lease
    else if (Object.hasOwn(replica.leases, doc)) delete own(replica, 'leases')[doc]
    this.revision++
  }

  /** A live frame about a page: its lease, or its text. */
  onLive(live: Live, now: number): SendCmd[] {
    const replica = this.#host.replica()
    if (replica === null) return []
    const me = replica.me
    switch (live.kind) {
      case 'doc.lease': {
        const doc = live.doc_id
        if (live.user_id === null || live.until === null) {
          this.#setLease(doc, null)
          this.live.delete(doc)
          return []
        }
        this.#setLease(doc, { doc_id: doc, user_id: live.user_id, until: live.until })
        if (this.live.has(doc) && this.live.get(doc)!.user !== live.user_id) this.live.delete(doc)
        return this.#taken(doc, live.user_id, me, now)
      }
      case 'doc.frame': {
        const doc = live.doc_id
        this.#setLease(doc, { doc_id: doc, user_id: live.user_id, until: live.until ?? leaseUntil(now) })
        if (live.user_id !== me) this.live.set(doc, { user: live.user_id, content: live.content })
        return this.#taken(doc, live.user_id, me, now)
      }
      default:
        return []
    }
  }

  /** Someone holds a page this person may be editing: if it's someone else, this person stops (what
   * they typed is still saved, if the server takes it). */
  #taken(doc: string, who: string, me: string, now: number): SendCmd[] {
    if (who === me) return []
    const e = this.editing.get(doc)
    if (e === undefined) return []
    e.leaving = true
    e.frameDue = false
    this.revision++
    return this.#step(doc, now)
  }

  /** Whether a change is a page save this person's editing sent. */
  isSave(op: number): boolean {
    for (const e of this.editing.values()) if (e.saving?.op === op) return true
    return false
  }

  /** The server answered a save of this person's: took it (`error` null), or not. */
  saved(op: number, error: ApiError | null, now: number): SendCmd[] {
    const doc = [...this.editing].find(([, e]) => e.saving?.op === op)?.[0]
    if (doc === undefined) return []
    const me = this.#host.replica()?.me ?? NIL
    const e = this.editing.get(doc)!
    const sent = e.saving!.text
    e.saving = null
    if (error === null) {
      e.saved = sent
      e.base += 1
      e.savedAny = true
    } else if (error.code === 'conflict') {
      const details = error.details !== null && typeof error.details === 'object' ? error.details : {}
      const d = details as { content?: unknown; version?: unknown; user_id?: unknown }
      const theirs = typeof d.content === 'string' ? d.content : ''
      const version = Number.isSafeInteger(d.version) ? (d.version as number) : e.base
      const by = typeof d.user_id === 'string' ? parseUuid(d.user_id) : null
      if (theirs === sent || theirs === e.text) {
        // Its own save landed before (its answer was lost), or nothing differs.
        e.saved = theirs
        e.base = version
        e.savedAny = true
      } else {
        e.held = true
        this.#host.notice({ type: 'doc-conflict', doc, mine: e.text, theirs, theirsVersion: version, by })
      }
    } else if (error.status === 0) {
      // Not reached: kept, and tried again in a while (and once the connection is back).
      e.retryAt = now + RETRY_AFTER
    } else {
      const why = error.code === 'editing' ? `${error.message} Your change wasn't saved.` : error.message
      this.editing.delete(doc)
      this.#host.notice({ type: 'doc-unsaved', doc, mine: e.text, why })
      this.revision++
      return this.#letGo(doc, me)
    }
    this.revision++
    return this.#step(doc, now)
  }

  /** After the replica changed: pages being edited follow saves by others when nothing typed is
   * waiting, and stop when they can't be edited any more. */
  follow(now: number): SendCmd[] {
    const cmds: SendCmd[] = []
    for (const doc of this.#docs()) {
      const shown = this.#host.shown()
      if (shown === null) continue
      const d = find(shown.docs, doc)
      const e = this.editing.get(doc)
      if (e === undefined) continue
      if (d === undefined || level(shown, d) < Level.Edit) {
        // A save on its way answers for itself; typed text not sent is kept for the person.
        e.leaving = true
        if (e.saving === null && !e.held) {
          this.editing.delete(doc)
          if (e.dirty()) this.#host.notice({ type: 'doc-unsaved', doc, mine: e.text, why: this.#unsavedWhy(doc) })
          cmds.push(...this.#letGo(doc, this.#host.replica()?.me ?? NIL))
          this.revision++
        }
        continue
      }
      // Someone else's save (or a restore): taken as the text when nothing typed waits.
      if (d.version > e.base && e.saving === null && !e.dirty() && !e.held) {
        e.replace(d.content, d.version)
        this.revision++
      }
      cmds.push(...this.#step(doc, now))
    }
    return cmds
  }

  /** The connection dropped: who holds what, and what others type, are unknown until it is back
   * (the server says again after `resume`). */
  offline(): void {
    this.live.clear()
    const replica = this.#host.replica()
    if (replica !== null && Object.keys(replica.leases).length > 0) {
      const leases = own(replica, 'leases')
      for (const doc of Object.keys(leases)) delete leases[doc]
    }
    for (const e of this.editing.values()) {
      // The text goes out again with the next key, and is saved once back.
      e.frameAt = null
      e.retryAt = null
    }
    this.revision++
  }
}

/** Whether an event is about a page (to follow pages being edited after it). */
export function aboutDocs(kind: string): boolean {
  return kind === 'doc.created' || kind === 'doc.updated' || kind === 'doc.content' || kind === 'doc.deleted'
}
