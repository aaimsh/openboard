// Chat as the page shows it (ob_client::chat): channels in sidebar order, who is in them, who can
// post, unread counts; and the messages of the channels the person has opened, a page at a time,
// kept current by the server's events (they are not in the snapshot).
import type { ChannelRecord } from '../types/ChannelRecord'
import type { EventEnvelope } from '../types/EventEnvelope'
import type { JsonValue } from '../types/serde_json/JsonValue'
import type { MessageRecord } from '../types/MessageRecord'
import type { PersonRecord } from '../types/PersonRecord'
import type { Snapshot } from '../types/Snapshot'
import type { TaskRecord } from '../types/TaskRecord'
import { Level, canCreateChannel, canPost as postRule } from './access'
import { namedPage, namedPerson, parseUuid, scan, type Named } from './chat-rules'
import { level as docLevel } from './docs'
import { fold } from './fold'
import { isStaff } from './model'
import { levelOf, members as everyone, myRole, projects, status, taskRef } from './query'
import { compareAscii, isolated, trim } from './text'
import { compareMaybeTimes, compareTimes, readTime } from './time'

/** Messages one page asks for. */
export const MESSAGE_PAGE = 50
/** How long "is typing" shows after the last word that someone is, in milliseconds. */
export const TYPING_SHOWS = 6_000
/** How often this client says it is typing, while it is. */
export const TYPING_EVERY = 3_000

/** A record by id; nothing for an id that isn't one (an id can come from the address). */
function find<T>(table: Record<string, T>, id: string): T | undefined {
  return Object.hasOwn(table, id) ? table[id] : undefined
}

/** The channel with this id, if this person can see it. */
export function channelById(snap: Snapshot, id: string): ChannelRecord | undefined {
  return find(snap.channels, id)
}

// --- Channels ---

function byMade(a: ChannelRecord, b: ChannelRecord): number {
  return compareTimes(a.created_at, b.created_at) || compareAscii(a.id, b.id)
}

/** The sidebar's two lists: channels (public and private in the order they were made, then each
 * project's channel in project order, archived projects last) and direct messages (in the order
 * they were made). */
export function sidebar(snap: Snapshot): [ChannelRecord[], ChannelRecord[]] {
  const all = Object.values(snap.channels)
  const named = all.filter((c) => c.kind === 'public' || c.kind === 'private').sort(byMade)
  // Each project has one channel; Rust finds it in id order.
  const ofProject = new Map<string, ChannelRecord>()
  for (const c of all) {
    if (c.project_id === null) continue
    const there = ofProject.get(c.project_id)
    if (there === undefined || compareAscii(c.id, there.id) < 0) ofProject.set(c.project_id, c)
  }
  const [active, archived] = projects(snap)
  for (const project of [...active, ...archived]) {
    const c = ofProject.get(project.id)
    if (c !== undefined) named.push(c)
  }
  const dms = all.filter((c) => c.kind === 'dm').sort(byMade)
  return [named, dms]
}

/** The people in a private channel or direct message (none for the others: they follow roles and
 * project access). */
export function channelMembers(snap: Snapshot, channel: string): string[] {
  return snap.channel_members.filter((m) => m.channel_id === channel).map((m) => m.user_id)
}

/** The direct message between this person and `user`. */
export function dmWith(snap: Snapshot, user: string): ChannelRecord | undefined {
  let found: ChannelRecord | undefined
  for (const c of Object.values(snap.channels)) {
    if (c.kind !== 'dm' || (found !== undefined && compareAscii(found.id, c.id) < 0)) continue
    const people = channelMembers(snap, c.id)
    if (people.length === 2 && people.includes(user) && people.includes(snap.me)) found = c
  }
  return found
}

/** The other person in a direct message. */
export function dmOther(snap: Snapshot, channel: string): PersonRecord | undefined {
  const other = channelMembers(snap, channel).find((u) => u !== snap.me)
  return other === undefined ? undefined : find(snap.people, other)
}

