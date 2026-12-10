import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { ApiError, type Answer, type SendOptions } from './api'
import {
  ANSWER_MS,
  CLOSE_SIGNED_OUT,
  CLOSE_SLOW,
  EDITING_TICK_MS,
  MAX_BACKOFF,
  QUIET_MS,
  Session,
  TICK_MS,
  liveUrl,
  type Requester,
} from './session'
import type { MadeLink } from './state/calls'
import { MESSAGE_PAGE, TYPING_EVERY, TYPING_SHOWS } from './state/chat'
import { both } from './state/docs'
import {
  chatEvent,
  chatWorld,
  docsWorld,
  event,
  GENERAL,
  HANDBOOK,
  GUEST,
  LEADS,
  MEMBER,
  message,
  OWNER,
  SECRET,
  T0,
  t0,
  task,
  TODO,
  uid,
  VIEWER,
  world,
} from './state/fixtures'
import { request as requestOf, type Op } from './state/ops'
import { newReadState } from './state/replica'
import { ACK_WAIT, Store, type Conn } from './state/store'
import { byteLength } from './state/text'
import type { ClientFrame } from './types/ClientFrame'
import type { ProjectBundle } from './types/ProjectBundle'
import type { Snapshot } from './types/Snapshot'

const WS = uid(9)
const SNAPSHOT = `GET /workspaces/${WS}/snapshot`

/** A WebSocket the test drives by hand. */
class FakeSocket {
  readyState = 0
  sent: ClientFrame[] = []
  closedWith: number | null = null
  onmessage: ((message: { data: string }) => void) | null = null
  onclose: ((event: { code: number }) => void) | null = null
  readonly url: string

  constructor(url: string) {
    this.url = url
  }

  send(text: string) {
    if (this.readyState !== 1) throw new Error('not open')
    this.sent.push(JSON.parse(text) as ClientFrame)
  }
  close(code: number) {
    this.closedWith = code
    this.readyState = 3
  }
  /** The server's side. */
  hello(head = 10) {
    this.readyState = 1
    this.receive({ t: 'hello', conn_id: 'c', head_seq: head })
  }
  receive(frame: object) {
    this.onmessage?.({ data: JSON.stringify(frame) })
  }
  drop(code = 1006) {
    this.readyState = 3
    this.onclose?.({ code })
  }
}

/** An answer the test gives when it wants to. */
function later<T>() {
  let give!: (value: T) => void
  let fail!: (error: unknown) => void
  const promise = new Promise<T>((resolve, reject) => {
    give = resolve
    fail = reject
  })
  return { promise, give, fail }
}

const answer = (data: unknown, seq: number | null = null): Promise<Answer<unknown>> => Promise.resolve({ data, seq })
const unreachable = () => new ApiError(0, 'offline', "Can't reach the server. Check the connection and try again.")

type Handler = (body: unknown) => Promise<Answer<unknown>>

/** A session from the snapshots of `make(me)` (`world`, or `chatWorld` for chat). */
function harness(me = OWNER, routes: Record<string, Handler> = {}, make: (me: number) => Snapshot = world) {
  const store = new Store()
  const sockets: FakeSocket[] = []
  const calls: string[] = []
  const statuses: Conn[] = []
  const snapshots: Snapshot[] = []
  const server: Record<string, Handler> = {
    [SNAPSHOT]: () => {
      const snap = make(me)
      snapshots.push(snap)
      return answer(snap)
    },
    'GET /me': () => answer({}),
    ...routes,
  }
  const sentHow: (SendOptions | undefined)[] = []
  const request: Requester = (method, path, body, how) => {
    const route = `${method} ${path}`
    calls.push(route)
    sentHow.push(how)
    const handler = server[route]
    if (handler === undefined) throw new Error(`no answer for ${route}`)
    return handler(body)
  }
  store.listen(() => {
    if (statuses.at(-1) !== store.conn) statuses.push(store.conn)
  })
  const session = new Session({
    workspace: WS,
    store,
    request,
    open: (url) => {
      const socket = new FakeSocket(url)
      sockets.push(socket)
      return socket as unknown as WebSocket
    },
    location: { protocol: 'https:', host: 'board.example.com' },
  })
  session.start()
  return {
    store,
    session,
    server,
    sockets,
    calls,
    /** How each request went (`keepalive`). */
    sentHow,
    statuses,
    snapshots,
    last: () => sockets.at(-1)!,
    /** Lets the session take what came in. (The fake clock runs a timer set to 0 ms inside
     * another timer 1 ms later.) */
    settle: () => vi.advanceTimersByTimeAsync(1),
  }
}

type Harness = ReturnType<typeof harness>

/** A session that is live, from the snapshot of `make(me)`. */
async function live(me = OWNER, routes: Record<string, Handler> = {}, make: (me: number) => Snapshot = world) {
  const h = harness(me, routes, make)
  await h.settle()
  h.last().hello()
  await h.settle()
  expect(h.store.conn).toBe('live')
  return h
}

const ev = (seq: number, kind: string, data: unknown) => ({ t: 'ev', ...event(seq, OWNER, kind, data) })
const title = (snap: Snapshot | null, n: number) => snap?.tasks[uid(n)]?.title

beforeEach(() => {
  vi.useFakeTimers({ now: T0 })
})

afterEach(() => {
  vi.useRealTimers()
})

