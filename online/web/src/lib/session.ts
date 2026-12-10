// The live session (ob_client::session): loads the snapshot, keeps the WebSocket open, resumes
// after a drop, fetches bundles and reloads when the store asks, and sends the person's changes
// one at a time, in the order they were made.
//
// The server greets with `hello`; the session answers `resume` with the seq of the last event the
// store has, and the server sends every event after it (or `resync` when that is too old). Frames
// and the store's requests are taken one at a time, in order: while the snapshot or a bundle is on
// its way, the frames that come meanwhile wait, so nothing is applied under what the answer
// replaces. Frames that come together reach the store together, as one change on screen.
//
// A dropped connection comes back by itself after 1 s, then 2, 4, 8, 16 and every 30 s; after 1 s
// again once it was live. A connection that goes quiet is asked whether it still works (browsers
// can't see the server's pings), so a laptop that slept finds out soon. The person is signed out
// when the server closes with 4401 or answers 401.
//
// Chat: the channels the page shows are followed. Their pages of messages are fetched in the same
// queue as the frames, so every event the store takes before a page was written before the page
// was read, and pages and events meet without gaps (see state/chat.ts). Who is online and typing
// comes in live frames, which carry no seq; this person's typing goes out as one.
//
// Pages: what the store says to do goes out as it says it: a page's text in a live frame, its save
// with the other changes, in order. Time passes for the store once a second, and ten times a
// second while a page is being edited (its text goes out at most every 250 ms and is saved 700 ms
// after the last key). A save goes so that it still reaches the server if the tab closes on it.
import { ApiError, send, type Answer, type SendOptions } from './api'
import { callRequest, type Call } from './state/calls'
import { MESSAGE_PAGE, liveFrame, messageRecord, parseLive, type Live } from './state/chat'
import type { Settle } from './state/docs'
import { request as requestOf, type Op } from './state/ops'
import type { Cmd, FetchMessagesCmd, PerformCmd, Refusal, SendCmd, Store, Update } from './state/store'
import { byteLength } from './state/text'
import type { ChannelBundle } from './types/ChannelBundle'
import type { ClientFrame } from './types/ClientFrame'
import type { EventEnvelope } from './types/EventEnvelope'
import type { MessageRecord } from './types/MessageRecord'
import type { ProjectBundle } from './types/ProjectBundle'
import type { ServerFrame } from './types/ServerFrame'
import type { Snapshot } from './types/Snapshot'

/** Close codes the server uses (`ob_server::realtime::ws`). */
export const CLOSE_SLOW = 4008
export const CLOSE_SIGNED_OUT = 4401

/** The longest wait between attempts, in seconds. */
export const MAX_BACKOFF = 30
/** How long a connection may stay quiet before the session asks whether it still works. */
export const QUIET_MS = 25_000
/** How long the server may take to greet, or to answer that question. */
export const ANSWER_MS = 10_000
/** How often time passes for the store, and how often while a page is being edited. */
export const TICK_MS = 1000
export const EDITING_TICK_MS = 100
/** The most a request may carry and still be sent so that it outlives the tab: browsers allow
 * 64 KiB for all such requests at once (one save goes at a time), and this leaves room for what a
 * browser may count besides the body. */
export const KEEPALIVE_BYTES = 60_000

const OPEN = 1

/** A page of messages as the server sends it, or null when it isn't one. */
function page(data: unknown): MessageRecord[] | null {
  if (!Array.isArray(data)) return null
  const records = data.map(messageRecord)
  return records.every((m) => m !== null) ? (records as MessageRecord[]) : null
}

/** Sends a request to the API: `send` in the app, a fake server in tests. */
export type Requester = (
  method: string,
  path: string,
  body?: unknown,
  options?: SendOptions,
) => Promise<Answer<unknown>>

