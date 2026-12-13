// A page's screen, as the desktop app drew M5's page with the prototype's words: the lists of pages
// (the sidebar's, a project's Docs tab), what shows under a page's header (who is editing it, or
// why it can only be read), the text it shows, and where it is mentioned; and editing it: when the
// editor shows, whom `@` offers, how the text stands, saving the title, and what the person is told
// when a lease ends or a save crosses someone else's; its History and where Move puts it, and why
// a page can't be made somewhere.
import type { Overlay } from './overlay'
import { Level } from './state/access'
import { notePeople } from './state/chat'
import {
  archived,
  canCreate,
  crumbs,
  level,
  mentioningDoc,
  parentsFor,
  tree,
  visibleDoc,
  type LiveText,
  type SaveState,
} from './state/docs'
import { docTitle } from './state/docs-rules'
import { Invalid } from './state/invalid'
import type { Op } from './state/ops'
import { members } from './state/query'
import { trim } from './state/text'
import { timeKey } from './state/time'
import type { ChannelRecord } from './types/ChannelRecord'
import type { CommentRecord } from './types/CommentRecord'
import type { DocLease } from './types/DocLease'
import type { DocRecord } from './types/DocRecord'
import type { MessageRecord } from './types/MessageRecord'
import type { PersonRecord } from './types/PersonRecord'
import type { RevisionRecord } from './types/RevisionRecord'
import type { Snapshot } from './types/Snapshot'
import type { TaskRecord } from './types/TaskRecord'

/** A place's pages for its list (the workspace's when `project` is null), of those this person can
 * see: the live ones as a tree, with their depth, then the archived ones, newest archived first, at
 * the top level. */
export function pageRows(snap: Snapshot, project: string | null): [number, DocRecord][] {
  const rows = [...tree(snap, project), ...archived(snap, project).map((d): [number, DocRecord] => [0, d])]
  // The server sends only pages the person can see; one that stopped being visible goes here first.
  return rows.filter(([, d]) => level(snap, d) > Level.None)
}

/** What shows under a page's header. */
export type PageNote =
  /** Someone else is editing it: this person sees their text as they type, and can edit it once
   * they stop, if they may edit it at all. */
  | { kind: 'editing'; user: string; name: string; seconds: number; canEdit: boolean }
  /** It can only be read here, and why. */
  | { kind: 'read-only'; text: string }

/** What shows under the header of a page this person reads, given who holds it now. */
export function pageNote(snap: Snapshot, doc: DocRecord, lease: DocLease | null, now: number): PageNote | null {
  const mine = level(snap, doc)
  if (lease !== null && lease.user_id !== snap.me) {
    const person = Object.hasOwn(snap.people, lease.user_id) ? snap.people[lease.user_id] : undefined
    return {
      kind: 'editing',
      user: lease.user_id,
      name: person?.name ?? 'Someone',
      seconds: secondsLeft(lease.until, now),
      canEdit: mine >= Level.Edit,
    }
  }
  return mine >= Level.Edit ? null : { kind: 'read-only', text: readOnlyWhy(snap, doc) }
}

/** Why a page this person can see can only be read: its project or itself is archived, or they
 * only view its project (a workspace page is read-only only when archived). */
function readOnlyWhy(snap: Snapshot, doc: DocRecord): string {
  const project = doc.project_id !== null && Object.hasOwn(snap.projects, doc.project_id) ? doc.project_id : null
  if (project !== null && snap.projects[project]!.archived_at !== null) {
    return 'This project is archived, so its pages are read-only.'
  }
  if (doc.archived_at !== null) return 'This page is archived, so it is read-only.'
  return 'View only: you can view this project.'
}

/** Whole seconds until a server time, at least 1: a lease ends in a second until it has ended. */
export function secondsLeft(until: string, now: number): number {
  // Read to the millisecond, as every browser reads a time.
  const at = Date.parse(`${timeKey(until).slice(0, 23)}Z`)
  return Number.isFinite(at) ? Math.max(1, Math.ceil((at - now) / 1000)) : 1
}

/** The text a page shows: what someone else is typing while they hold it, else what this person
 * typed (`typed`, while they edit it here), else its saved text. */
export function shownText(doc: DocRecord, live: LiveText | undefined, typed?: string): string {
  return live?.content ?? typed ?? doc.content
}

/** A place a page is mentioned in, for its "Mentioned in". */
export type Mention =
  | { kind: 'message'; message: MessageRecord; channel: ChannelRecord }
  | { kind: 'page'; page: DocRecord }
  | { kind: 'task'; task: TaskRecord }
  | { kind: 'comment'; comment: CommentRecord; task: TaskRecord }

/** Where a page is mentioned, among the places this person can see: the messages the server found
 * (in channels the page knows of), then pages, then work items, then comments on work items (the
 * page knows of). */
export function mentionsOf(
  snap: Snapshot,
  doc: string,
  messages: readonly MessageRecord[],
  comments: readonly CommentRecord[] = [],
): Mention[] {
  const [pages, tasks] = mentioningDoc(snap, doc)
  const said: Mention[] = messages.flatMap((message) => {
    const channel = Object.hasOwn(snap.channels, message.channel_id) ? snap.channels[message.channel_id] : undefined
    return channel === undefined ? [] : [{ kind: 'message' as const, message, channel }]
  })
  return [
    ...said,
    ...pages.map((page) => ({ kind: 'page' as const, page })),
    ...tasks.map((task) => ({ kind: 'task' as const, task })),
    ...comments.flatMap((comment) => {
      const task = Object.hasOwn(snap.tasks, comment.task_id) ? snap.tasks[comment.task_id] : undefined
      return task === undefined ? [] : [{ kind: 'comment' as const, comment, task }]
    }),
  ]
}