/** What a channel is called: its name, or the other person's in a direct message. */
export function channelTitle(snap: Snapshot, channel: ChannelRecord): string {
  return channel.kind === 'dm' ? (dmOther(snap, channel.id)?.name ?? 'Direct message') : channel.name
}

/** A channel as a line of text names it (Cmd-K, "Mentioned in"): `#name`, or the other person's
 * name in a direct message. */
export function channelPlace(snap: Snapshot, channel: ChannelRecord): string {
  return channel.kind === 'dm' ? channelTitle(snap, channel) : `#${channel.name}`
}

/** What kind of channel it is, in words, for its header. */
export function kindText(snap: Snapshot, channel: ChannelRecord): string {
  switch (channel.kind) {
    case 'public':
      return 'Public: every member (not guests) can read and join'
    case 'private':
      return 'Private: members only'
    case 'project': {
      const project = channel.project_id === null ? undefined : find(snap.projects, channel.project_id)
      return `Project channel: follows access to ${project?.name ?? ''}`
    }
    case 'dm':
      return 'Direct message'
  }
}

function projectArchived(snap: Snapshot, channel: ChannelRecord): boolean {
  const project = channel.project_id === null ? undefined : find(snap.projects, channel.project_id)
  return project !== undefined && project.archived_at !== null
}

/** Posting, editing and deleting: in any channel one can see, but a project's channel is read-only
 * while the project is archived. */
export function canPostIn(snap: Snapshot, channel: string): boolean {
  const c = channelById(snap, channel)
  return c !== undefined && postRule(true, c.kind, projectArchived(snap, c))
}

/** Making channels: not guests. */
export function canMakeChannels(snap: Snapshot): boolean {
  const role = myRole(snap)
  return role !== undefined && canCreateChannel(role)
}

function staff(snap: Snapshot): boolean {
  const role = myRole(snap)
  return role !== undefined && isStaff(role)
}

/** Renaming and the topic: the maker, the owner and admins, for public and private channels. */
export function canEditChannel(snap: Snapshot, channel: string): boolean {
  const c = channelById(snap, channel)
  return c !== undefined && (c.kind === 'public' || c.kind === 'private') && (c.created_by === snap.me || staff(snap))
}

/** Letting people into a private channel: anyone in it who isn't a guest. */
export function canAddMembers(snap: Snapshot, channel: string): boolean {
  const role = myRole(snap)
  return channelById(snap, channel)?.kind === 'private' && role !== undefined && role !== 'guest'
}

/** Taking someone out: oneself (leaving), or anyone for the maker, the owner and admins. */
export function canRemoveMember(snap: Snapshot, channel: string, user: string): boolean {
  const c = channelById(snap, channel)
  return c?.kind === 'private' && (user === snap.me || c.created_by === snap.me || staff(snap))
}

/** The people who can be let into a private channel: active, not in it yet. */
export function channelAddable(snap: Snapshot, channel: string): PersonRecord[] {
  const inside = channelMembers(snap, channel)
  return everyone(snap).filter((p) => !p.deactivated && !inside.includes(p.id))
}

/** The people one can start a direct message with: everyone one can see, active, but oneself. */
export function dmCandidates(snap: Snapshot): PersonRecord[] {
  return everyone(snap).filter((p) => !p.deactivated && p.id !== snap.me)
}

/** Who can read a channel, of the people this person can see. */
export function readers(snap: Snapshot, channel: ChannelRecord): PersonRecord[] {
  const inside = channelMembers(snap, channel.id)
  return everyone(snap).filter((p) => {
    if (p.deactivated) return false
    switch (channel.kind) {
      case 'public':
        return p.role !== 'guest'
      case 'project':
        return channel.project_id !== null && levelOf(snap, p.id, channel.project_id) !== Level.None
      case 'private':
      case 'dm':
        return inside.includes(p.id)
    }
  })
}

/** The people the composer suggests after `@`: who can read the channel, not oneself. */
export function mentionPeople(snap: Snapshot, channel: ChannelRecord): PersonRecord[] {
  return readers(snap, channel).filter((p) => p.id !== snap.me)
}