export interface SessionOptions {
  workspace: string
  store: Store
  request?: Requester
  /** Makes the socket (tests pass a fake). */
  open?: (url: string) => WebSocket
  /** Where the page is (tests pass their own). */
  location?: { protocol: string; host: string }
}

export function liveUrl(workspace: string, location: { protocol: string; host: string }): string {
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws'
  return `${scheme}://${location.host}/api/v1/workspaces/${workspace}/ws`
}

/** What the store asks the session to fetch. */
type Ask = Exclude<Cmd, SendCmd>

/** What one connection takes, in order. */
type Item = { type: 'frame'; frame: ServerFrame } | { type: 'ask'; cmd: Ask } | { type: 'load' }

/** What goes to the server in order: changes, and calls with the page waiting for their answer. */
type Outgoing =
  | { type: 'change'; cmd: PerformCmd }
  | { type: 'call'; call: Call; answered: (data: unknown) => void; failed: (error: ApiError) => void }

/** One connection's life. A new connection makes a new one; work for an old one stops. */
class Connection {
  readonly socket: WebSocket
  readonly items: Item[] = []
  taking = false
  scheduled = false
  /** The server said hello. */
  greeted = false
  /** Requests from the store taken but not done: if the connection drops before they are, the
   * next one starts from a snapshot. (Not pages of messages: the store asks for those again.) */
  owed = 0
  quiet: ReturnType<typeof setTimeout> | null = null

  constructor(socket: WebSocket) {
    this.socket = socket
  }
}

export class Session {
  readonly #workspace: string
  readonly #store: Store
  readonly #request: Requester
  readonly #open: (url: string) => WebSocket
  readonly #location: { protocol: string; host: string } | undefined
  #conn: Connection | null = null
  /** The seq of the last event the store has; null until a snapshot is loaded. */
  #cursor: number | null = null
  #backoff = 1
  #retry: ReturnType<typeof setTimeout> | null = null
  #ticker: ReturnType<typeof setTimeout> | null = null
  /** When the next tick comes. */
  #tickAt = 0
  #stopped = false
  #outgoing: Outgoing[] = []
  #sending = false
  /** Waiting for every change and call queued to have its answer (`settled`). */
  #waiting: (() => void)[] = []
  /** The channels the page shows, with how many of its parts show each. */
  readonly #followed = new Map<string, number>()

  constructor(options: SessionOptions) {
    this.#workspace = options.workspace
    this.#store = options.store
    this.#request = options.request ?? ((method, path, body, how) => send(method, path, body, undefined, how))
    this.#open = options.open ?? ((url) => new WebSocket(url))
    this.#location = options.location
  }

  start(): void {
    this.#connect()
    this.#schedule()
  }

