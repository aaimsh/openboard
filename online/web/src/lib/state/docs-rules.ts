// Pages' rules (ob_shared::docs): titles and text, the tree, and the one-editor lease. Rules only,
// no clock: callers pass `now`, in milliseconds. (Which saves fold into one revision is the
// server's alone.)
import type { DocLease } from '../types/DocLease'
import type { DocRecord } from '../types/DocRecord'
import { Invalid } from './invalid'
import { byteLength, compareAscii, trim } from './text'
import { compareTimes, timeAt } from './time'

/** The most a page's text may hold, in bytes. */
export const MAX_DOC_BYTES = 256 * 1024
/** The most characters in a page's title. */
export const MAX_DOC_TITLE = 200
/** How long the lease lasts after the holder's last frame. */
export const LEASE_SECONDS = 30
/** The least time between two frames of text from one connection. */
export const FRAME_EVERY_MS = 250
/** The title a new page gets. */
export const UNTITLED = 'Untitled'

/** A page's title as stored: one line, trimmed, not empty, not too long. */
export function docTitle(value: string): string | Invalid {
  const title = value
    .split('\n')
    .map(trim)
    .filter((line) => line !== '')
    .join(' ')
  if (title === '') return new Invalid('A page needs a title.', 'title')
  let characters = 0
  for (const _ of title) characters++
  if (characters > MAX_DOC_TITLE) {
    return new Invalid(`A page title has at most ${MAX_DOC_TITLE} characters.`, 'title')
  }
  return title
}

/** A page's text as stored: as written, with Windows line ends made plain, and not too long. */
export function docContent(value: string): string | Invalid {
  const content = value.replaceAll('\r\n', '\n')
  if (byteLength(content) > MAX_DOC_BYTES) {
    return new Invalid(`A page holds at most ${MAX_DOC_BYTES / 1024} KB of text.`, 'content')
  }
  return content
}

/** Until when a lease taken or renewed now lasts. */
export function leaseUntil(now: number): string {
  return timeAt(now + LEASE_SECONDS * 1000)
}

/** Who holds the lease now, if anyone: a lease past its time is free. */
export function holder(lease: DocLease | undefined, now: number): string | null {
  return lease !== undefined && compareTimes(lease.until, timeAt(now)) > 0 ? lease.user_id : null
}

/** Whether `me` may edit now: nobody else holds the lease. */
export function freeFor(lease: DocLease | undefined, me: string, now: number): boolean {
  const who = holder(lease, now)
  return who === null || who === me
}

/** Whether putting `page` under `parent` would put it below itself. */
export function wouldCycle(page: string, parent: string | null, parentOf: (id: string) => string | null): boolean {
  let at = parent
  // A tree already holding a loop would never end; it can't be deeper than this.
  for (let i = 0; i < 10_000; i++) {
    if (at === null) return false
    if (at === page) return true
    at = parentOf(at)
  }
  return true
}

/** Pages in their order among their siblings: by position (its bytes), then id. */
function byPlace(a: DocRecord, b: DocRecord): number {
  return compareAscii(a.position, b.position) || compareAscii(a.id, b.id)
}

/** The pages of one place (the workspace's when `project` is null), archived or not as asked, as a
 * tree: each with its depth, parents before children, each level in its order. A page whose parent
 * isn't in that list (archived, or out of reach) shows at the top. */
export function tree(docs: Record<string, DocRecord>, project: string | null, archived: boolean): [number, string][] {
  const pages = Object.values(docs).filter((d) => d.project_id === project && (d.archived_at !== null) === archived)
  const here = new Set(pages.map((d) => d.id))
  const children = new Map<string | null, DocRecord[]>()
  for (const d of pages) {
    const parent = d.parent_id !== null && here.has(d.parent_id) ? d.parent_id : null
    const list = children.get(parent)
    if (list === undefined) children.set(parent, [d])
    else list.push(d)
  }
  for (const list of children.values()) list.sort(byPlace)
  const out: [number, string][] = []
  const stack: [number, string][] = (children.get(null) ?? []).map((d): [number, string] => [0, d.id]).reverse()
  for (let next = stack.pop(); next !== undefined; next = stack.pop()) {
    out.push(next)
    const [depth, id] = next
    const under = children.get(id)
    if (under !== undefined) for (let i = under.length - 1; i >= 0; i--) stack.push([depth + 1, under[i]!.id])
  }
  return out
}

/** The page and every page under it, the page first. */
export function subtree(docs: Record<string, DocRecord>, root: string): string[] {
  const all = Object.values(docs).sort((a, b) => compareAscii(a.id, b.id))
  const out = [root]
  const seen = new Set(out)
  for (let i = 0; i < out.length; i++) {
    const id = out[i]
    for (const d of all) {
      if (d.parent_id === id && !seen.has(d.id)) {
        out.push(d.id)
        seen.add(d.id)
      }
    }
  }
  return out
}

/** The pages directly under `parent` in a place, in order, with their positions (for placing a page
 * among them). Archived pages take no place. */
export function siblings(
  docs: Record<string, DocRecord>,
  project: string | null,
  parent: string | null,
): [string, string][] {
  return Object.values(docs)
    .filter((d) => d.project_id === project && d.parent_id === parent && d.archived_at === null)
    .sort(byPlace)
    .map((d): [string, string] => [d.id, d.position])
}
