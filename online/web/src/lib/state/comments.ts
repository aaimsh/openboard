// A work item's comments, beside the snapshot (they are not in it): read from the server when its
// sheet opens, and kept current by the project's events (`comment.*`), which carry each comment as
// it is now. Only the items whose sheets are open are kept. Comments this person posts show at once,
// as theirs "on its way", until the server has them.
import type { CommentRecord } from '../types/CommentRecord'
import type { EventEnvelope } from '../types/EventEnvelope'
import { parseUuid } from './chat-rules'
import { compareTimes } from './time'

const KINDS = new Set(['comment.created', 'comment.updated', 'comment.deleted'])

/** A comment as serde reads one from an event or an answer: null when a field is missing or of the
 * wrong kind. */
export function commentRecord(data: unknown): CommentRecord | null {
  if (typeof data !== 'object' || data === null) return null
  const d = data as Record<string, unknown>
  const id = (v: unknown) => (typeof v === 'string' ? parseUuid(v) : null)
  const time = (v: unknown) => typeof v === 'string' && !Number.isNaN(Date.parse(v))
  const maybeTime = (v: unknown) => v === null || v === undefined || time(v)
  const ids = [id(d.id), id(d.task_id), id(d.project_id), id(d.author_id)]
  if (ids.includes(null) || typeof d.body !== 'string' || !Array.isArray(d.mentions)) return null
  if (!time(d.created_at) || !maybeTime(d.edited_at) || !maybeTime(d.deleted_at)) return null
  const mentions = d.mentions.map(id)
  if (mentions.includes(null)) return null
  return {
    id: ids[0]!,
    task_id: ids[1]!,
    project_id: ids[2]!,
    author_id: ids[3]!,
    body: d.body,
    mentions: mentions as string[],
    created_at: d.created_at as string,
    edited_at: (d.edited_at as string | null | undefined) ?? null,
    deleted_at: (d.deleted_at as string | null | undefined) ?? null,
  }
}

/** Oldest first; the same moment, by id (as the server orders them). */
export function compareComments(a: CommentRecord, b: CommentRecord): number {
  return compareTimes(a.created_at, b.created_at) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0)
}

/** Which of two copies of a comment is the later: a deletion, else the later edit. */
function later(a: CommentRecord, b: CommentRecord): CommentRecord {
  if ((a.deleted_at === null) !== (b.deleted_at === null)) return a.deleted_at !== null ? a : b
  const ea = a.edited_at ?? a.created_at
  const eb = b.edited_at ?? b.created_at
  return compareTimes(eb, ea) > 0 ? b : a
}

/** One work item's comments, while its sheet is open. */
export class CommentThread {
  /** By id; null until the first answer. */
  readonly byId = new Map<string, CommentRecord>()
  loaded = false
  /** How many sheets follow it. */
  followers = 0
  /** Comments this person posted that the server doesn't have yet. */
  readonly sending = new Map<string, CommentRecord>()

  put(c: CommentRecord): void {
    const there = this.byId.get(c.id)
    this.byId.set(c.id, there === undefined ? c : later(there, c))
    this.sending.delete(c.id)
  }

  /** The comments as shown: the server's, then this person's on their way. */
  list(): CommentRecord[] {
    const out = [...this.byId.values()].sort(compareComments)
    for (const c of this.sending.values()) if (!this.byId.has(c.id)) out.push(c)
    return out
  }
}

export class Comments {
  readonly threads = new Map<string, CommentThread>()
  /** Counts loads of the workspace: comments read before one are read again. */
  reloads = 0
  /** Counts comment events on any work item, and reloads: lists read from the server about comments
   * ("Mentioned in") are read again when it moves. */
  events = 0

  follow(task: string): CommentThread {
    let thread = this.threads.get(task)
    if (thread === undefined) {
      thread = new CommentThread()
      this.threads.set(task, thread)
    }
    thread.followers++
    return thread
  }

  unfollow(task: string): void {
    const thread = this.threads.get(task)
    if (thread === undefined) return
    if (--thread.followers <= 0) this.threads.delete(task)
  }

  /** The server's answer for a work item: what events brought meanwhile stays, if later. */
  loaded(task: string, list: readonly CommentRecord[]): boolean {
    const thread = this.threads.get(task)
    if (thread === undefined) return false
    for (const c of list) thread.put(c)
    thread.loaded = true
    return true
  }

  /** A comment as the server answered it (posted, edited). */
  answered(c: CommentRecord): boolean {
    const thread = this.threads.get(c.task_id)
    if (thread === undefined) return false
    thread.put(c)
    return true
  }

  /** Takes a comment event into its work item's thread, if that is followed. Returns whether
   * anything shown changed. */
  onEvent(ev: EventEnvelope): boolean {
    if (!KINDS.has(ev.kind)) return false
    this.events++
    const c = commentRecord(ev.data)
    return c !== null && this.answered(c)
  }

  /** This person posted a comment: shown at once, until the server has it or refuses it. */
  sending(c: CommentRecord): void {
    this.threads.get(c.task_id)?.sending.set(c.id, c)
  }

  /** A comment on its way that the server refused, or that never got there. */
  unsent(task: string, id: string): void {
    this.threads.get(task)?.sending.delete(id)
  }

  /** The workspace was loaded again: events may have been missed, so what was read is read again. */
  reloaded(): void {
    this.reloads++
    this.events++
    for (const thread of this.threads.values()) thread.loaded = false
  }
}
