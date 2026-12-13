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
//
// Chat messages are not in the replica: the store keeps the open channels' messages beside it
// (chat.ts), with who is online and typing. Who is editing a page, the text others are typing and
// this person's editing are beside it too (docs.ts).
import { ApiError } from '../api'
import type { ChannelBundle } from '../types/ChannelBundle'
import type { CommentRecord } from '../types/CommentRecord'
import type { DocLease } from '../types/DocLease'
import type { EventEnvelope } from '../types/EventEnvelope'
import type { MessageRecord } from '../types/MessageRecord'
import type { ProjectBundle } from '../types/ProjectBundle'
import type { Snapshot } from '../types/Snapshot'
import { Level } from './access'
import {
  Chat,
  TYPING_EVERY,
  Thread,
  canAddMembers,
  canEditChannel,
  canMakeChannels,
  canPostIn,
  canRemoveMember,
  channelMembers,
  type Live,
  type ShownMessage,
} from './chat'
import { mentionedPeople } from './chat-rules'
import { Comments } from './comments'
import {
  Docs,
  aboutDocs,
  canCreate,
  canEdit,
  levelUnarchived,
  parentsFor,
  type Editing,
  type LiveText,
  type Settle,
} from './docs'
import { docTitle } from './docs-rules'
import { Invalid } from './invalid'
import { applyOp, projectOf, type Op } from './ops'
import { level, myRole } from './query'
import { addBundle, addChannelBundle, applyEvent } from './replica'
import { share } from './snapshot'
import { trim, trimEnd } from './text'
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
  /** A page of a channel's messages, the newest (`before` null) or the ones before a seq, or why
   * it didn't come. */
  | { type: 'messages'; channel: string; before: number | null; result: readonly MessageRecord[] | ApiError }
  /** Who is online or typing, or a page's lease or text. */
  | { type: 'live'; live: Live }

export type PerformCmd = { type: 'perform'; op: number; change: Op }

/** A page of a channel's messages: the newest (`before` null), or the ones before a seq. */
export type FetchMessagesCmd = { type: 'fetch-messages'; channel: string; before: number | null }

/** A live frame to send: this person is typing (in a channel, or a page's text), or stops editing a
 * page. */
export type LiveCmd = { type: 'live'; live: Live }

/** From the store to the live session. */
export type Cmd =
  | { type: 'reload' }
  | { type: 'fetch-bundle'; project: string }
  | { type: 'fetch-channel'; channel: string }
  | PerformCmd
  | FetchMessagesCmd
  | LiveCmd

/** What goes out at once, as pages' editing says: a change, or a live frame. */
export type SendCmd = PerformCmd | LiveCmd

