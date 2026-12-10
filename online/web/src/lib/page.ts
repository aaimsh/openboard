// A page's screen, as the desktop app drew M5's page with the prototype's words: the lists of pages
// (the sidebar's, a project's Docs tab), what shows under a page's header (who is editing it, or
// why it can only be read), the text it shows, and where it is mentioned.
import { Level } from './state/access'
import { archived, level, mentioningDoc, tree, type LiveText } from './state/docs'
import { timeKey } from './state/time'
import type { ChannelRecord } from './types/ChannelRecord'
import type { DocLease } from './types/DocLease'
import type { DocRecord } from './types/DocRecord'
import type { MessageRecord } from './types/MessageRecord'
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

/** The text a page shows: what someone else is typing while they hold it, else its saved text. */
export function shownText(doc: DocRecord, live: LiveText | undefined): string {
  return live?.content ?? doc.content
}

/** A place a page is mentioned in, for its "Mentioned in". */
export type Mention =
  | { kind: 'message'; message: MessageRecord; channel: ChannelRecord }
  | { kind: 'page'; page: DocRecord }
  | { kind: 'task'; task: TaskRecord }

/** Where a page is mentioned, among the places this person can see: the messages the server found
 * (in channels the page knows of), then pages, then work items. */
export function mentionsOf(snap: Snapshot, doc: string, messages: readonly MessageRecord[]): Mention[] {
  const [pages, tasks] = mentioningDoc(snap, doc)
  const said: Mention[] = messages.flatMap((message) => {
    const channel = Object.hasOwn(snap.channels, message.channel_id) ? snap.channels[message.channel_id] : undefined
    return channel === undefined ? [] : [{ kind: 'message' as const, message, channel }]
  })
  return [
    ...said,
    ...pages.map((page) => ({ kind: 'page' as const, page })),
    ...tasks.map((task) => ({ kind: 'task' as const, task })),
  ]
}