describe('the live session', () => {
  it('goes to the workspace over wss when the page is https, ws otherwise', () => {
    expect(liveUrl('w', { protocol: 'https:', host: 'board.example.com' })).toBe(
      'wss://board.example.com/api/v1/workspaces/w/ws',
    )
    expect(liveUrl('w', { protocol: 'http:', host: '127.0.0.1:8787' })).toBe(
      'ws://127.0.0.1:8787/api/v1/workspaces/w/ws',
    )
  })

  it('loads the snapshot while the socket opens, and resumes after it once greeted', async () => {
    const snapshot = later<Answer<unknown>>()
    const h = harness(OWNER, { [SNAPSHOT]: () => snapshot.promise })
    expect(h.last().url).toBe(`wss://board.example.com/api/v1/workspaces/${WS}/ws`)
    await h.settle()
    expect(h.calls).toEqual([SNAPSHOT])
    // Greeted before the snapshot came: the resume waits for it, and names its seq.
    h.last().hello(50)
    await h.settle()
    expect(h.last().sent).toEqual([])
    expect(h.store.conn).toBe('connecting')
    snapshot.give({ data: world(OWNER), seq: null })
    await h.settle()
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 10 }])
    expect(h.store.conn).toBe('live')
    expect(title(h.store.shown, 11)).toBe('Header')
  })

  it('gives a burst of events to the store at once, and resumes from the last one after a drop', async () => {
    const h = await live()
    let shown = 0
    h.store.listen(() => shown++)
    for (const [seq, n, name] of [[11, 11, 'Header v2'], [12, 12, 'Footer v2'], [13, 11, 'Header v3']] as const) {
      h.last().receive(ev(seq, 'task.updated', { ...task(n, TODO, n - 10, name, 'a') }))
    }
    await h.settle()
    expect(shown).toBe(1)
    expect([title(h.store.shown, 11), title(h.store.shown, 12)]).toEqual(['Header v3', 'Footer v2'])

    h.last().drop()
    await h.settle()
    expect(h.store.conn).toBe('offline')
    expect(h.store.shown, 'what was shown stays').not.toBeNull()
    await vi.advanceTimersByTimeAsync(1000)
    expect(h.sockets).toHaveLength(2)
    h.last().hello(20)
    await h.settle()
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 13 }])
    expect(h.calls.filter((c) => c === SNAPSHOT), 'no second snapshot').toHaveLength(1)
    expect(h.statuses).toEqual(['connecting', 'live', 'offline', 'connecting', 'live'])
  })

  it('reloads when the server says its cursor is too old, and resumes from the new snapshot', async () => {
    const h = await live()
    h.server[SNAPSHOT] = () => answer({ ...world(OWNER), head_seq: 70 })
    h.last().receive({ t: 'resync', head_seq: 70 })
    await h.settle()
    expect(h.calls.filter((c) => c === SNAPSHOT)).toHaveLength(2)
    expect(h.last().sent.at(-1)).toEqual({ t: 'resume', after_seq: 70 })
    expect(h.store.replica?.head_seq).toBe(70)
  })

  it('reloads when the store asks, as when this person’s own role changed', async () => {
    const h = await live()
    const me = world(OWNER).people[uid(OWNER)]!
    h.server[SNAPSHOT] = () => answer({ ...world(OWNER), head_seq: 30 })
    h.last().receive(ev(11, 'member.updated', { user_id: me.id, person: { ...me, role: 'admin' } }))
    await h.settle()
    expect(h.calls.filter((c) => c === SNAPSHOT)).toHaveLength(2)
    expect(h.last().sent.at(-1)).toEqual({ t: 'resume', after_seq: 30 })
  })

  it('fetches a project’s bundle when let in, and applies what came meanwhile after it', async () => {
    const bundle = later<Answer<unknown>>()
    const route = `GET /projects/${uid(SECRET)}/snapshot`
    const h = await live(GUEST, { [route]: () => bundle.promise })
    h.last().receive(ev(11, 'access.project_granted', { user_id: uid(GUEST), project_id: uid(SECRET) }))
    await h.settle()
    expect(h.calls.at(-1)).toBe(route)
    // A change to the project comes while its bundle is on its way; the bundle was read before it.
    h.last().receive(ev(12, 'task.updated', { ...task(21, 201, 1, 'Secret plan v2', 'a') }))
    await h.settle()
    expect(h.store.shown?.projects[uid(SECRET)]).toBeUndefined()
    const secret = world(OWNER)
    const full: ProjectBundle = {
      head_seq: 11,
      project: secret.projects[uid(SECRET)]!,
      project_members: [],
      lanes: [secret.lanes[uid(201)]!],
      labels: [],
      modules: [],
      tasks: [secret.tasks[uid(21)]!],
      channel: null,
      read: null,
      docs: [],
      leases: [],
    }
    bundle.give({ data: full, seq: null })
    await h.settle()
    expect(h.store.shown?.projects[uid(SECRET)]?.name).toBe('Secret')
    expect(title(h.store.shown, 21), 'the later change is not undone by the bundle').toBe('Secret plan v2')
    expect(h.store.replica?.head_seq).toBe(12)
  })

  it('takes a bundle that is gone again as nothing: the event that takes access away follows', async () => {
    const route = `GET /projects/${uid(SECRET)}/snapshot`
    const h = await live(GUEST, { [route]: () => Promise.reject(new ApiError(404, 'not_found', 'Not found.')) })
    h.last().receive(ev(11, 'access.project_granted', { user_id: uid(GUEST), project_id: uid(SECRET) }))
    await h.settle()
    expect(h.calls.at(-1)).toBe(route)
    expect(h.store.conn).toBe('live')
    expect(h.sockets).toHaveLength(1)
  })

  it('starts again from a snapshot when a bundle could not be fetched', async () => {
    const route = `GET /projects/${uid(SECRET)}/snapshot`
    const h = await live(GUEST, { [route]: () => Promise.reject(unreachable()) })
    h.last().receive(ev(11, 'access.project_granted', { user_id: uid(GUEST), project_id: uid(SECRET) }))
    await h.settle()
    expect(h.store.conn).toBe('offline')
    expect(h.sockets[0]!.closedWith).toBe(1000)
    await vi.advanceTimersByTimeAsync(1000)
    await h.settle()
    expect(h.calls.filter((c) => c === SNAPSHOT), 'the project would be missing otherwise').toHaveLength(2)
    h.last().hello(30)
    await h.settle()
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 10 }])
  })

  it('tries again after 1, 2, 4, 8, 16 and then every 30 seconds, and after 1 second again once it was live', async () => {
    const h = await live()
    const waits: number[] = []
    for (let n = 0; n < 8; n++) {
      const before = h.sockets.length
      h.last().drop()
      await h.settle()
      let waited = 0
      while (h.sockets.length === before) {
        await vi.advanceTimersByTimeAsync(500)
        waited += 500
      }
      waits.push(waited / 1000)
      await h.settle()
    }
    expect(waits).toEqual([1, 2, 4, 8, 16, MAX_BACKOFF, MAX_BACKOFF, MAX_BACKOFF])
    h.last().hello()
    await h.settle()
    h.last().drop()
    await vi.advanceTimersByTimeAsync(999)
    expect(h.sockets).toHaveLength(9)
    await vi.advanceTimersByTimeAsync(1)
    expect(h.sockets).toHaveLength(10)
  })

  it('says when it will try again, and forgets it once it tries', async () => {
    const h = await live()
    expect(h.store.retryAt).toBeNull()
    let at = Date.now()
    h.last().drop()
    await h.settle()
    expect(h.store.conn).toBe('offline')
    expect(h.store.retryAt).toBe(at + 1000)
    await vi.advanceTimersByTimeAsync(1000)
    expect(h.store.conn).toBe('connecting')
    expect(h.store.retryAt).toBeNull()
    at = Date.now()
    h.last().drop()
    await h.settle()
    expect(h.store.retryAt).toBe(at + 2000)
    h.session.retryNow()
    expect(h.store.retryAt).toBeNull()
  })

  it('comes back at once when the server found it too slow', async () => {
    const h = await live()
    h.last().drop(CLOSE_SLOW)
    await h.settle()
    expect(h.sockets).toHaveLength(2)
    h.last().hello()
    await h.settle()
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 10 }])
  })

  it('tries at once when asked, as when the browser is online again', async () => {
    const h = await live()
    h.last().drop()
    await h.settle()
    h.session.retryNow()
    expect(h.sockets).toHaveLength(2)
    await vi.advanceTimersByTimeAsync(5000)
    expect(h.sockets, 'the wait it skipped does not connect again').toHaveLength(2)
  })

  it('drops the connection at once when the browser says the network is gone', async () => {
    const h = await live()
    h.session.networkLost()
    expect(h.store.conn).toBe('offline')
    expect(h.sockets[0]!.closedWith).toBe(1000)
    // Tries go on (the browser can be wrong), and the browser's word that it is back skips the wait.
    h.session.retryNow()
    expect(h.sockets).toHaveLength(2)
    h.session.networkLost()
    h.session.networkLost()
    expect(h.statuses.filter((s) => s === 'offline'), 'once a connection').toHaveLength(2)
  })

  it('stops when the server says the person signed out', async () => {
    const h = await live()
    h.last().drop(CLOSE_SIGNED_OUT)
    await h.settle()
    expect(h.store.conn).toBe('signed-out')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(h.sockets).toHaveLength(1)
  })

  it('stops when it was refused and the sign-in has ended', async () => {
    const h = harness(OWNER, { 'GET /me': () => Promise.reject(new ApiError(401, 'unauthorized', 'Sign in.')) })
    await h.settle()
    h.last().drop()
    await h.settle()
    expect(h.statuses).toEqual(['connecting', 'signed-out'])
    await vi.advanceTimersByTimeAsync(60_000)
    expect(h.sockets).toHaveLength(1)
  })

  it('tries again when it was refused but the sign-in still holds', async () => {
    const h = harness()
    await h.settle()
    h.last().drop()
    await h.settle()
    expect(h.store.conn).toBe('offline')
    expect(h.calls).toContain('GET /me')
    await vi.advanceTimersByTimeAsync(1000)
    expect(h.sockets).toHaveLength(2)
  })

  it('stops when the snapshot answers that nobody is signed in', async () => {
    const h = harness(OWNER, { [SNAPSHOT]: () => Promise.reject(new ApiError(401, 'unauthorized', 'Sign in.')) })
    await h.settle()
    expect(h.store.conn).toBe('signed-out')
    expect(h.sockets[0]!.closedWith).toBe(1000)
  })

  it('does nothing more when stopped while it asks whether the sign-in holds', async () => {
    const me = later<Answer<unknown>>()
    const h = harness(OWNER, { 'GET /me': () => me.promise })
    await h.settle()
    h.last().drop()
    await h.settle()
    h.session.stop()
    me.fail(new ApiError(401, 'unauthorized', 'Sign in.'))
    await vi.advanceTimersByTimeAsync(60_000)
    expect(h.statuses).toEqual(['connecting'])
    expect(h.sockets).toHaveLength(1)
  })

  it('closes for good when stopped', async () => {
    const h = await live()
    const socket = h.last()
    h.session.stop()
    expect(socket.closedWith).toBe(1000)
    socket.drop()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(h.sockets).toHaveLength(1)
    expect(h.store.conn).toBe('live')
  })

  it('asks a quiet connection whether it still works, and drops it when there is no answer', async () => {
    const h = await live()
    await vi.advanceTimersByTimeAsync(QUIET_MS)
    expect(h.last().sent.at(-1)).toEqual({ t: 'ping' })
    h.last().receive({ t: 'pong' })
    await vi.advanceTimersByTimeAsync(ANSWER_MS)
    expect(h.store.conn, 'it answered').toBe('live')
    await vi.advanceTimersByTimeAsync(QUIET_MS - ANSWER_MS)
    expect(h.last().sent.filter((f) => f.t === 'ping')).toHaveLength(2)
    await vi.advanceTimersByTimeAsync(ANSWER_MS)
    expect(h.store.conn).toBe('offline')
    expect(h.sockets[0]!.closedWith).toBe(1000)
  })

  it('gives up on a connection the server doesn’t greet in time', async () => {
    const h = harness()
    await vi.advanceTimersByTimeAsync(ANSWER_MS)
    expect(h.store.conn).toBe('offline')
    expect(h.sockets[0]!.closedWith).toBe(1000)
  })

  it('sends changes one at a time, in the order they were made', async () => {
    const first = later<Answer<unknown>>()
    const sent: unknown[] = []
    const h = await live(OWNER, {
      [`POST /tasks/${uid(12)}/move`]: (body) => {
        sent.push(body)
        return first.promise
      },
      [`PATCH /tasks/${uid(12)}`]: (body) => {
        sent.push(body)
        return answer({}, 12)
      },
    })
    const move = { type: 'MoveTask', id: uid(12), lane_id: uid(TODO), after: null, before: uid(11) } as const
    expect(h.session.change(move)).toBeNull()
    expect(h.session.change({ type: 'UpdateTask', id: uid(12), patch: { title: 'Footer v2' } })).toBeNull()
    await h.settle()
    expect(sent, 'the second waits for the first').toHaveLength(1)
    expect(title(h.store.shown, 12), 'shown at once').toBe('Footer v2')
    first.give({ data: {}, seq: 11 })
    await h.settle()
    expect(sent).toHaveLength(2)
    expect(h.store.pendingCount).toBe(2)
    // Their events come: nothing is left on its way.
    h.last().receive(ev(11, 'task.updated', { ...task(12, TODO, 2, 'Footer', '0') }))
    h.last().receive(ev(12, 'task.updated', { ...task(12, TODO, 2, 'Footer v2', '0') }))
    await h.settle()
    expect(h.store.pendingCount).toBe(0)
    expect(title(h.store.shown, 12)).toBe('Footer v2')
  })

  it('makes a call after the changes made before it, and gives its answer or the refusal', async () => {
    const first = later<Answer<unknown>>()
    const asked: string[] = []
    const made = { id: uid(1), token: 'k3Fz9Q', expires_at: t0 }
    const h = await live(OWNER, {
      [`POST /workspaces/${WS}/projects`]: () => {
        asked.push('project')
        return first.promise
      },
      [`PATCH /projects/${uid(500)}`]: () => {
        asked.push('rename')
        return answer({})
      },
      [`POST /workspaces/${WS}/invites`]: (body) => {
        asked.push(`invite ${JSON.stringify(body)}`)
        return answer(made)
      },
      [`GET /workspaces/${WS}/audit?limit=100`]: () =>
        Promise.reject(new ApiError(403, 'forbidden', 'Only the owner and admins see the audit log.')),
    })
    const project = { id: uid(500), name: 'Kitchen', key: 'KIT', visibility: 'private', color: 'blue' } as const
    expect(h.session.change({ type: 'CreateProject', project })).toBeNull()
    expect(h.session.change({ type: 'UpdateProject', id: uid(500), patch: { name: 'Kitchen v2' } })).toBeNull()
    const link = h.session.call<MadeLink>({
      type: 'CreateInvite',
      role: 'guest',
      projects: [{ project_id: uid(500), role: 'editor' }],
      max_uses: 1,
    })
    await h.settle()
    expect(asked, 'the invite waits for the project it names').toEqual(['project'])
    first.give({ data: {}, seq: null })
    await h.settle()
    await expect(link).resolves.toEqual(made)
    expect(asked).toEqual([
      'project',
      'rename',
      `invite {"role":"guest","projects":[{"project_id":"${uid(500)}","role":"editor"}],"max_uses":1}`,
    ])
    const audit = h.session.call({ type: 'Audit', before: null }).catch((e: unknown) => e)
    await h.settle()
    expect(await audit).toMatchObject({ status: 403, message: 'Only the owner and admins see the audit log.' })
    expect(h.store.conn, 'a refused call changes nothing else').toBe('live')
  })

  it('signs out when a call finds the sign-in ended, and refuses calls once stopped', async () => {
    const h = await live(OWNER, {
      'GET /me/sessions': () => Promise.reject(new ApiError(401, 'unauthorized', 'Sign in again.')),
    })
    const sessions = h.session.call({ type: 'Sessions' }).catch((e: unknown) => e)
    await h.settle()
    expect(await sessions).toMatchObject({ status: 401 })
    expect(h.store.conn).toBe('signed-out')
    await expect(h.session.call({ type: 'Sessions' })).rejects.toMatchObject({ status: 0 })
    expect(h.calls.filter((c) => c === 'GET /me/sessions'), 'nothing more was sent').toHaveLength(1)
  })

  it('takes a refused change back and says why; one that never got there too', async () => {
    const h = await live(OWNER, {
      [`PATCH /tasks/${uid(11)}`]: () =>
        Promise.reject(new ApiError(422, 'invalid', 'A title has at most 200 characters.')),
      [`PATCH /tasks/${uid(12)}`]: () => Promise.reject(unreachable()),
    })
    const long: Op = { type: 'UpdateTask', id: uid(11), patch: { title: 'x'.repeat(201) } }
    const lost: Op = { type: 'UpdateTask', id: uid(12), patch: { title: 'Footer v2' } }
    h.session.change(long)
    h.session.change(lost)
    await h.settle()
    expect([title(h.store.shown, 11), title(h.store.shown, 12)]).toEqual(['Header', 'Footer'])
    expect(h.store.takeNotices()).toEqual([
      { type: 'refused', message: 'A title has at most 200 characters.', op: long },
      { type: 'refused', message: 'The server could not be reached; the change was not saved.', op: lost },
    ])
  })

  it('refuses changes while offline, before sending anything', async () => {
    const h = await live()
    h.last().drop()
    await h.settle()
    const calls = h.calls.length
    expect(h.session.change({ type: 'UpdateTask', id: uid(11), patch: { title: 'x' } })).toBe('offline')
    expect(h.calls).toHaveLength(calls)
  })

  it('stops showing an accepted change whose event never comes', async () => {
    const h = await live(OWNER, { [`PATCH /tasks/${uid(11)}`]: () => answer({}, 99) })
    h.session.change({ type: 'UpdateTask', id: uid(11), patch: { title: 'Header v2' } })
    await h.settle()
    expect(h.store.pendingCount).toBe(1)
    await vi.advanceTimersByTimeAsync(ACK_WAIT + 1000)
    expect(h.store.pendingCount).toBe(0)
    expect(title(h.store.shown, 11)).toBe('Header')
  })
})