/** Unread messages and, of those, the ones that mention this person. */
export function unread(snap: Snapshot, channel: string): [number, number] {
  const read = find(snap.reads, channel)
  return read === undefined ? [0, 0] : [read.unread, read.mentions.length]
}

// --- Messages ---

/** A message as the page shows it: from the server, or one of this person's on its way. */
export interface ShownMessage {
  readonly record: MessageRecord
  /** Sent, not accepted yet. */
  readonly sending: boolean
}

function bySeq(a: MessageRecord, b: MessageRecord): number {
  return a.seq - b.seq
}

/** Where `seq` is in messages ordered by seq: its index, or where it would go (as `-1 - index`). */
function seek(messages: readonly MessageRecord[], seq: number): number {
  let low = 0
  let high = messages.length
  while (low < high) {
    const mid = (low + high) >>> 1
    const at = messages[mid]!.seq
    if (at === seq) return mid
    if (at < seq) low = mid + 1
    else high = mid
  }
  return -1 - low
}

/** A message changes only forward (edited later, then deleted): whether `a` is a later copy of
 * the same message than `b`. */
function isNewer(a: MessageRecord, b: MessageRecord): boolean {
  const aDeleted = a.deleted_at !== null
  const bDeleted = b.deleted_at !== null
  if (aDeleted !== bDeleted) return aDeleted
  return compareMaybeTimes(a.edited_at, b.edited_at) > 0
}

/** One channel's messages that this client has: a run up to the newest, oldest first.
 *
 * Pages and events meet without gaps or stale copies because the session reads the server's frames
 * and fetches pages in one queue: every event the store takes between asking for the newest page
 * and receiving it was written before the page was read, so the page has it. */
export class Thread {
  /** A new list after every change, so a list once shown stays as it was. */
  messages: readonly MessageRecord[] = []
  /** The newest page has come since the replica was last loaded. Until then the messages shown,
   * if any, are from before and may have a gap. */
  loaded = false
  loading = false
  loadingOlder = false
  /** The server refused the page (the channel went away): not asked again until the next reload
   * or connection. */
  refused = false

  /** There are messages before the first one here (messages are never removed, only emptied, so
   * the first has seq 1). */
  hasOlder(): boolean {
    const first = this.messages[0]
    return first !== undefined && first.seq > 1
  }

  /** The newest page replaces what was here. */
  takeNewest(page: readonly MessageRecord[]): void {
    this.messages = [...page].sort(bySeq)
    this.loaded = true
    this.loading = false
  }

  /** An older page joins the front if it reaches the first message here; one that doesn't (the
   * thread was replaced while it was on its way) is dropped. */
  takeOlder(page: readonly MessageRecord[]): void {
    this.loadingOlder = false
    const sorted = [...page].sort(bySeq)
    const last = sorted.at(-1)
    const first = this.messages[0]
    if (last !== undefined && first !== undefined && last.seq + 1 >= first.seq) this.#merge(sorted)
  }

  /** A new message: the newest. */
  created(record: MessageRecord): void {
    this.#merge([record])
  }

  /** An edited or deleted message, if it is here. One before the first here is left for its page,
   * which will bring it as it is now; adding it would leave a gap. */
  changed(record: MessageRecord): boolean {
    const i = seek(this.messages, record.seq)
    if (i < 0 || !isNewer(record, this.messages[i]!)) return false
    const next = [...this.messages]
    next[i] = record
    this.messages = next
    return true
  }

  /** Takes in messages ordered by seq: two runs merged in one pass, and an older copy never
   * replaces a newer one. */
  #merge(records: readonly MessageRecord[]): void {
    const here = this.messages
    const out: MessageRecord[] = []
    const put = (m: MessageRecord) => {
      const last = out.at(-1)
      if (last === undefined || last.seq < m.seq) out.push(m)
      else if (isNewer(m, last)) out[out.length - 1] = m
    }
    let i = 0
    let j = 0
    while (i < here.length || j < records.length) {
      const a = here[i]
      const b = records[j]
      if (b === undefined || (a !== undefined && a.seq <= b.seq)) {
        put(a!)
        i++
      } else {
        put(b)
        j++
      }
    }
    this.messages = out
  }
}