/** Something to tell the person. */
export type Notice =
  /** A change was refused; it has been taken back. */
  | { type: 'refused'; message: string; op: Op }
  /** Someone saved the notes while this person's save was on its way. Both texts are kept. */
  | { type: 'notes-conflict'; task: string; mine: string; theirs: string; theirsVersion: number }
  /** Someone (`by`) saved a page while this person's save was on its way. Both texts are kept; the
   * page waits for the person to settle it (`settleConflict`). */
  | { type: 'doc-conflict'; doc: string; mine: string; theirs: string; theirsVersion: number; by: string | null }
  /** Text typed in a page couldn't be saved (someone else is editing it, it became read-only);
   * here it is, so nothing is lost. */
  | { type: 'doc-unsaved'; doc: string; mine: string; why: string }
  /** A page's lease ran out: this person's (`mine`: they stopped typing for 30 s), or someone
   * else's. */
  | { type: 'lease-ended'; doc: string; mine: boolean }
  /** The server took an earlier version of a page as its new one (History's Restore). */
  | { type: 'restored'; doc: string }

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
  #chat = new Chat()
  #comments = new Comments()
  /** Each open channel's messages as last shown, so rows that didn't change keep their identity. */
  #shownMessages = new Map<string, { from: readonly MessageRecord[]; mine: string; list: ShownMessage[] }>()
  /** A message from the server as shown, unchanged by this person's changes. */
  #asIs = new WeakMap<MessageRecord, ShownMessage>()
  /** Pages' leases and live text, and this person's editing. */
  #docs = new Docs({
    shown: () => this.#shown,
    replica: () => this.#replica,
    live: () => this.#conn === 'live',
    begin: (op, now) => this.begin(op, now),
    notice: (notice) => this.#notices.push(notice),
  })
  /** The pages' revision the listeners were last told about. */
  #docsTold = 0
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

  /** Everything this person changed has reached the server: every change has its answer (one the
   * server took is saved even before its event comes; a refused one was taken back and the person
   * told), and no page has typed text waiting to be saved. Signing out waits for this. */
  get allSaved(): boolean {
    return this.#pending.every((p) => p.ackedAt !== null) && [...this.#docs.editing.values()].every((e) => e.allSaved())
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
    if (!allowed(shown, op) || !this.#chatAllows(shown, op)) return 'not-allowed'
    // Their message ends what others see of this person typing; the next words show again.
    if (op.type === 'PostMessage') this.#chat.typingSent.delete(op.channel_id)
    const id = ++this.#nextOp
    this.#pending.push({ id, op, at: now, ackedAt: null, seq: null })
    this.#recompute()
    return { type: 'perform', op: id, change: op }
  }

  /** Takes one update from the session. Returns what the session should do next. */
  receive(update: Update, now: number): Cmd[] {
    const cmds: Cmd[] = []
    switch (update.type) {
      case 'status': {
        if (update.conn !== 'live') {
          this.#chat.offline()
          this.#docs.offline()
        }
        const back = update.conn === 'live' && this.#conn !== 'live'
        this.#conn = update.conn
        this.#retryAt = update.retryAt ?? null
        this.#changed()
        // Typed text kept while offline is saved now.
        if (back) cmds.push(...this.#docs.tick(now))
        break
      }
      case 'snapshot':
        this.#replica = update.snapshot
        this.#chat.reloaded()
        this.#comments.reloaded()
        this.#settle()
        this.#recompute()
        cmds.push(...this.#docs.follow(now))
        break
      case 'bundle':
        if (this.#replica !== null) {
          addBundle(this.#replica, update.bundle)
          this.#recompute()
          cmds.push(...this.#docs.follow(now))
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
        let messagesChanged = false
        let pages = false
        const ask = (cmd: Cmd) => {
          if (!cmds.some((c) => JSON.stringify(c) === JSON.stringify(cmd))) cmds.push(cmd)
        }
        for (const ev of update.events) {
          if (this.#chat.onEvent(ev)) messagesChanged = true
          const commentsBefore = this.#comments.events
          if (this.#comments.onEvent(ev) || this.#comments.events !== commentsBefore) messagesChanged = true
          const applied = applyEvent(replica, ev)
          if (applied.type === 'ignored') continue
          changed = true
          if (aboutDocs(ev.kind)) pages = true
          if (applied.type === 'needs-project') ask({ type: 'fetch-bundle', project: applied.project })
          else if (applied.type === 'needs-channel') ask({ type: 'fetch-channel', channel: applied.channel })
          else if (applied.type === 'needs-resync' || applied.type === 'malformed') ask({ type: 'reload' })
        }
        if (changed) {
          this.#settle()
          this.#recompute()
          // Pages being edited follow the burst once it is all in.
          if (pages || this.#docs.editing.size > 0) cmds.push(...this.#docs.follow(now))
        } else if (messagesChanged) {
          this.#changed()
        }
        break
      }
      case 'done': {
        const p = this.#pending.find((x) => x.id === update.op)
        if (p === undefined) break
        p.ackedAt = now
        p.seq = update.seq
        if (p.op.type === 'RestoreRevision') this.#notices.push({ type: 'restored', doc: p.op.id })
        this.#settle()
        this.#recompute()
        // A page's save answers to the page's editing.
        cmds.push(...this.#docs.saved(update.op, null, now))
        break
      }
      case 'failed': {
        const i = this.#pending.findIndex((x) => x.id === update.op)
        if (i < 0) break
        const [p] = this.#pending.splice(i, 1)
        // A page's save answers to the page's editing, which keeps what was typed.
        const pageSave = this.#docs.isSave(update.op)
        if (!pageSave) this.#notices.push(refusalNotice(p!.op, update.error))
        this.#recompute()
        if (pageSave) cmds.push(...this.#docs.saved(update.op, update.error, now))
        break
      }
      case 'messages': {
        const thread = this.#chat.threads.get(update.channel)
        if (thread === undefined) break
        const result = update.result
        if (result instanceof ApiError) {
          thread.loading = false
          thread.loadingOlder = false
          // A failure to reach the server drops the connection, and the page is asked for again
          // once back; a refusal means the channel went (its event is on the way), and an answer
          // not understood won't be understood next time.
          thread.refused = result.status !== 0
        } else if (update.before === null) {
          thread.takeNewest(result)
        } else {
          thread.takeOlder(result)
        }
        this.#changed()
        break
      }
      case 'live':
        if (update.live.kind === 'doc.lease' || update.live.kind === 'doc.frame') {
          cmds.push(...this.#docs.onLive(update.live, now))
        } else if (this.#chat.onLive(update.live, this.#replica?.me ?? '', now)) {
          this.#changed()
        }
        break
    }
    if (this.#docs.revision !== this.#docsTold) this.#changed()
    return cmds
  }

  // --- Chat ---

  /** A channel's messages as shown: the ones here, with this person's on their way. Null until
   * the first page has come. A row that didn't change since the last call is the same object. */
  messages(channel: string): readonly ShownMessage[] | null {
    const thread = this.#chat.threads.get(channel)
    const me = this.#replica?.me
    if (thread === undefined || me === undefined || (!thread.loaded && thread.messages.length === 0)) return null
    const mine = this.#pending.filter((p) => chatChannel(p.op) === channel)
    // The changes on their way here, and whether each is still sending.
    const key = mine.map((p) => `${p.id}${p.ackedAt === null ? '' : '+'}`).join(' ')
    const last = this.#shownMessages.get(channel)
    if (last !== undefined && last.from === thread.messages && last.mine === key) return last.list
    const list = thread.messages.map((record) => {
      let shown = this.#asIs.get(record)
      if (shown === undefined) {
        shown = { record, sending: false }
        this.#asIs.set(record, shown)
      }
      return shown
    })
    for (const p of mine) {
      const sending = p.ackedAt === null
      const op = p.op
      // As the server stores it: trailing space trimmed, leading space kept (ob-client trimmed
      // both ends, so an indented code line moved when the server's copy came).
      const body = (text: string) => trimEnd(text)
      if (op.type === 'PostMessage') {
        if (list.some((m) => m.record.id === op.id)) continue
        const record: MessageRecord = {
          id: op.id,
          channel_id: channel,
          seq: 0,
          author_id: me,
          body: body(op.body),
          mentions: mentionedPeople(op.body),
          created_at: timeAt(p.at),
          edited_at: null,
          deleted_at: null,
        }
        list.push({ record, sending })
      } else if (op.type === 'EditMessage') {
        const i = list.findIndex((m) => m.record.id === op.id && m.record.deleted_at === null)
        const m = list[i]
        if (m === undefined) continue
        const record = { ...m.record, body: body(op.body), mentions: mentionedPeople(op.body), edited_at: timeAt(p.at) }
        list[i] = { record, sending: m.sending || sending }
      } else if (op.type === 'DeleteMessage') {
        const i = list.findIndex((m) => m.record.id === op.id)
        const m = list[i]
        if (m === undefined) continue
        const record = { ...m.record, body: '', mentions: [], deleted_at: m.record.deleted_at ?? timeAt(p.at) }
        list[i] = { record, sending: m.sending || sending }
      }
    }
    this.#shownMessages.set(channel, { from: thread.messages, mine: key, list })
    return list
  }

  /** The thread of a channel, if any page of it was asked for. */
  thread(channel: string): Readonly<Thread> | undefined {
    return this.#chat.threads.get(channel)
  }

  /** Asks for a channel's newest messages, unless they are here or on their way. */
  loadMessages(channel: string): FetchMessagesCmd | null {
    const shown = this.#shown
    if (shown === null || !Object.hasOwn(shown.channels, channel)) return null
    const known = this.#replica !== null && Object.hasOwn(this.#replica.channels, channel)
    let thread = this.#chat.threads.get(channel)
    if (thread === undefined) {
      thread = new Thread()
      this.#chat.threads.set(channel, thread)
    }
    if (thread.loaded || thread.loading || thread.refused) return null
    if (!known) {
      // Being made by this person: nothing said yet, and the server doesn't have it yet.
      thread.loaded = true
      this.#changed()
      return null
    }
    if (this.#conn !== 'live') return null
    thread.loading = true
    this.#changed()
    return { type: 'fetch-messages', channel, before: null }
  }

  /** Asks for the page before the first message here. */
  loadOlder(channel: string): FetchMessagesCmd | null {
    if (this.#conn !== 'live') return null
    const thread = this.#chat.threads.get(channel)
    const first = thread?.messages[0]
    if (thread === undefined || first === undefined || !thread.loaded || thread.loadingOlder || !thread.hasOlder()) {
      return null
    }
    thread.loadingOlder = true
    this.#changed()
    return { type: 'fetch-messages', channel, before: first.seq }
  }

  // --- A work item's comments, while its sheet is open (`comments.ts`) ---

  /** Keeps a work item's comments current while its sheet is open; returns what stops it. */
  followComments(task: string): () => void {
    this.#comments.follow(task)
    let stopped = false
    return () => {
      if (stopped) return
      stopped = true
      this.#comments.unfollow(task)
    }
  }

  /** A work item's comments as shown (this person's on their way last); null until first read. */
  comments(task: string): CommentRecord[] | null {
    const thread = this.#comments.threads.get(task)
    return thread === undefined || (!thread.loaded && thread.byId.size === 0) ? null : thread.list()
  }

  /** Whether a work item's comments were read since the workspace last loaded. */
  commentsLoaded(task: string): boolean {
    return this.#comments.threads.get(task)?.loaded === true
  }

  /** Counts comment events anywhere, and reloads (see `Comments.events`). */
  get commentEvents(): number {
    return this.#comments.events
  }

  /** Counts loads of the workspace: comments are read again after one. */
  get commentReloads(): number {
    return this.#comments.reloads
  }

  /** The server's list of a work item's comments. */
  readComments(task: string, list: readonly CommentRecord[]): void {
    if (this.#comments.loaded(task, list)) this.#changed()
  }

  /** A comment as the server answered it (posted, edited, deleted). */
  commentAnswered(c: CommentRecord): void {
    if (this.#comments.answered(c)) this.#changed()
  }

  /** A comment this person posts, shown at once. */
  commentSending(c: CommentRecord): void {
    this.#comments.sending(c)
    this.#changed()
  }

  /** Whether a comment shown is this person's, still on its way. */
  commentOnTheWay(task: string, id: string): boolean {
    const thread = this.#comments.threads.get(task)
    return thread !== undefined && thread.sending.has(id) && !thread.byId.has(id)
  }

  /** A comment on its way that never got there. */
  commentUnsent(task: string, id: string): void {
    this.#comments.unsent(task, id)
    this.#changed()
  }

  /** Counts message events anywhere, and reloads (see `Chat.messageEvents`). */
  get messageEvents(): number {
    return this.#chat.messageEvents
  }

  /** Whether someone is online now, of the people this person can see (not known while offline). */
  isOnline(user: string): boolean {
    return this.#chat.online.has(user)
  }

  /** The people typing in a channel now, not this person. */
  typingIn(channel: string, now: number): string[] {
    return this.#chat.typingIn(channel, now)
  }

  /** This person is typing in a channel: the frame that says so, at most every few seconds. */
  typing(channel: string, now: number): LiveCmd | null {
    const shown = this.#shown
    if (this.#conn !== 'live' || this.#replica === null || !Object.hasOwn(this.#replica.channels, channel)) return null
    if (shown === null || !canPostIn(shown, channel)) return null
    const sent = this.#chat.typingSent.get(channel)
    if (sent !== undefined && now - sent < TYPING_EVERY) return null
    this.#chat.typingSent.set(channel, now)
    return { type: 'live', live: { kind: 'typing', channel_id: channel, user_id: shown.me } }
  }

  // --- Pages ---

  /** The page this person is editing here, if they are (not one they left). The page reads it
   * after each change (`revision`): it changes in place. */
  docEditing(doc: string): Readonly<Editing> | undefined {
    return this.#docs.editingOf(doc)
  }

  /** Whether any page has editing under way (typing to send or save), so time should pass
   * quickly. */
  get editingAny(): boolean {
    return this.#docs.editing.size > 0
  }

  /** Who is editing a page now, if anyone. Read here, not from the snapshot shown: leases change
   * with every frame of typing, which shows no new snapshot. */
  editor(doc: string, now: number): string | null {
    return this.#docs.editorOf(doc, now)
  }

  /** Who is editing a page now, and until when, if anyone (read here, as `editor`). */
  lease(doc: string, now: number): DocLease | null {
    return this.#docs.leaseOf(doc, now)
  }

  /** The text someone else is typing in a page, while they hold it. */
  liveText(doc: string, now: number): LiveText | undefined {
    return this.#docs.liveText(doc, now)
  }

  /** The person starts editing a page, from its text as shown. Nothing is sent until they type.
   * `false` when they can't: they may only read it, or someone else is editing it. */
  startEditing(doc: string, now: number): boolean {
    return this.#docsDid(() => this.#docs.start(doc, now))
  }

  /** The person typed: the editor's whole text. It goes to the others at most every 250 ms and is
   * saved 700 ms after the last key. */
  typeDoc(doc: string, text: string, now: number): SendCmd[] {
    return this.#docsDid(() => this.#docs.type(doc, text, now))
  }

  /** The person leaves a page (views it, or goes elsewhere): what isn't saved is saved now, then
   * the page is let go. */
  stopEditing(doc: string, now: number): SendCmd[] {
    return this.#docsDid(() => this.#docs.stop(doc, now))
  }

  /** Saves what is typed in every page now, without waiting for the pause, and lets each page go
   * once saved (signing out, closing the tab). */
  saveAllNow(now: number): SendCmd[] {
    return this.#docsDid(() => this.#docs.saveAllNow(now))
  }

  /** Settles a conflict the person was shown (a `doc-conflict` notice). */
  settleConflict(
    doc: string,
    how: Settle,
    mine: string,
    theirs: string,
    theirsVersion: number,
    now: number,
  ): SendCmd[] {
    return this.#docsDid(() => this.#docs.settle(doc, how, mine, theirs, theirsVersion, now))
  }

  /** Runs a step of the pages' editing, and tells the listeners if it changed what they show. */
  #docsDid<T>(step: () => T): T {
    const out = step()
    if (this.#docs.revision !== this.#docsTold) this.#changed()
    return out
  }

  /** The checks for chat changes that need the messages, which the snapshot doesn't have: one's
   * own message, sent and not deleted. */
  #chatAllows(shown: Snapshot, op: Op): boolean {
    if (op.type !== 'EditMessage' && op.type !== 'DeleteMessage') return true
    if (!canPostIn(shown, op.channel_id)) return false
    const messages = this.messages(op.channel_id) ?? []
    return messages.some(
      ({ record: m }) => m.id === op.id && m.author_id === shown.me && m.deleted_at === null && m.seq > 0,
    )
  }

  /** Time passes: accepted changes whose event never came are dropped (it may have been filtered
   * away), typing that stopped goes, and pages move on (text sent, saved, leases ended). Returns
   * what to send. */
  tick(now: number): SendCmd[] {
    const before = this.#pending.length
    this.#pending = this.#pending.filter((p) => p.ackedAt === null || now - p.ackedAt < ACK_WAIT)
    if (this.#pending.length !== before) this.#recompute()
    if (this.#chat.expire(now)) this.#changed()
    return this.#docsDid(() => this.#docs.tick(now))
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
      this.#chat.keepOnly(shown)
      for (const channel of this.#shownMessages.keys()) {
        if (!this.#chat.threads.has(channel)) this.#shownMessages.delete(channel)
      }
    }
    this.#changed()
  }

  #changed(): void {
    this.#docsTold = this.#docs.revision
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
    case 'PostMessage':
      return canPostIn(snap, op.channel_id)
    // Checked with the messages (`Store.#chatAllows`).
    case 'EditMessage':
    case 'DeleteMessage':
      return true
    case 'MarkRead':
      return Object.hasOwn(snap.channels, op.channel_id)
    case 'CreateChannel': {
      const c = op.channel
      return (
        canMakeChannels(snap) &&
        (c.kind === 'public' || c.kind === 'private') &&
        (c.kind === 'private' || c.members.length === 0) &&
        c.members.every((u) => activePerson(snap, u))
      )
    }
    case 'UpdateChannel':
      return canEditChannel(snap, op.id)
    case 'OpenDm':
      return op.user !== snap.me && activePerson(snap, op.user)
    case 'AddChannelMember':
      return (
        canAddMembers(snap, op.channel_id) &&
        activePerson(snap, op.user) &&
        !channelMembers(snap, op.channel_id).includes(op.user)
      )
    case 'RemoveChannelMember':
      return (
        canRemoveMember(snap, op.channel_id, op.user) && channelMembers(snap, op.channel_id).includes(op.user)
      )
    case 'CreateDoc':
      return !Object.hasOwn(snap.docs, op.doc.id) && canCreate(snap, op.doc.project_id, op.doc.parent_id)
    case 'RenameDoc':
      return canEdit(snap, op.id) && !(docTitle(op.title) instanceof Invalid)
    case 'MoveDoc': {
      const doc = Object.hasOwn(snap.docs, op.id) ? snap.docs[op.id] : undefined
      return (
        doc !== undefined &&
        canEdit(snap, op.id) &&
        (op.parent_id === null || parentsFor(snap, doc).some(([, d]) => d.id === op.parent_id))
      )
    }
    case 'ArchiveDoc':
    case 'SaveDoc':
    case 'RestoreRevision':
      return canEdit(snap, op.id)
    case 'RestoreDoc': {
      const doc = Object.hasOwn(snap.docs, op.id) ? snap.docs[op.id] : undefined
      return doc !== undefined && doc.archived_at !== null && levelUnarchived(snap, doc) >= Level.Edit
    }
    default:
      return at(Level.Edit)
  }
}

/** Someone this person can see who isn't deactivated. */
function activePerson(snap: Snapshot, user: string): boolean {
  return Object.hasOwn(snap.people, user) && !snap.people[user]!.deactivated
}

/** The channel whose messages a change shows in. */
function chatChannel(op: Op): string | null {
  return op.type === 'PostMessage' || op.type === 'EditMessage' || op.type === 'DeleteMessage' ? op.channel_id : null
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