describe('chat in the live session', () => {
  const MESSAGES = `GET /channels/${uid(GENERAL)}/messages?limit=${MESSAGE_PAGE}`
  /** How many times `route` was asked for. */
  const asked = (h: { calls: string[] }, route = MESSAGES) => h.calls.filter((c) => c === route).length
  /** The seqs of a channel's messages shown, or null before its first page. */
  const seqs = (h: { store: Store }, channel = GENERAL) =>
    h.store.messages(uid(channel))?.map((m) => m.record.seq) ?? null
  /** The frame of event `seq`: message `n` of `channel`, written by `author`. */
  const said = (seq: number, channel: number, n: number, author: number) => ({
    t: 'ev',
    ...chatEvent(seq, author, 'message.created', channel, message(channel, n, author, `message ${n}`)),
  })
  const run = (from: number, to: number) =>
    Array.from({ length: to - from + 1 }, (_, i) => message(GENERAL, from + i, MEMBER, `message ${from + i}`))

  it('fetches a followed channel’s newest page between frames: what is said meanwhile comes after it', async () => {
    const page = later<Answer<unknown>>()
    const h = await live(OWNER, { [MESSAGES]: () => page.promise }, chatWorld)
    h.session.follow(uid(GENERAL))
    await h.settle()
    expect(asked(h)).toBe(1)
    expect(h.store.thread(uid(GENERAL))?.loading).toBe(true)
    // Said while the page is on its way: 3 before the server read the page, 4 after.
    const events = h.store.messageEvents
    h.last().receive(said(11, GENERAL, 3, MEMBER))
    h.last().receive(said(12, GENERAL, 4, MEMBER))
    await h.settle()
    expect(h.store.messageEvents, 'the events wait for the page').toBe(events)
    expect(seqs(h)).toBeNull()
    page.give({ data: run(1, 3), seq: null })
    await h.settle()
    expect(seqs(h)).toEqual([1, 2, 3, 4])
    expect(h.store.messageEvents).toBe(events + 2)
    // After a drop the session resumes, and the events since fill in: the page isn't asked again.
    h.last().drop()
    await vi.advanceTimersByTimeAsync(1000)
    h.last().hello(12)
    await h.settle()
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 12 }])
    expect(asked(h)).toBe(1)
    expect(seqs(h)).toEqual([1, 2, 3, 4])
  })

  it('asks for a followed channel only once live, whether followed before the snapshot or offline', async () => {
    const h = harness(OWNER, { [MESSAGES]: () => answer([]) }, chatWorld)
    h.session.follow(uid(GENERAL))
    await h.settle()
    expect(h.store.shown).not.toBeNull()
    expect(asked(h)).toBe(0)
    h.last().hello()
    await h.settle()
    expect(asked(h)).toBe(1)
    expect(seqs(h)).toEqual([])
    // Offline: nothing is asked for, older messages neither.
    h.last().drop()
    await h.settle()
    const calls = h.calls.length
    h.session.follow(uid(LEADS))
    h.session.loadOlder(uid(GENERAL))
    await h.settle()
    expect(h.calls).toHaveLength(calls)
    await vi.advanceTimersByTimeAsync(1000)
    h.last().hello()
    await h.settle()
    expect(h.calls.slice(calls)).toEqual([`GET /channels/${uid(LEADS)}/messages?limit=${MESSAGE_PAGE}`])
  })

  it('fetches the page before the first message here when asked, one at a time, between frames', async () => {
    const OLDER = `${MESSAGES}&before=51`
    const older = later<Answer<unknown>>()
    const h = await live(OWNER, { [MESSAGES]: () => answer(run(51, 100)), [OLDER]: () => older.promise }, chatWorld)
    h.session.follow(uid(GENERAL))
    await h.settle()
    expect(seqs(h)?.[0]).toBe(51)
    h.session.loadOlder(uid(GENERAL))
    h.session.loadOlder(uid(GENERAL))
    await h.settle()
    expect(asked(h, OLDER)).toBe(1)
    // Message 30 is edited after the server read the page: its event waits for the page.
    const edited = { ...message(GENERAL, 30, MEMBER, 'message 30, edited'), edited_at: '2026-12-06T09:00:00Z' }
    h.last().receive({ t: 'ev', ...chatEvent(11, MEMBER, 'message.updated', GENERAL, edited) })
    await h.settle()
    older.give({ data: run(1, 50), seq: null })
    await h.settle()
    expect(seqs(h)).toEqual(run(1, 100).map((m) => m.seq))
    expect(h.store.messages(uid(GENERAL))?.[29]?.record.body).toBe('message 30, edited')
    // The first message is here: there is nothing older.
    h.session.loadOlder(uid(GENERAL))
    await h.settle()
    expect(h.calls.filter((c) => c.includes('before='))).toEqual([OLDER])
  })

  it('takes a refused page (the channel went) and stays connected, and asks again after a reload', async () => {
    let refuse = true
    const h = await live(
      OWNER,
      {
        [MESSAGES]: () =>
          refuse ? Promise.reject(new ApiError(404, 'not_found', 'Not found.')) : answer(run(1, 1)),
      },
      chatWorld,
    )
    h.session.follow(uid(GENERAL))
    await h.settle()
    expect(h.store.thread(uid(GENERAL))?.refused).toBe(true)
    expect(h.store.conn).toBe('live')
    expect(h.sockets).toHaveLength(1)
    // Frames go on, and the page isn't asked for again.
    h.last().receive(ev(11, 'task.updated', { ...task(11, TODO, 1, 'Header v2', 'a') }))
    await h.settle()
    expect(title(h.store.shown, 11)).toBe('Header v2')
    expect(asked(h)).toBe(1)
    // Loaded again (the server found the cursor too old): asked again.
    refuse = false
    h.last().receive({ t: 'resync', head_seq: 20 })
    await h.settle()
    expect(asked(h)).toBe(2)
    expect(seqs(h)).toEqual([1])
  })

  it('takes a page that doesn’t read as refused, and stays connected', async () => {
    for (const data of [[{ ...message(GENERAL, 1, OWNER, 'hi'), seq: 'one' }], { messages: [] }, null]) {
      const h = await live(OWNER, { [MESSAGES]: () => answer(data) }, chatWorld)
      h.session.follow(uid(GENERAL))
      await h.settle()
      expect(h.store.thread(uid(GENERAL))?.refused, JSON.stringify(data)).toBe(true)
      expect(seqs(h)).toBeNull()
      expect(h.store.conn).toBe('live')
      h.session.stop()
    }
  })

  it('drops the connection when a page can’t be fetched, and asks again once back, resuming', async () => {
    let tries = 0
    const h = await live(
      OWNER,
      { [MESSAGES]: () => (++tries === 1 ? Promise.reject(unreachable()) : answer(run(1, 1))) },
      chatWorld,
    )
    h.session.follow(uid(GENERAL))
    await h.settle()
    expect(h.store.conn).toBe('offline')
    expect(h.sockets[0]!.closedWith).toBe(1000)
    expect(seqs(h)).toBeNull()
    await vi.advanceTimersByTimeAsync(1000)
    expect(tries, 'not while offline').toBe(1)
    h.last().hello()
    await h.settle()
    expect(tries).toBe(2)
    expect(seqs(h)).toEqual([1])
    // A page isn't owed as a bundle is: the session resumes instead of loading everything again.
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 10 }])
    expect(asked(h, SNAPSHOT)).toBe(1)
  })

  it('leaves a page that comes after its connection went, and asks again on the next one', async () => {
    const first = later<Answer<unknown>>()
    let tries = 0
    const fresh = message(GENERAL, 1, OWNER, 'new')
    const h = await live(OWNER, { [MESSAGES]: () => (++tries === 1 ? first.promise : answer([fresh])) }, chatWorld)
    h.session.follow(uid(GENERAL))
    await h.settle()
    h.last().drop()
    await h.settle()
    first.give({ data: [message(GENERAL, 1, OWNER, 'old')], seq: null })
    await h.settle()
    expect(seqs(h)).toBeNull()
    await vi.advanceTimersByTimeAsync(1000)
    h.last().hello()
    await h.settle()
    expect(tries).toBe(2)
    expect(h.store.messages(uid(GENERAL))?.map((m) => m.record.body)).toEqual(['new'])
  })

  it('doesn’t count a page as owed: a bundle lost after one still starts again from a snapshot', async () => {
    const BUNDLE = `GET /channels/${uid(LEADS)}`
    const h = await live(
      VIEWER,
      { [MESSAGES]: () => answer([]), [BUNDLE]: () => Promise.reject(unreachable()) },
      chatWorld,
    )
    h.session.follow(uid(GENERAL))
    await h.settle()
    expect(asked(h)).toBe(1)
    const granted = { user_id: uid(VIEWER), channel_id: uid(LEADS) }
    h.last().receive({ t: 'ev', ...event(11, OWNER, 'access.channel_granted', granted) })
    await h.settle()
    expect(h.store.conn).toBe('offline')
    await vi.advanceTimersByTimeAsync(1000)
    h.last().hello()
    await h.settle()
    expect(asked(h, SNAPSHOT)).toBe(2)
  })

  it('signs out when a page finds the sign-in ended', async () => {
    const h = await live(
      OWNER,
      { [MESSAGES]: () => Promise.reject(new ApiError(401, 'unauthorized', 'Sign in again.')) },
      chatWorld,
    )
    h.session.follow(uid(GENERAL))
    await h.settle()
    expect(h.store.conn).toBe('signed-out')
  })

  it('fetches a followed channel once this person is let in, after the channel', async () => {
    const BUNDLE = `GET /channels/${uid(LEADS)}`
    const LEADS_MESSAGES = `${BUNDLE}/messages?limit=${MESSAGE_PAGE}`
    const members = [OWNER, MEMBER, VIEWER].map((n) => ({ channel_id: uid(LEADS), user_id: uid(n) }))
    const channel = chatWorld(OWNER).channels[uid(LEADS)]
    const bundle = { head_seq: 11, channel, members, read: newReadState(uid(LEADS)) }
    const h = await live(
      VIEWER,
      { [BUNDLE]: () => answer(bundle), [LEADS_MESSAGES]: () => answer([message(LEADS, 1, OWNER, 'welcome')]) },
      chatWorld,
    )
    h.session.follow(uid(LEADS))
    await h.settle()
    expect(h.calls.filter((c) => c.includes(uid(LEADS)))).toEqual([])
    const granted = { user_id: uid(VIEWER), channel_id: uid(LEADS) }
    h.last().receive({ t: 'ev', ...event(11, OWNER, 'access.channel_granted', granted) })
    await h.settle()
    expect(h.calls.filter((c) => c.includes(uid(LEADS)))).toEqual([BUNDLE, LEADS_MESSAGES])
    expect(seqs(h, LEADS)).toEqual([1])
  })

  it('stops asking for a channel once no part of the page follows it', async () => {
    const h = await live(OWNER, { [MESSAGES]: () => answer([]) }, chatWorld)
    const one = h.session.follow(uid(GENERAL))
    const two = h.session.follow(uid(GENERAL))
    await h.settle()
    expect(asked(h)).toBe(1)
    one()
    one()
    h.last().receive({ t: 'resync', head_seq: 20 })
    await h.settle()
    expect(asked(h), 'the other part still follows it').toBe(2)
    two()
    h.last().receive({ t: 'resync', head_seq: 30 })
    await h.settle()
    expect(asked(h)).toBe(2)
  })

  it('shows who is online and typing from live frames, taken in order with the events', async () => {
    const page = later<Answer<unknown>>()
    const h = await live(OWNER, { [MESSAGES]: () => page.promise }, chatWorld)
    h.last().receive({ t: 'live', kind: 'online', data: { users: [uid(OWNER), uid(MEMBER)] } })
    await h.settle()
    expect(h.store.isOnline(uid(MEMBER))).toBe(true)
    h.last().receive({ t: 'live', kind: 'presence', data: { user_id: uid(MEMBER), online: false } })
    h.last().receive({ t: 'live', kind: 'presence', data: { user_id: uid(VIEWER), online: true } })
    await h.settle()
    expect([OWNER, MEMBER, VIEWER].map((n) => h.store.isOnline(uid(n)))).toEqual([true, false, true])
    // While a page is on its way the member writes, then starts on the next words: the frames
    // wait for the page and are taken in order, so the member shows as typing.
    h.session.follow(uid(GENERAL))
    await h.settle()
    h.last().receive(said(11, GENERAL, 1, MEMBER))
    h.last().receive({ t: 'live', kind: 'typing', data: { channel_id: uid(GENERAL), user_id: uid(MEMBER) } })
    await h.settle()
    expect(h.store.typingIn(uid(GENERAL), Date.now())).toEqual([])
    page.give({ data: [], seq: null })
    await h.settle()
    expect(seqs(h)).toEqual([1])
    expect(h.store.typingIn(uid(GENERAL), Date.now())).toEqual([uid(MEMBER)])
    // It stops showing a while after the last frame, and the page is told within a second.
    let told = 0
    h.store.listen(() => told++)
    await vi.advanceTimersByTimeAsync(TYPING_SHOWS - 10)
    expect(h.store.typingIn(uid(GENERAL), Date.now())).toEqual([uid(MEMBER)])
    expect(told).toBe(0)
    await vi.advanceTimersByTimeAsync(1010)
    expect(h.store.typingIn(uid(GENERAL), Date.now())).toEqual([])
    expect(told).toBe(1)
    // Offline, nobody is known to be online.
    h.last().drop()
    await h.settle()
    expect(h.store.isOnline(uid(OWNER))).toBe(false)
  })

  it('tells the others this person is typing, at most every few seconds, and not offline', async () => {
    const h = await live(MEMBER, {}, chatWorld)
    const frames = () => h.last().sent.filter((f) => f.t === 'live')
    const typing = { t: 'live', kind: 'typing', data: { channel_id: uid(GENERAL), user_id: uid(MEMBER) } }
    h.session.typing(uid(GENERAL))
    h.session.typing(uid(GENERAL))
    expect(frames()).toEqual([typing])
    await vi.advanceTimersByTimeAsync(TYPING_EVERY)
    h.session.typing(uid(GENERAL))
    expect(frames()).toEqual([typing, typing])
    h.last().drop()
    await h.settle()
    h.session.typing(uid(GENERAL))
    expect(frames()).toHaveLength(2)
    // Back: those it told may have gone with the connection, so it says so again at once.
    await vi.advanceTimersByTimeAsync(1000)
    h.last().hello()
    await h.settle()
    h.session.typing(uid(GENERAL))
    expect(frames()).toEqual([typing])
  })
})