/** Someone typing in a channel, until a moment (milliseconds). */
export interface Typing {
  channel: string
  user: string
  until: number
}

/** What is live and has no seq: who is online, who is typing, who is editing a page and the text
 * they are typing (`wire::Live`). Times are as `readTime` writes them. */
export type Live =
  /** Who is online now, of the people this person can see (after each `resume`). */
  | { kind: 'online'; users: string[] }
  /** Someone came online or went away. */
  | { kind: 'presence'; user_id: string; online: boolean }
  /** Someone is typing in a channel. To the server, `user_id` is ignored: it is the sender. */
  | { kind: 'typing'; channel_id: string; user_id: string }
  /** To the server: the sender starts (`editing`) or stops editing a page. */
  | { kind: 'doc.edit'; doc_id: string; editing: boolean }
  /** Who holds a page's lease now (nobody when `user_id` is null), and until when. */
  | { kind: 'doc.lease'; doc_id: string; user_id: string | null; until: string | null }
  /** A page's text in its editor, not saved yet. To the server, `user_id` and `until` are ignored:
   * it is the sender, and the frame renews their lease. */
  | { kind: 'doc.frame'; doc_id: string; user_id: string; content: string; until: string | null }
  /** A kind this version doesn't know, or one that didn't read. */
  | { kind: 'unknown' }

/** `Uuid::nil()`: what an id left out reads as. */
const NIL = '00000000-0000-0000-0000-000000000000'

const UNKNOWN: Live = { kind: 'unknown' }

type Json = { [key: string]: JsonValue | undefined }

function object(data: unknown): Json | null {
  return data !== null && typeof data === 'object' && !Array.isArray(data) ? (data as Json) : null
}

/** An id as serde reads one: a string in any of the ways `Uuid::parse_str` takes. */
function id(value: unknown): string | null {
  return typeof value === 'string' ? parseUuid(value) : null
}

/** Reads a live frame as `Live::parse` does: anything unknown or malformed is `unknown`. (Serde
 * also reads a frame's fields from an array of them, which the server never writes: unknown here.) */
export function parseLive(kind: string, data: unknown): Live {
  const d = object(data)
  if (d === null) return UNKNOWN
  switch (kind) {
    case 'online': {
      if (!Array.isArray(d.users)) return UNKNOWN
      const users = d.users.map(id)
      return users.every((u) => u !== null) ? { kind, users: users as string[] } : UNKNOWN
    }
    case 'presence': {
      const user = id(d.user_id)
      return user !== null && typeof d.online === 'boolean' ? { kind, user_id: user, online: d.online } : UNKNOWN
    }
    case 'typing': {
      const channel = id(d.channel_id)
      // The server fills in who; a frame without it reads as nobody.
      const user = d.user_id === undefined ? NIL : id(d.user_id)
      return channel !== null && user !== null ? { kind, channel_id: channel, user_id: user } : UNKNOWN
    }
    case 'doc.edit': {
      const doc = id(d.doc_id)
      return doc !== null && typeof d.editing === 'boolean' ? { kind, doc_id: doc, editing: d.editing } : UNKNOWN
    }
    case 'doc.lease': {
      const doc = id(d.doc_id)
      // An `Option` left out or null is none.
      const user = d.user_id === undefined || d.user_id === null ? null : id(d.user_id)
      const until = d.until === undefined || d.until === null ? null : readTime(d.until)
      const read = (v: unknown, as: unknown) => v === undefined || v === null || as !== null
      if (doc === null || !read(d.user_id, user) || !read(d.until, until)) return UNKNOWN
      return { kind, doc_id: doc, user_id: user, until }
    }
    case 'doc.frame': {
      const doc = id(d.doc_id)
      // The server fills in who and until when (to it, both may be left out).
      const user = d.user_id === undefined ? NIL : id(d.user_id)
      const until = d.until === undefined || d.until === null ? null : readTime(d.until)
      const untilRead = d.until === undefined || d.until === null || until !== null
      if (doc === null || user === null || typeof d.content !== 'string' || !untilRead) return UNKNOWN
      return { kind, doc_id: doc, user_id: user, content: d.content, until }
    }
    default:
      return UNKNOWN
  }
}

