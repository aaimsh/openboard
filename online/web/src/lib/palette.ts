// Cmd-K: the commands that make sense where the page is, then (once something is typed) the
// projects, work items and modules the person can see, with the Mac app's search scoring and Arabic
// folding, the channels and the people they can see (choosing someone opens a direct message with
// them), the pages whose title or text has the words, and the messages the server finds (M5's
// `palette.rs`, the prototype's palette).
import { ACTIONS, readiness, type Action, type ActionContext } from './actions'
import type { Reader } from './markdown'
import { readerOf } from './reader'
import { Level } from './state/access'
import { channelPlace, dmCandidates, dmWith, sidebar } from './state/chat'
import { plainText, scan, type Mention } from './state/chat-rules'
import { level } from './state/docs'
import { fold } from './state/fold'
import { foldedText, search, taskRef } from './state/query'
import { compareAscii, isolated, trim, words } from './state/text'
import { compareTimes } from './state/time'
import type { ChannelRecord } from './types/ChannelRecord'
import type { DocRecord } from './types/DocRecord'
import type { MessageRecord } from './types/MessageRecord'
import type { ModuleRecord } from './types/ModuleRecord'
import type { PersonRecord } from './types/PersonRecord'
import type { ProjectRecord } from './types/ProjectRecord'
import type { Snapshot } from './types/Snapshot'
import type { TaskRecord } from './types/TaskRecord'

export type PaletteItem =
  /** `offline`: it waits for the connection; choosing it says so. */
  | { kind: 'command'; action: Action; text: string; offline: boolean }
  | { kind: 'project'; project: ProjectRecord }
  | { kind: 'task'; task: TaskRecord; ref: string }
  | { kind: 'module'; module: ModuleRecord; project: ProjectRecord }
  /** `title`: as the row shows it, `#name` or the other person's name. */
  | { kind: 'channel'; channel: ChannelRecord; title: string }
  /** Someone to message. `offline`: there is no direct message with them yet, and one can't be
   * started until the connection is back; choosing them says so. */
  | { kind: 'person'; person: PersonRecord; offline: boolean }
  /** A page whose title or text has what was typed. */
  | { kind: 'page'; page: DocRecord }
  /** A message the server found: where it is, who wrote it, and the start of its text. */
  | { kind: 'message'; message: MessageRecord; place: string; who: string; text: string }

/** Each kind's group, in the order they come. */
export const GROUPS = {
  command: 'Commands',
  project: 'Projects',
  task: 'Work items',
  module: 'Modules',
  channel: 'Channels',
  person: 'People',
  page: 'Pages',
  message: 'Messages',
} as const satisfies Record<PaletteItem['kind'], string>

/** Work items listed at most, as the Mac app did. */
const TASKS = 7

/** Pages listed at most, as the prototype's. */
const PAGES = 5

/** How much of a found message's text its row shows, in characters (the Mac app's). */
const MESSAGE_CHARS = 120

/** How long typing pauses before messages are searched for, in ms: a word typed in one go is one
 * search, not one a letter. */
export const SEARCH_PAUSE = 150

/** What the server is asked to find messages for: what was typed, once it is two characters or more
 * (the Mac app's). The answer shows only while the same is typed. */
export function messageQuery(query: string): string | null {
  const q = trim(query)
  return [...q].length < 2 ? null : q
}