  /** Closes for good. Changes on their way still get their answers. */
  stop(): void {
    this.#stopped = true
    if (this.#retry !== null) clearTimeout(this.#retry)
    if (this.#ticker !== null) clearTimeout(this.#ticker)
    this.#retry = null
    this.#ticker = null
    this.#end(this.#conn)
  }

  /** Time passes for the store (`Store.tick`): accepted changes whose event never comes stop
   * showing, typing that stopped goes, and pages move on (their text sent and saved, leases ended). */
  #tick(): void {
    this.#ticker = null
    this.#run(this.#store.tick(Date.now()))
    this.#schedule()
  }

  /** Sets the next tick: soon while a page is being edited, else in a second. A tick set for later
   * than that comes sooner instead. Each tick sets the next at the pace it needs; starting to edit
   * can't wait for that, as typing follows at once. */
  #schedule(): void {
    if (this.#stopped) return
    const wait = this.#store.editingAny ? EDITING_TICK_MS : TICK_MS
    const at = Date.now() + wait
    if (this.#ticker !== null) {
      if (this.#tickAt <= at) return
      clearTimeout(this.#ticker)
    }
    this.#tickAt = at
    this.#ticker = setTimeout(() => this.#tick(), wait)
  }

  /** Resolves once every change and call made so far has its answer (signing out waits for it). */
  settled(): Promise<void> {
    // Whatever is queued is being sent (`#queue`).
    if (!this.#sending) return Promise.resolve()
    return new Promise((resolve) => this.#waiting.push(resolve))
  }

  // --- Pages ---

  /** The person starts editing a page (`Store.startEditing`): false when they can't. */
  startEditing(doc: string): boolean {
    const started = this.#store.startEditing(doc, Date.now())
    this.#schedule()
    return started
  }

  /** The person typed in a page: the editor's whole text. */
  typeDoc(doc: string, text: string): void {
    this.#run(this.#store.typeDoc(doc, text, Date.now()))
  }

  /** The person leaves a page: what isn't saved is saved now, then the page is let go. */
  stopEditing(doc: string): void {
    this.#run(this.#store.stopEditing(doc, Date.now()))
  }

  /** Saves what is typed in every page now, and lets each page go once saved (signing out,
   * closing the tab). */
  saveAllNow(): void {
    this.#run(this.#store.saveAllNow(Date.now()))
  }

  /** Settles a conflict the person was shown. */
  settleConflict(doc: string, how: Settle, mine: string, theirs: string, theirsVersion: number): void {
    this.#run(this.#store.settleConflict(doc, how, mine, theirs, theirsVersion, Date.now()))
  }

  /** Sends what the store says to: changes to the server, in order with the others, and live frames
   * on the connection. */
  #run(cmds: readonly SendCmd[]): void {
    for (const cmd of cmds) {
      if (cmd.type === 'perform') this.#queue({ type: 'change', cmd })
      else this.#sendLive(cmd.live)
    }
  }

  /** A live frame the store sends (only while live, after the resume; one lost on the way is no
   * loss, the saved text follows). */
  #sendLive(live: Live): void {
    const conn = this.#conn
    if (conn !== null) this.#send(conn, { t: 'live', ...liveFrame(live) })
  }

  #queue(next: Outgoing): void {
    this.#outgoing.push(next)
    if (!this.#sending) void this.#sendChanges()
  }

  /** Shows the change at once and sends it, or says why it can't be made. */
  change(op: Op): Refusal | null {
    const begun = this.#store.begin(op, Date.now())
    if (typeof begun === 'string') return begun
    this.#queue({ type: 'change', cmd: begun })
    return null
  }

  /** Asks the server for something whose answer the page needs (a new invite link, the audit
   * log), after the changes made before it: an invite naming a project made a moment ago gets
   * there after that project. Fails with the server's refusal, or with status 0 when it never
   * got there or the session has ended. */
  call<T>(call: Call): Promise<T> {
    if (this.#stopped) return Promise.reject(new ApiError(0, 'offline', 'Signed out.'))
    return new Promise<T>((resolve, reject) => {
      this.#queue({ type: 'call', call, answered: (data) => resolve(data as T), failed: reject })
    })
  }

  /** The browser says the network is gone: the connection is dropped now instead of when it
   * goes quiet. Tries go on, since the browser can be wrong. */
  networkLost(): void {
    if (this.#conn !== null) this.#drop(this.#conn)
  }

  /** Tries now instead of waiting, as when the browser says it is online again. */
  retryNow(): void {
    if (this.#retry === null || this.#stopped) return
    clearTimeout(this.#retry)
    this.#connect()
  }

  /** The page shows a channel: its newest messages are fetched now, and again whenever the store
   * needs them (after a reload, or a page lost with the connection), until the function this
   * returns is called. */
  follow(channel: string): () => void {
    this.#followed.set(channel, (this.#followed.get(channel) ?? 0) + 1)
    this.#askMessages()
    let followed = true
    return () => {
      if (!followed) return
      followed = false
      const n = (this.#followed.get(channel) ?? 1) - 1
      if (n > 0) this.#followed.set(channel, n)
      else this.#followed.delete(channel)
    }
  }

  /** Fetches the page of messages before the first one the store has of a channel. */
  loadOlder(channel: string): void {
    const conn = this.#conn
    const cmd = conn === null ? null : this.#store.loadOlder(channel)
    if (conn !== null && cmd !== null) this.#take(conn, { type: 'ask', cmd })
  }

  /** This person is typing in a channel: the others are told, at most every few seconds. */
  typing(channel: string): void {
    const conn = this.#conn
    const cmd = conn === null ? null : this.#store.typing(channel, Date.now())
    if (conn !== null && cmd !== null) this.#send(conn, { t: 'live', ...liveFrame(cmd.live) })
  }

  /** Gives the store an update and does what it says, except what it asks to fetch, which is
   * returned: after a burst of events, that comes before the frames after them. (Only events make
   * the store ask.) */
  #update(update: Update): Ask[] {
    const cmds = this.#store.receive(update, Date.now())
    this.#run(cmds.filter((cmd): cmd is SendCmd => cmd.type === 'perform' || cmd.type === 'live'))
    this.#askMessages()
    return cmds.filter((cmd): cmd is Ask => cmd.type !== 'perform' && cmd.type !== 'live')
  }

  /** Asks for the newest messages of the channels followed that need them. */
  #askMessages(): void {
    const conn = this.#conn
    if (conn === null) return
    for (const channel of this.#followed.keys()) {
      const cmd = this.#store.loadMessages(channel)
      if (cmd !== null) this.#take(conn, { type: 'ask', cmd })
    }
  }

  #connect(): void {
    this.#retry = null
    this.#update({ type: 'status', conn: 'connecting' })
    const conn = new Connection(this.#open(liveUrl(this.#workspace, this.#location ?? globalThis.location)))
    this.#conn = conn
    conn.socket.onmessage = (message: MessageEvent) => {
      if (this.#conn !== conn) return
      let frame: ServerFrame
      try {
        frame = JSON.parse(String(message.data)) as ServerFrame
      } catch {
        return
      }
      // Greeted as the frame comes, even while a snapshot holds the frames up.
      if (frame.t === 'hello') conn.greeted = true
      this.#listen(conn, QUIET_MS)
      this.#take(conn, { type: 'frame', frame })
    }
    conn.socket.onclose = (event: CloseEvent) => {
      if (this.#conn === conn) void this.#closed(conn, event.code)
    }
    // The server must greet in time.
    this.#listen(conn, ANSWER_MS)
    // The snapshot loads while the socket opens.
    if (this.#cursor === null) this.#take(conn, { type: 'load' })
  }

  /** Waits `ms` for a frame: a greeted connection is then asked whether it still works and has
   * `ANSWER_MS` to answer; one that isn't greeted yet is given up. */
  #listen(conn: Connection, ms: number): void {
    if (conn.quiet !== null) clearTimeout(conn.quiet)
    conn.quiet = setTimeout(() => {
      if (this.#conn !== conn) return
      if (!conn.greeted || ms === ANSWER_MS) {
        this.#drop(conn)
        return
      }
      this.#send(conn, { t: 'ping' })
      this.#listen(conn, ANSWER_MS)
    }, ms)
  }

  #take(conn: Connection, item: Item): void {
    conn.items.push(item)
    // Frames that come together are taken together.
    if (conn.taking || conn.scheduled) return
    conn.scheduled = true
    setTimeout(() => {
      conn.scheduled = false
      void this.#takeAll(conn)
    }, 0)
  }

  async #takeAll(conn: Connection): Promise<void> {
    if (conn.taking) return
    conn.taking = true
    try {
      while (this.#conn === conn && conn.items.length > 0) {
        const item = conn.items.shift()!
        if (item.type === 'frame' && item.frame.t === 'ev') {
          const events: EventEnvelope[] = [item.frame]
          for (let next = conn.items[0]; next?.type === 'frame' && next.frame.t === 'ev'; next = conn.items[0]) {
            events.push(next.frame)
            conn.items.shift()
          }
          const first = this.#update({ type: 'events', events })
          this.#cursor = Math.max(this.#cursor ?? 0, events.at(-1)!.seq)
          // What the store asks for comes before the frames after these.
          conn.items.unshift(...first.map((cmd) => ({ type: 'ask', cmd }) as const))
          conn.owed += first.length
        } else {
          await this.#do(conn, item)
        }
      }
    } catch (e) {
      if (this.#conn === conn) this.#failed(conn, e)
    } finally {
      conn.taking = false
    }
  }

  async #do(conn: Connection, item: Item): Promise<void> {
    switch (item.type) {
      case 'load':
        await this.#load(conn)
        return
      case 'ask':
        await this.#ask(conn, item.cmd)
        if (item.cmd.type !== 'fetch-messages') conn.owed--
        return
      case 'frame':
        switch (item.frame.t) {
          case 'hello':
            this.#backoff = 1
            this.#resume(conn)
            this.#update({ type: 'status', conn: 'live' })
            return
          case 'resync':
            await this.#load(conn)
            this.#resume(conn)
            return
          case 'live':
            this.#update({ type: 'live', live: parseLive(item.frame.kind, item.frame.data) })
            return
          default:
            return
        }
    }
  }

  async #ask(conn: Connection, cmd: Ask): Promise<void> {
    switch (cmd.type) {
      case 'reload':
        await this.#load(conn)
        this.#resume(conn)
        return
      case 'fetch-bundle': {
        const bundle = await this.#fetch<ProjectBundle>(`/projects/${cmd.project}/snapshot`)
        if (bundle !== null && this.#conn === conn) this.#update({ type: 'bundle', bundle })
        return
      }
      case 'fetch-channel': {
        const bundle = await this.#fetch<ChannelBundle>(`/channels/${cmd.channel}`)
        if (bundle !== null && this.#conn === conn) this.#update({ type: 'channel-bundle', bundle })
        return
      }
      case 'fetch-messages':
        await this.#fetchMessages(conn, cmd)
        return
    }
  }

  /** A page of a channel's messages, read here between frames. A refusal (the channel went; its
   * event follows) or an answer not understood goes to the store, which asks again only after a
   * reload; only a failure to reach the server, or the end of the sign-in, ends the connection. */
  async #fetchMessages(conn: Connection, cmd: FetchMessagesCmd): Promise<void> {
    const before = cmd.before === null ? '' : `&before=${cmd.before}`
    let result: readonly MessageRecord[] | ApiError
    try {
      const data = (await this.#request('GET', `/channels/${cmd.channel}/messages?limit=${MESSAGE_PAGE}${before}`)).data
      result = page(data) ?? new ApiError(200, 'not_understood', "The server's answer was not understood.")
    } catch (e) {
      if (!(e instanceof ApiError)) throw e
      result = e
    }
    if (this.#conn !== conn) return
    this.#update({ type: 'messages', channel: cmd.channel, before: cmd.before, result })
    if (result instanceof ApiError && (result.status === 0 || result.signedOut)) throw result
  }

  /** A project or channel, or null when it is gone again (access went before the answer came;
   * the event that takes it away follows). */
  async #fetch<T>(path: string): Promise<T | null> {
    try {
      return (await this.#request('GET', path)).data as T
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) return null
      throw e
    }
  }

  async #load(conn: Connection): Promise<void> {
    const snapshot = (await this.#request('GET', `/workspaces/${this.#workspace}/snapshot`)).data as Snapshot
    // A snapshot for a connection that is gone may be older than the next one's.
    if (this.#conn !== conn) return
    this.#update({ type: 'snapshot', snapshot })
    this.#cursor = snapshot.head_seq
  }

  #resume(conn: Connection): void {
    if (this.#conn === conn && this.#cursor !== null) this.#send(conn, { t: 'resume', after_seq: this.#cursor })
  }

  #send(conn: Connection, frame: ClientFrame): void {
    if (conn.socket.readyState !== OPEN) {
      this.#drop(conn)
      return
    }
    conn.socket.send(JSON.stringify(frame))
  }

  /** A request failed: signed out, or the connection starts again. */
  #failed(conn: Connection, e: unknown): void {
    if (e instanceof ApiError && e.signedOut) {
      this.#signedOut()
      return
    }
    if (!(e instanceof ApiError)) {
      // Not the server's answer: start again from a snapshot, and say so where it shows.
      console.error(e)
      this.#cursor = null
    }
    this.#drop(conn)
  }

  async #closed(conn: Connection, code: number): Promise<void> {
    if (code === CLOSE_SIGNED_OUT) {
      this.#signedOut()
      return
    }
    // A socket refused before `hello` may mean the sign-in ended (browsers don't say why).
    if (!conn.greeted && !(await this.#stillSignedIn())) {
      if (this.#conn === conn) this.#signedOut()
      return
    }
    if (this.#conn === conn) this.#drop(conn, code === CLOSE_SLOW ? 0 : null)
  }

  async #stillSignedIn(): Promise<boolean> {
    try {
      await this.#request('GET', '/me')
      return true
    } catch (e) {
      return !(e instanceof ApiError && e.signedOut)
    }
  }

  /** Ends the connection and tries again after `wait` ms (the backoff when null). */
  #drop(conn: Connection, wait: number | null = null): void {
    if (this.#conn !== conn || this.#stopped) return
    // A bundle or reload the store asked for and didn't get: start from a snapshot.
    if (conn.owed > 0) this.#cursor = null
    this.#end(conn)
    if (wait === null) {
      wait = this.#backoff * 1000
      this.#backoff = Math.min(this.#backoff * 2, MAX_BACKOFF)
    }
    this.#update({ type: 'status', conn: 'offline', retryAt: Date.now() + wait })
    this.#retry = setTimeout(() => this.#connect(), wait)
  }

  #end(conn: Connection | null): void {
    if (conn === null) return
    if (this.#conn === conn) this.#conn = null
    if (conn.quiet !== null) clearTimeout(conn.quiet)
    conn.items.length = 0
    conn.socket.onmessage = null
    conn.socket.onclose = null
    conn.socket.close(1000)
  }

  #signedOut(): void {
    this.stop()
    this.#update({ type: 'status', conn: 'signed-out' })
  }

  /** Sends the changes and calls one at a time, so two quick moves of one card land in order. */
  async #sendChanges(): Promise<void> {
    this.#sending = true
    while (this.#outgoing.length > 0) {
      const next = this.#outgoing.shift()!
      const req =
        next.type === 'change' ? requestOf(next.cmd.change, this.#workspace) : callRequest(next.call, this.#workspace)
      // A page's save, or its title, still reaches the server if the tab closes while it is on its
      // way (the browser takes only small ones so).
      const keepalive =
        next.type === 'change' &&
        (next.cmd.change.type === 'SaveDoc' || next.cmd.change.type === 'RenameDoc') &&
        byteLength(JSON.stringify(req.body)) <= KEEPALIVE_BYTES
      let error: ApiError | null = null
      try {
        const answer = await this.#request(req.method, req.path, req.body, keepalive ? { keepalive } : undefined)
        if (next.type === 'change') this.#update({ type: 'done', op: next.cmd.op, seq: answer.seq })
        else next.answered(answer.data)
      } catch (e) {
        error = e instanceof ApiError ? e : new ApiError(0, 'offline', String(e))
        if (next.type === 'change') this.#update({ type: 'failed', op: next.cmd.op, error })
        else next.failed(error)
      }
      if (error?.signedOut && !this.#stopped) this.#signedOut()
    }
    this.#sending = false
    for (const settled of this.#waiting.splice(0)) settled()
  }
}