/** A live frame's kind and data, as `Live::kind` and `Live::data` write them. */
export function liveFrame(live: Live): { kind: string; data: JsonValue } {
  switch (live.kind) {
    case 'online':
      return { kind: live.kind, data: { users: live.users } }
    case 'presence':
      return { kind: live.kind, data: { user_id: live.user_id, online: live.online } }
    case 'typing':
      return { kind: live.kind, data: { channel_id: live.channel_id, user_id: live.user_id } }
    case 'doc.edit':
      return { kind: live.kind, data: { doc_id: live.doc_id, editing: live.editing } }
    case 'doc.lease':
      return { kind: live.kind, data: { doc_id: live.doc_id, user_id: live.user_id, until: live.until } }
    case 'doc.frame': {
      const { doc_id, user_id, content, until } = live
      return { kind: live.kind, data: { doc_id, user_id, content, until } }
    }
    case 'unknown':
      return { kind: live.kind, data: null }
  }
}

/** A message as serde reads one from an event or a page: null when a field is missing or of the
 * wrong kind. */
export function messageRecord(data: unknown): MessageRecord | null {
  const d = object(data)
  if (d === null) return null
  const time = (v: unknown) => typeof v === 'string' && !Number.isNaN(Date.parse(v))
  const maybeTime = (v: unknown) => v === null || v === undefined || time(v)
  const ids = [id(d.id), id(d.channel_id), id(d.author_id)]
  if (ids.includes(null) || !Number.isSafeInteger(d.seq) || typeof d.body !== 'string') return null
  if (!Array.isArray(d.mentions) || !time(d.created_at) || !maybeTime(d.edited_at) || !maybeTime(d.deleted_at)) {
    return null
  }
  const mentions = d.mentions.map(id)
  if (mentions.includes(null)) return null
  return {
    id: ids[0]!,
    channel_id: ids[1]!,
    seq: d.seq as number,
    author_id: ids[2]!,
    body: d.body,
    mentions: mentions as string[],
    created_at: d.created_at as string,
    edited_at: (d.edited_at as string | null | undefined) ?? null,
    deleted_at: (d.deleted_at as string | null | undefined) ?? null,
  }
}

const MESSAGE_KINDS = new Set(['message.created', 'message.updated', 'message.deleted'])

/** What the store keeps of chat beside the replica. */
export class Chat {
  readonly threads = new Map<string, Thread>()
  readonly online = new Set<string>()
  typing: Typing[] = []
  /** When this client last said it was typing, per channel. */
  readonly typingSent = new Map<string, number>()
  /** Counts message events in any channel, open or not, and reloads: lists read from the server (a
   * work item's "Mentioned in") are read again when it moves. */
  messageEvents = 0

  /** Takes a message event into the thread it belongs to, if that thread is here. Returns whether
   * anything shown changed. */
  onEvent(ev: EventEnvelope): boolean {
    if (!MESSAGE_KINDS.has(ev.kind)) return false
    this.messageEvents++
    const m = messageRecord(ev.data)
    if (m === null) return false
    let changed = false
    const created = ev.kind === 'message.created'
    if (created) {
      // Their message is here: they stopped typing.
      const before = this.typing.length
      this.typing = this.typing.filter((t) => !(t.channel === m.channel_id && t.user === m.author_id))
      changed = before !== this.typing.length
    }
    const thread = this.threads.get(m.channel_id)
    if (thread !== undefined) {
      if (created) {
        thread.created(m)
        changed = true
      } else if (thread.changed(m)) {
        changed = true
      }
    }
    return changed
  }