/** What can be found here without the server, in the order the rows come: everything but messages. */
export function paletteItems(c: ActionContext, query: string): PaletteItem[] {
  const q = fold(query.trim())
  // In the table's order, which is its menus': Sign Out comes last, never what a stray Enter picks.
  const commands: PaletteItem[] = []
  for (const a of ACTIONS) {
    const state = a.palette ? readiness(a, c) : 'unavailable'
    if (state === 'unavailable') continue
    const text = a.paletteLabel?.(c) ?? a.name
    if (q !== '' && !fold(text).includes(q) && !fold(a.name).includes(q)) continue
    commands.push({ kind: 'command', action: a, text, offline: state === 'offline' })
  }
  if (q === '') return commands
  const snap = c.snap
  const found = search(snap, query, TASKS)
  // As the sidebar lists them; a channel is found by its name as the row shows it, `#` and all.
  const [named, dms] = sidebar(snap)
  const channels = [...named, ...dms].flatMap((channel): PaletteItem[] => {
    const title = channelPlace(snap, channel)
    return fold(title).includes(q) ? [{ kind: 'channel', channel, title }] : []
  })
  return [
    ...commands,
    ...found.projects.map((project): PaletteItem => ({ kind: 'project', project })),
    ...found.tasks.map((task): PaletteItem => ({ kind: 'task', task, ref: taskRef(snap, task) })),
    ...found.modules.flatMap((module): PaletteItem[] => {
      const project = snap.projects[module.project_id]
      return project === undefined ? [] : [{ kind: 'module', module, project }]
    }),
    ...channels,
    ...dmCandidates(snap)
      .filter((person) => fold(`${person.name} ${person.email}`).includes(q))
      .map((person): PaletteItem => ({ kind: 'person', person, offline: !c.live && !dmWith(snap, person.id) })),
    ...pages(snap, q).map((page): PaletteItem => ({ kind: 'page', page })),
  ]
}

/** A page's title and text, folded, as search reads them: the text as it reads, its mentions by
 * their names. */
const pageText = foldedText((d: DocRecord) => [d.title, plainText(d.content)])

/** The pages this person can see whose title or text has `q` (folded): live ones before archived
 * ones, those whose title has it first, then the newest saved (the Mac app's), five at most. */
function pages(snap: Snapshot, q: string): DocRecord[] {
  const found: [number, DocRecord][] = []
  for (const d of Object.values(snap.docs)) {
    if (level(snap, d) === Level.None) continue
    const [title, text] = pageText(d) as [string, string]
    const named = title.includes(q)
    if (named || text.includes(q)) found.push([(d.archived_at === null ? 0 : 2) + (named ? 0 : 1), d])
  }
  found.sort(([x, a], [y, b]) => x - y || compareTimes(b.updated_at, a.updated_at) || compareAscii(a.id, b.id))
  return found.slice(0, PAGES).map(([, d]) => d)
}

/** The rows of the messages the server found: those still there, in channels this person still
 * has, each on one line. */
export function messageItems(snap: Snapshot, found: readonly MessageRecord[]): PaletteItem[] {
  return found.flatMap((message): PaletteItem[] => {
    const channel = Object.hasOwn(snap.channels, message.channel_id) ? snap.channels[message.channel_id] : undefined
    if (message.deleted_at !== null || channel === undefined) return []
    const author = Object.hasOwn(snap.people, message.author_id) ? snap.people[message.author_id] : undefined
    const text = lineText(snap, message.body)
    return [{ kind: 'message', message, place: channelPlace(snap, channel), who: author?.name ?? 'Someone', text }]
  })
}

/** A message's start on one line, its spaces and line breaks as one space, with its mentions as its
 * chips say them: people by their names now, a work item or page this person can't see as hidden.
 * Each mention keeps its own direction, so the `@` of an Arabic name stays at its start. */
function lineText(snap: Snapshot, body: string): string {
  const reader = readerOf(snap, '')
  let out = ''
  let at = 0
  for (const { start, end, mention } of scan(body)) {
    out += body.slice(at, start) + isolated(mentionText(reader, mention, body.slice(start, end)))
    at = end
  }
  return [...words(out + body.slice(at)).join(' ')].slice(0, MESSAGE_CHARS).join('')
}

/** A mention in words, as its chip shows it (`markdown.ts`). */
function mentionText(reader: Reader, m: Mention, written: string): string {
  switch (m.kind) {
    case 'person':
      return `@${reader.person(m.id)?.name ?? m.name}`
    case 'task':
      return reader.task(m.key, m.number) === null ? '@Hidden work item' : written
    case 'doc':
      return `@${reader.page(m.id)?.title ?? 'Hidden page'}`
    case 'file':
      return m.name
  }
}