describe('pages in the live session', () => {
  const DOC = uid(HANDBOOK)
  const SAVE = `PUT /docs/${DOC}/content`
  const frames = (h: Harness) =>
    h.last().sent.flatMap((f) => (f.t === 'live' ? [`${f.kind} ${JSON.stringify(f.data)}`] : []))
  const frame = (content: string) =>
    `doc.frame ${JSON.stringify({ doc_id: DOC, user_id: uid(MEMBER), content, until: null })}`
  const letGo = `doc.edit ${JSON.stringify({ doc_id: DOC, editing: false })}`
  const saves = (h: Harness) => h.calls.filter((c) => c === SAVE).length
  const saved = (seq: number) => () => answer({}, seq)

  it('sends the text as the person types, at most every 250 ms, and saves it 700 ms after the last key', async () => {
    const h = await live(MEMBER, { [SAVE]: saved(11) }, docsWorld)
    expect(h.session.startEditing(DOC)).toBe(true)
    h.session.typeDoc(DOC, 'a')
    expect(frames(h), 'the first key goes at once').toEqual([frame('a')])
    await vi.advanceTimersByTimeAsync(100)
    h.session.typeDoc(DOC, 'ab')
    expect(frames(h), 'not yet').toHaveLength(1)
    await vi.advanceTimersByTimeAsync(250)
    expect(frames(h), 'once 250 ms have passed').toEqual([frame('a'), frame('ab')])
    expect(saves(h)).toBe(0)
    await vi.advanceTimersByTimeAsync(300)
    expect(saves(h), 'not before 700 ms after the last key').toBe(0)
    await vi.advanceTimersByTimeAsync(200)
    expect(saves(h)).toBe(1)
    expect(h.store.docEditing(DOC)!.state(true)).toEqual({ kind: 'saved', version: 2 })
  })

  it('shows what others type, and who holds a page, from live frames', async () => {
    const h = await live(MEMBER, {}, docsWorld)
    const until = new Date(Date.now() + 30_000).toISOString()
    h.last().receive({
      t: 'live',
      kind: 'doc.frame',
      data: { doc_id: DOC, user_id: uid(OWNER), content: 'Their words', until },
    })
    await h.settle()
    expect(h.store.liveText(DOC, Date.now())?.content).toBe('Their words')
    expect(h.session.startEditing(DOC), 'not while they edit').toBe(false)
    h.last().receive({ t: 'live', kind: 'doc.lease', data: { doc_id: DOC, user_id: null, until: null } })
    await h.settle()
    expect(h.store.editor(DOC, Date.now())).toBeNull()
  })

  it('keeps text typed offline and saves it once back', async () => {
    const h = await live(MEMBER, { [SAVE]: saved(11) }, docsWorld)
    h.session.startEditing(DOC)
    h.session.typeDoc(DOC, 'a')
    h.last().drop()
    await h.settle()
    h.session.typeDoc(DOC, 'offline words')
    await vi.advanceTimersByTimeAsync(900)
    expect(saves(h), 'nothing goes while offline').toBe(0)
    expect(frames(h)).toEqual([frame('a')])
    await vi.advanceTimersByTimeAsync(100)
    expect(h.sockets).toHaveLength(2)
    h.last().hello()
    await h.settle()
    expect(saves(h), 'saved once back').toBe(1)
    expect(frames(h), 'and sent live after the resume').toEqual([frame('offline words')])
    expect(h.last().sent[0]).toEqual({ t: 'resume', after_seq: 10 })
  })

  it('saves what is left when the person leaves a page, then lets it go', async () => {
    const save = later<Answer<unknown>>()
    const h = await live(MEMBER, { [SAVE]: () => save.promise }, docsWorld)
    h.session.startEditing(DOC)
    h.session.typeDoc(DOC, 'last words')
    h.session.stopEditing(DOC)
    await h.settle()
    expect(saves(h), 'at once, not after the pause').toBe(1)
    expect(frames(h)).toEqual([frame('last words')])
    save.give({ data: {}, seq: 11 })
    await h.settle()
    expect(frames(h), 'let go once saved').toEqual([frame('last words'), letGo])
    expect(h.store.editingAny).toBe(false)
  })

  it('says when everything is saved, after the answers to what is on its way', async () => {
    const save = later<Answer<unknown>>()
    const h = await live(MEMBER, { [SAVE]: () => save.promise }, docsWorld)
    await h.session.settled()
    h.session.startEditing(DOC)
    h.session.typeDoc(DOC, 'words')
    h.session.saveAllNow()
    let settled = false
    void h.session.settled().then(() => (settled = true))
    await h.settle()
    expect([saves(h), settled]).toEqual([1, false])
    save.give({ data: {}, seq: 11 })
    await h.settle()
    expect(settled).toBe(true)
    expect(h.store.allSaved).toBe(true)
  })

  it('sends a page’s save so it outlives the tab, when the browser can take it', async () => {
    const h = await live(
      MEMBER,
      { [SAVE]: saved(11), [`PATCH /docs/${DOC}`]: saved(12), [`PATCH /tasks/${uid(11)}`]: saved(13) },
      docsWorld,
    )
    const bytes = (content: string) =>
      byteLength(JSON.stringify(requestOf({ type: 'SaveDoc', id: DOC, base_version: 1, content }, WS).body))
    // Text whose save carries just as much as may go so (60,000 bytes: browsers take 64 KiB at
    // once, and may count more than the body): Arabic letters take two bytes each.
    const room = 60_000 - bytes('')
    const most = 'س'.repeat(Math.floor(room / 2)) + 'x'.repeat(room % 2)
    expect(bytes(most)).toBe(60_000)
    for (const text of ['short', most, `${most}y`]) {
      h.session.startEditing(DOC)
      h.session.typeDoc(DOC, text)
      h.session.stopEditing(DOC)
      await h.settle()
    }
    // Its title too; other changes go as usual (the tab asks before it closes while one is on its way).
    h.session.change({ type: 'RenameDoc', id: DOC, title: 'Renamed' })
    h.session.change({ type: 'UpdateTask', id: uid(11), patch: { title: 'Header v2' } })
    await h.settle()
    expect(h.calls.slice(-5)).toEqual([SAVE, SAVE, SAVE, `PATCH /docs/${DOC}`, `PATCH /tasks/${uid(11)}`])
    expect(h.sentHow.slice(-5)).toEqual([
      { keepalive: true },
      { keepalive: true },
      undefined,
      { keepalive: true },
      undefined,
    ])
  })

  it('asks the browser itself to carry a page’s save past the tab’s end', async () => {
    const asked: [string, boolean | undefined][] = []
    vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
      asked.push([`${init.method} ${url}`, init.keepalive])
      if (url.endsWith('/snapshot')) return new Response(JSON.stringify(docsWorld(MEMBER)), { status: 200 })
      return new Response('{}', { status: 200, headers: { 'x-ob-seq': '11' } })
    })
    const sockets: FakeSocket[] = []
    const store = new Store()
    const session = new Session({
      workspace: WS,
      store,
      open: (url) => {
        sockets.push(new FakeSocket(url))
        return sockets.at(-1) as unknown as WebSocket
      },
      location: { protocol: 'https:', host: 'board.example.com' },
    })
    try {
      session.start()
      await vi.advanceTimersByTimeAsync(1)
      sockets[0]!.hello()
      await vi.advanceTimersByTimeAsync(1)
      expect(session.startEditing(DOC)).toBe(true)
      session.typeDoc(DOC, 'words')
      session.stopEditing(DOC)
      await vi.advanceTimersByTimeAsync(1)
      expect(asked).toEqual([
        [`GET /api/v1/workspaces/${WS}/snapshot`, undefined],
        [`PUT /api/v1/docs/${DOC}/content`, true],
      ])
      expect(store.allSaved).toBe(true)
    } finally {
      session.stop()
      vi.unstubAllGlobals()
    }
  })

  it('settles a save that crossed someone else’s as the person picks, and saves that at once', async () => {
    const bodies: unknown[] = []
    const crossed = new ApiError(409, 'conflict', 'Someone saved this page first.', undefined, {
      content: 'Theirs',
      version: 2,
      user_id: uid(OWNER),
    })
    const h = await live(
      MEMBER,
      {
        [SAVE]: (body) => {
          bodies.push(body)
          return bodies.length === 1 ? Promise.reject(crossed) : answer({}, 12)
        },
      },
      docsWorld,
    )
    h.session.startEditing(DOC)
    h.session.typeDoc(DOC, 'Mine')
    h.session.stopEditing(DOC)
    await h.settle()
    expect(h.store.takeNotices()).toEqual([
      { type: 'doc-conflict', doc: DOC, mine: 'Mine', theirs: 'Theirs', theirsVersion: 2, by: uid(OWNER) },
    ])
    expect(h.store.allSaved).toBe(false)
    h.session.settleConflict(DOC, 'both', 'Mine', 'Theirs', 2)
    await h.settle()
    expect(bodies).toEqual([
      { base_version: 1, content: 'Mine' },
      { base_version: 2, content: both('Theirs', 'Mine') },
    ])
    expect(frames(h), 'let go once saved').toEqual([frame('Mine'), letGo])
    expect(h.store.allSaved).toBe(true)
  })

  it('lets no more time pass once stopped', async () => {
    const h = await live(MEMBER, { [SAVE]: saved(11) }, docsWorld)
    const tick = vi.spyOn(h.store, 'tick')
    h.session.stop()
    h.session.startEditing(DOC)
    await vi.advanceTimersByTimeAsync(3 * TICK_MS)
    expect(tick).not.toHaveBeenCalled()
  })

  it('lets time pass ten times a second while a page is being edited, else once a second', async () => {
    const h = await live(MEMBER, { [SAVE]: saved(11) }, docsWorld)
    const tick = vi.spyOn(h.store, 'tick')
    await vi.advanceTimersByTimeAsync(TICK_MS)
    expect(tick).toHaveBeenCalledTimes(1)
    tick.mockClear()
    h.session.startEditing(DOC)
    await vi.advanceTimersByTimeAsync(10 * EDITING_TICK_MS)
    expect(tick).toHaveBeenCalledTimes(10)
    h.session.stopEditing(DOC)
    tick.mockClear()
    await vi.advanceTimersByTimeAsync(3 * TICK_MS)
    expect(tick).toHaveBeenCalledTimes(3)
  })
})