  /** Forgets the messages of channels the person can no longer see. */
  keepOnly(snap: Snapshot): void {
    for (const channel of this.threads.keys()) if (!Object.hasOwn(snap.channels, channel)) this.threads.delete(channel)
    this.typing = this.typing.filter((t) => Object.hasOwn(snap.channels, t.channel))
  }

  /** The replica was loaded again, so events may have been missed: threads keep their messages for
   * the moment and ask for their newest page again. */
  reloaded(): void {
    this.messageEvents++
    for (const thread of this.threads.values()) {
      thread.loaded = false
      thread.loading = false
      thread.loadingOlder = false
      thread.refused = false
    }
  }

  /** The connection is not live: who is online and typing is not known, and pages on their way
   * are lost. */
  offline(): void {
    this.online.clear()
    this.typing = []
    this.typingSent.clear()
    for (const thread of this.threads.values()) {
      thread.loading = false
      thread.loadingOlder = false
      thread.refused = false
    }
  }

  /** Takes a live frame. Returns whether anything shown changed. */
  onLive(live: Live, me: string, now: number): boolean {
    switch (live.kind) {
      case 'online': {
        const changed = live.users.length !== this.online.size || live.users.some((u) => !this.online.has(u))
        this.online.clear()
        for (const u of live.users) this.online.add(u)
        return changed
      }
      case 'presence': {
        if (live.online) {
          if (this.online.has(live.user_id)) return false
          this.online.add(live.user_id)
          return true
        }
        const before = this.typing.length
        this.typing = this.typing.filter((t) => t.user !== live.user_id)
        return this.online.delete(live.user_id) || before !== this.typing.length
      }
      case 'typing': {
        if (live.user_id === me) return false
        const until = now + TYPING_SHOWS
        const there = this.typing.find((t) => t.channel === live.channel_id && t.user === live.user_id)
        if (there !== undefined) there.until = until
        else this.typing.push({ channel: live.channel_id, user: live.user_id, until })
        return true
      }
      // Pages' frames are the store's (docs.ts).
      case 'doc.edit':
      case 'doc.lease':
      case 'doc.frame':
      case 'unknown':
        return false
    }
  }

  /** Forgets typing that stopped. Returns whether any did. */
  expire(now: number): boolean {
    const before = this.typing.length
    this.typing = this.typing.filter((t) => t.until > now)
    return before !== this.typing.length
  }

  typingIn(channel: string, now: number): string[] {
    return this.typing.filter((t) => t.channel === channel && t.until > now).map((t) => t.user)
  }
}

/** The names of the people typing, as a line: "Lina is typing…", "Lina and Omar are typing…",
 * "Several people are typing…". Names are isolated, as in the audit log, so an Arabic one keeps
 * the words after it in their place. */
export function typingLine(snap: Snapshot, people: readonly string[]): string | null {
  const names = people.flatMap((u) => {
    const p = find(snap.people, u)
    return p === undefined ? [] : [isolated(p.name)]
  })
  switch (names.length) {
    case 0:
      return null
    case 1:
      return `${names[0]} is typing…`
    case 2:
      return `${names[0]} and ${names[1]} are typing…`
    default:
      return 'Several people are typing…'
  }
}

/** Where the "New" line goes: above the first message after `mark` by someone else. */
export function firstNew(messages: readonly ShownMessage[], mark: number, me: string): string | null {
  return messages.find((m) => m.record.seq > mark && m.record.author_id !== me)?.record.id ?? null
}

// --- Mentions ---

/** How many people, work items and pages `@` offers at most. */
export const SUGGEST_PEOPLE = 4
export const SUGGEST_TASKS = 4
export const SUGGEST_PAGES = 3

/** Something `@` offers. */
export type Suggestion = { kind: 'person'; id: string } | { kind: 'task'; id: string } | { kind: 'doc'; id: string }

/** What `@query` offers, as the prototype's picker does: people from `pool` whose name or email
 * has it, then work items this person can see (not archived) whose id or title has it, those of
 * `near` first and open ones before done ones, then pages they can see (not archived) whose title
 * has it, `near`'s first, then the newest. */
