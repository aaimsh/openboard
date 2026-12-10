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
import { ApiError, send, type Answer } from './api'
import { callRequest, type Call } from './state/calls'
import { request as requestOf, type Op } from './state/ops'
import type { Cmd, PerformCmd, Refusal, Store, Update } from './state/store'
import type { ChannelBundle } from './types/ChannelBundle'
import type { ClientFrame } from './types/ClientFrame'
import type { EventEnvelope } from './types/EventEnvelope'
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

const OPEN = 1

/** Sends a request to the API: `send` in the app, a fake server in tests. */
export type Requester = (method: string, path: string, body?: unknown) => Promise<Answer<unknown>>

export interface SessionOptions {
  workspace: string
  store: Store
  request?: Requester
  /** Makes the socket (tests pass a fake). */
  open?: (url: string) => WebSocket
  /** Where the page is (tests pass their own). */
  location?: { protocol: string; host: string }
  /** What is live and has no seq: who is online, who is typing, who is editing which page. */
  onLive?: (kind: string, data: unknown) => void
}

export function liveUrl(workspace: string, location: { protocol: string; host: string }): string {
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws'
  return `${scheme}://${location.host}/api/v1/workspaces/${workspace}/ws`
}

/** What one connection takes, in order. */
type Item = { type: 'frame'; frame: ServerFrame } | { type: 'ask'; cmd: Exclude<Cmd, PerformCmd> } | { type: 'load' }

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
   * next one starts from a snapshot. */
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
  readonly #onLive: ((kind: string, data: unknown) => void) | undefined
  #conn: Connection | null = null
  /** The seq of the last event the store has; null until a snapshot is loaded. */
  #cursor: number | null = null
  #backoff = 1
  #retry: ReturnType<typeof setTimeout> | null = null
  #ticker: ReturnType<typeof setInterval> | null = null
  #stopped = false
  #outgoing: Outgoing[] = []
  #sending = false

  constructor(options: SessionOptions) {
    this.#workspace = options.workspace
    this.#store = options.store
    this.#request = options.request ?? ((method, path, body) => send(method, path, body))
    this.#open = options.open ?? ((url) => new WebSocket(url))
    this.#location = options.location
    this.#onLive = options.onLive
  }

  start(): void {
    this.#connect()
    // Accepted changes whose event never comes stop showing after a while (`Store.tick`).
    this.#ticker = setInterval(() => this.#store.tick(Date.now()), 1000)
  }

  /** Closes for good. Changes on their way still get their answers. */
  stop(): void {
    this.#stopped = true
    if (this.#retry !== null) clearTimeout(this.#retry)
    if (this.#ticker !== null) clearInterval(this.#ticker)
    this.#retry = null
    this.#ticker = null
    this.#end(this.#conn)
  }

  /** Shows the change at once and sends it, or says why it can't be made. */
  change(op: Op): Refusal | null {
    const begun = this.#store.begin(op, Date.now())
    if (typeof begun === 'string') return begun
    this.#outgoing.push({ type: 'change', cmd: begun })
    if (!this.#sending) void this.#sendChanges()
    return null
  }

  /** Asks the server for something whose answer the page needs (a new invite link, the audit
   * log), after the changes made before it: an invite naming a project made a moment ago gets
   * there after that project. Fails with the server's refusal, or with status 0 when it never
   * got there or the session has ended. */
  call<T>(call: Call): Promise<T> {
    if (this.#stopped) return Promise.reject(new ApiError(0, 'offline', 'Signed out.'))
    return new Promise<T>((resolve, reject) => {
      this.#outgoing.push({ type: 'call', call, answered: (data) => resolve(data as T), failed: reject })
      if (!this.#sending) void this.#sendChanges()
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

  #update(update: Update): Cmd[] {
    return this.#store.receive(update, Date.now())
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
          const asks = this.#update({ type: 'events', events })
          this.#cursor = Math.max(this.#cursor ?? 0, events.at(-1)!.seq)
          // What the store asks for comes before the frames after these.
          const first = asks.filter((cmd): cmd is Exclude<Cmd, PerformCmd> => cmd.type !== 'perform')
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
        conn.owed--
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
            this.#onLive?.(item.frame.kind, item.frame.data)
            return
          default:
            return
        }
    }
  }

  async #ask(conn: Connection, cmd: Exclude<Cmd, PerformCmd>): Promise<void> {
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
    }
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
      let error: ApiError | null = null
      try {
        const answer = await this.#request(req.method, req.path, req.body)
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
  }
}