// --- Editing ---

/** Whether a page shows its editor: to someone who can edit it, whose editing is under way (it
 * starts as the page opens), while nobody else holds the page and they haven't picked View. The
 * store ends this person's editing as someone else's lease comes live, but a snapshot loaded again
 * (back too late to resume) can bring that lease while it is still under way. */
export function showsEditor(
  canWrite: boolean,
  editing: boolean,
  holder: string | null,
  me: string,
  reading: boolean,
): boolean {
  return canWrite && editing && (holder === null || holder === me) && !reading
}

/** Whom `@` offers in a page: the people who can read it (not deactivated), this person too. A
 * workspace page is for everyone but guests. */
export function pagePeople(snap: Snapshot, doc: DocRecord): PersonRecord[] {
  if (doc.project_id !== null) return notePeople(snap, doc.project_id)
  return members(snap).filter((p) => !p.deactivated && p.role !== 'guest')
}

/** How the text this person types stands, for the page's header: the version, while nothing was
 * typed; saving; saved, at its version; or waiting to be saved once the connection is back. */
export function saveText(state: SaveState | null, version: number): string {
  switch (state?.kind) {
    case 'saving':
      return 'Saving…'
    case 'saved':
      return `Saved · v${state.version}`
    case 'waiting':
      return 'Not saved yet: saves when back online'
    default:
      return `v${version}`
  }
}

/** What saving a page's title as typed does: nothing (it is the title), goes back to the title (an
 * empty one, or one that is the title once trimmed), renames the page, or says why it can't. */
export type TitleSave =
  | { kind: 'keep' }
  | { kind: 'revert'; title: string }
  | { kind: 'rename'; title: string }
  | { kind: 'invalid'; message: string }

export function titleSave(typed: string, current: string): TitleSave {
  if (typed === current) return { kind: 'keep' }
  const title = docTitle(typed)
  if (title instanceof Invalid) {
    return trim(typed) === '' ? { kind: 'revert', title: current } : { kind: 'invalid', message: title.message }
  }
  return title === current ? { kind: 'revert', title: current } : { kind: 'rename', title }
}

/** What the person is told when a lease on the page in view ends: their own (they stopped typing),
 * or someone else's, on a page they can edit now. */
export function leaseEndedText(mine: boolean, canEdit: boolean): string | null {
  if (mine) return 'You stopped typing for 30 s, so your edit lease was released.'
  return canEdit ? 'The edit lease expired. You can edit this page now.' : null
}

/** Who saved the text this person's save crossed, by name, or "someone". */
export function conflictBy(snap: Snapshot, by: string | null): string {
  return (by !== null && Object.hasOwn(snap.people, by) ? snap.people[by]?.name : undefined) ?? 'someone'
}

// --- History, Move, New page ---

/** What a version of a page was, and who made it: someone this person can't see is "Someone". */
export function revisionLine(
  snap: Snapshot,
  r: RevisionRecord,
): { did: string; name: string; person: PersonRecord | undefined } {
  const did = r.note === 'created' ? 'Created' : r.note === 'edited' ? 'Edited' : 'Restored'
  const person = r.actor_id !== null && Object.hasOwn(snap.people, r.actor_id) ? snap.people[r.actor_id] : undefined
  return { did, name: person?.name ?? 'Someone', person }
}

/** Whether this person can restore an earlier version of a page: they edit it, and nobody else is
 * editing it now (`holder`). */
export function canRestore(snap: Snapshot, doc: DocRecord, holder: string | null): boolean {
  return level(snap, doc) >= Level.Edit && (holder === null || holder === snap.me)
}

/** A place Move can put a page: under `parent`, or at the top of its place (`parent` null, `title`
 * the place's name), with its depth in the list, and whether the page is there now. */
export interface MoveRow {
  parent: string | null
  depth: number
  title: string
  here: boolean
}

/** Where a page can go: the top of its place, or under one of its place's live pages this person
 * can edit (not the page itself or one below it), in tree order. */
export function moveRows(snap: Snapshot, doc: DocRecord): MoveRow[] {
  return [
    { parent: null, depth: 0, title: crumbs(snap, doc)[0]!, here: doc.parent_id === null },
    ...parentsFor(snap, doc).map(([depth, d]) => ({
      parent: d.id,
      depth: depth + 1,
      title: d.title,
      here: doc.parent_id === d.id,
    })),
  ]
}

/** Moving a page under `parent`, last there with the pages under it; nothing where it is now. */
export function moveOp(doc: DocRecord, parent: string | null): Op | null {
  if (doc.parent_id === parent) return null
  return { type: 'MoveDoc', id: doc.id, parent_id: parent, after: null, before: null }
}

/** Why this person can't make a page in the workspace (`project` null) or a project; null when they
 * can. */
export function cannotCreate(snap: Snapshot, project: string | null): string | null {
  if (canCreate(snap, project, null)) return null
  if (project === null) return "Guests can't make workspace pages. Your project pages are in each project."
  const p = Object.hasOwn(snap.projects, project) ? snap.projects[project] : undefined
  return p !== undefined && p.archived_at !== null
    ? 'This project is archived, so its pages are read-only.'
    : 'You can view this project, not edit it.'
}

/** Whether a page's dialog stays open: History while the page can be seen, Move while it can be
 * moved. Other dialogs aren't a page's. */
export function pageDialogStays(snap: Snapshot, overlay: Overlay): boolean {
  if (overlay.kind !== 'page-history' && overlay.kind !== 'move-page') return true
  const doc = visibleDoc(snap, overlay.doc)
  if (doc === undefined) return false
  return overlay.kind === 'page-history' || level(snap, doc) >= Level.Edit
}