export function suggestions(
  snap: Snapshot,
  pool: readonly PersonRecord[],
  near: string | null,
  query: string,
): Suggestion[] {
  const q = fold(trim(query))
  const out: Suggestion[] = pool
    .filter((p) => fold(`${p.name} ${p.email}`).includes(q))
    .slice(0, SUGGEST_PEOPLE)
    .map((p) => ({ kind: 'person', id: p.id }))
  const done = (t: TaskRecord) => (status(snap, t) === 'done' ? 1 : 0)
  const tasks = Object.values(snap.tasks)
    .filter((t) => t.archived_at === null && t.number > 0 && Object.hasOwn(snap.projects, t.project_id))
    .filter((t) => q === '' || fold(`${taskRef(snap, t)} ${t.title}`).includes(q))
    .sort((a, b) => {
      const nearA = a.project_id === near ? 1 : 0
      const nearB = b.project_id === near ? 1 : 0
      return nearB - nearA || done(a) - done(b) || compareTimes(b.updated_at, a.updated_at) || compareAscii(a.id, b.id)
    })
  for (const t of tasks.slice(0, SUGGEST_TASKS)) out.push({ kind: 'task', id: t.id })
  const pages = Object.values(snap.docs)
    .filter((d) => d.archived_at === null && docLevel(snap, d) > Level.None)
    .filter((d) => q === '' || fold(d.title).includes(q))
    .sort((a, b) => {
      const nearA = a.project_id !== null && a.project_id === near ? 1 : 0
      const nearB = b.project_id !== null && b.project_id === near ? 1 : 0
      return nearB - nearA || compareTimes(b.updated_at, a.updated_at) || compareAscii(a.id, b.id)
    })
  for (const d of pages.slice(0, SUGGEST_PAGES)) out.push({ kind: 'doc', id: d.id })
  return out
}

/** What picking a suggestion writes, and for a person or a page, the name it stands for. */
export function insertion(snap: Snapshot, s: Suggestion): [string, Named | null] | null {
  if (s.kind === 'person') {
    const p = find(snap.people, s.id)
    if (p === undefined) return null
    const n = namedPerson(p.id, p.name)
    return [n.shown, n]
  }
  if (s.kind === 'doc') {
    const d = find(snap.docs, s.id)
    if (d === undefined) return null
    const n = namedPage(d.id, d.title)
    return [n.shown, n]
  }
  const t = find(snap.tasks, s.id)
  return t === undefined ? null : [`@${taskRef(snap, t)}`, null]
}

/** The people `@` suggests in a work item's notes: everyone who can see its project, oneself too
 * (as the prototype's notes picker does). */
export function notePeople(snap: Snapshot, project: string): PersonRecord[] {
  return everyone(snap).filter((p) => !p.deactivated && levelOf(snap, p.id, project) !== Level.None)
}

/** The work item `KEY-N` names, if this person can see it. */
export function taskByRef(snap: Snapshot, key: string, number: number): TaskRecord | undefined {
  const project = Object.values(snap.projects).find((p) => p.key === key)
  if (project === undefined) return undefined
  return Object.values(snap.tasks).find((t) => t.project_id === project.id && t.number === number)
}

/** The work items whose notes mention `task` (not archived, of projects this person can see):
 * part of its "Mentioned in" list. */
export function mentionedInNotes(snap: Snapshot, task: TaskRecord): TaskRecord[] {
  const project = find(snap.projects, task.project_id)
  if (project === undefined) return []
  // Every mention of the project's items has this in it; most notes don't, and aren't scanned.
  const marker = `@${project.key}-`
  return Object.values(snap.tasks)
    .filter((t) => t.id !== task.id && t.archived_at === null && Object.hasOwn(snap.projects, t.project_id))
    .filter(
      (t) =>
        t.notes.includes(marker) &&
        scan(t.notes).some(
          (f) => f.mention.kind === 'task' && f.mention.key === project.key && f.mention.number === task.number,
        ),
    )
    .sort((a, b) => compareTimes(b.updated_at, a.updated_at) || compareAscii(a.id, b.id))
}
