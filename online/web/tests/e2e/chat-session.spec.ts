// Chat's live session against a real server, as the web app runs it but without a page: people's
// sessions (src/lib/session.ts and the store under it) on the workspace the browser tests use. A
// channel's newest page and what is said while it is on its way meet without gaps, older pages
// join in front, edits and deletions reach the copies, a session that was offline catches up and
// one loaded again asks for its page again, and who is online and typing, and what one writes, go
// from one session to another.
import './app-version.ts'
import { expect, test } from '@playwright/test'
import { send } from '../../src/lib/api.ts'
import { Session } from '../../src/lib/session.ts'
import { personMention } from '../../src/lib/state/chat-rules.ts'
import { Store } from '../../src/lib/state/store.ts'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { MessageRecord } from '../../src/lib/types/MessageRecord.ts'
import type { SignedIn } from '../../src/lib/types/SignedIn.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER, PASSWORD } from './people.ts'
import { join } from './team.ts'

type Client = Awaited<ReturnType<typeof client>>

const running: Session[] = []

test.afterEach(() => {
  for (const session of running.splice(0)) session.stop()
})

/** Someone's session and store, signed in with a sign-in of their own as in the web app, but with
 * a token where a page has its cookie. While `net.offline`, nothing reaches the server. */
async function client(baseURL: string, email: string) {
  const login = await fetch(`${baseURL}/api/v1/auth/login`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ email, password: PASSWORD, device: 'session check', cookie: false }),
  })
  const text = await login.text()
  expect(login.ok, text).toBe(true)
  const signed = JSON.parse(text) as SignedIn
  const auth = { authorization: `Bearer ${signed.token}` }
  const net = { offline: false, frames: 0 }
  const asked: string[] = []
  const holds: { read: () => void; released: Promise<void> }[] = []
  const store = new Store()
  const { protocol, host } = new URL(baseURL)
  const session = new Session({
    workspace: signed.workspaces[0]!.id,
    store,
    request: async (method, path, body) => {
      asked.push(`${method} ${path}`)
      const answer = await send(method, path, body, (input, init) =>
        net.offline
          ? Promise.reject(new TypeError('offline'))
          : fetch(`${baseURL}${input}`, { ...init, headers: { ...(init.headers as Record<string, string>), ...auth } }),
      )
      const hold = path.includes('/messages?') ? holds.shift() : undefined
      if (hold !== undefined) {
        hold.read()
        await hold.released
      }
      return answer
    },
    open: (url) => {
      // Node's WebSocket (undici's) takes headers.
      const socket = new WebSocket(net.offline ? 'ws://127.0.0.1:9/' : url, { headers: auth } as unknown as string)
      socket.addEventListener('message', () => net.frames++)
      return socket
    },
    location: { protocol, host },
  })
  running.push(session)
  session.start()
  await expect.poll(() => store.conn).toBe('live')
  return {
    id: signed.user.id,
    store,
    session,
    net,
    /** The pages of messages asked for. */
    pages: () => asked.filter((a) => a.includes('/messages?')),
    /** Holds the answer to the next page of messages, once the server has read it, until released. */
    hold() {
      let read!: () => void
      let release!: () => void
      const wasRead = new Promise<void>((resolve) => (read = resolve))
      holds.push({ read, released: new Promise<void>((resolve) => (release = resolve)) })
      return { read: wasRead, release }
    },
  }
}

/** The messages a client shows of a channel, as records (none before its first page). */
const shown = (c: Client, channel: string) => c.store.messages(channel)?.map((m) => m.record) ?? []

async function publicChannel(o: Owner, name: string): Promise<string> {
  return (await call<ChannelRecord>(o, 'POST', `/workspaces/${o.ws}/channels`, { kind: 'public', name })).id
}

/** Every message of a channel, as the server has them now. */
async function everything(o: Owner, channel: string): Promise<MessageRecord[]> {
  const all: MessageRecord[] = []
  let before = ''
  for (;;) {
    const page = await call<MessageRecord[]>(o, 'GET', `/channels/${channel}/messages?limit=200${before}`)
    all.unshift(...page)
    if (page.length < 200) return all
    before = `&before=${page[0]!.seq}`
  }
}

test('a channel’s pages and what is said while they are on their way meet without gaps', async ({
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const cleo = await join(o, playwright, baseURL!, { name: 'Cleo Chatter', email: 'cleo.chatter@example.com' })
  const channel = await publicChannel(o, 'session pages')
  const post = (body: string) => call<MessageRecord>(o, 'POST', `/channels/${channel}/messages`, { body })
  const said: MessageRecord[] = []
  for (let i = 1; i <= 120; i++) said.push(await post(`message ${i}`))
  const c = await client(baseURL!, cleo.email)

  // The newest page is read (71 to 120), and its answer held while the owner writes ten more,
  // edits one in the page and one before it, and deletes a new one: their events come first.
  const newest = c.hold()
  c.session.follow(channel)
  await newest.read
  const frames = c.net.frames
  for (let i = 121; i <= 130; i++) said.push(await post(`message ${i}`))
  await call(o, 'PATCH', `/messages/${said[100]!.id}`, { body: 'message 101, edited' })
  await call(o, 'PATCH', `/messages/${said[10]!.id}`, { body: 'message 11, edited' })
  await call(o, 'DELETE', `/messages/${said[124]!.id}`)
  await expect.poll(() => c.net.frames - frames).toBeGreaterThanOrEqual(13)
  expect(c.store.messages(channel), 'the events wait for the page').toBeNull()
  newest.release()
  let server = await everything(o, channel)
  expect(server.map((m) => m.seq)).toEqual(said.map((m) => m.seq))
  await expect.poll(() => shown(c, channel)).toEqual(server.slice(70))
  expect(shown(c, channel)[30]!.body).toBe('message 101, edited')
  expect(shown(c, channel)[54]).toMatchObject({ body: '', mentions: [] })
  expect(shown(c, channel)[54]!.deleted_at).not.toBeNull()

  // The page before (21 to 70) is read and held while the owner edits a message in it.
  const older = c.hold()
  c.session.loadOlder(channel)
  await older.read
  const frames2 = c.net.frames
  await call(o, 'PATCH', `/messages/${said[50]!.id}`, { body: 'message 51, edited' })
  await expect.poll(() => c.net.frames - frames2).toBeGreaterThanOrEqual(1)
  older.release()
  await expect.poll(() => shown(c, channel)[0]?.seq).toBe(21)
  expect(shown(c, channel)[30]!.body).toBe('message 51, edited')
  // The first page brings message 11 as it is now.
  c.session.loadOlder(channel)
  await expect.poll(() => shown(c, channel)[0]?.seq).toBe(1)
  server = await everything(o, channel)
  expect(shown(c, channel)).toEqual(server)
  expect(shown(c, channel)[10]!.body).toBe('message 11, edited')
  expect(c.store.thread(channel)!.hasOlder()).toBe(false)
  expect(c.pages()).toEqual([
    `GET /channels/${channel}/messages?limit=50`,
    `GET /channels/${channel}/messages?limit=50&before=71`,
    `GET /channels/${channel}/messages?limit=50&before=21`,
  ])
})

test('a session that was offline catches up, and one loaded again asks for its page again', async ({
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const ivo = await join(o, playwright, baseURL!, { name: 'Ivo Outage', email: 'ivo.outage@example.com' })
  const channel = await publicChannel(o, 'session offline')
  const post = (body: string) => call<MessageRecord>(o, 'POST', `/channels/${channel}/messages`, { body })
  const first = await post('before the outage')
  const c = await client(baseURL!, ivo.email)
  c.session.follow(channel)
  await expect.poll(() => shown(c, channel).length).toBe(1)

  c.net.offline = true
  c.session.networkLost()
  expect(c.store.conn).toBe('offline')
  const second = await post('during the outage')
  await post('also during it')
  await call(o, 'PATCH', `/messages/${first.id}`, { body: 'before the outage, edited' })
  await call(o, 'DELETE', `/messages/${second.id}`)
  c.net.offline = false
  c.session.retryNow()
  const server = await everything(o, channel)
  await expect.poll(() => shown(c, channel), { timeout: 15_000 }).toEqual(server)
  expect(c.pages(), 'caught up from the events since, not a page').toHaveLength(1)

  // Ivo's role changes, which the store answers by loading the workspace again: the page is
  // asked for again.
  await call(o, 'PATCH', `/workspaces/${o.ws}/members/${ivo.id}`, { role: 'admin' })
  await expect.poll(() => c.pages()).toHaveLength(2)
  await expect.poll(() => shown(c, channel)).toEqual(server)
  await call(o, 'PATCH', `/workspaces/${o.ws}/members/${ivo.id}`, { role: 'member' })
})

test('who is online and typing, and what one writes, goes from one session to another', async ({
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const rhea = await join(o, playwright, baseURL!, { name: 'Rhea Relay', email: 'rhea.relay@example.com' })
  const channel = await publicChannel(o, 'session typing')
  const maya = await client(baseURL!, OWNER.email)
  const r = await client(baseURL!, rhea.email)
  for (const c of [maya, r]) c.session.follow(channel)
  await expect.poll(() => maya.store.isOnline(r.id)).toBe(true)
  await expect.poll(() => r.store.isOnline(maya.id)).toBe(true)
  await expect.poll(() => maya.store.messages(channel)).toEqual([])

  r.session.typing(channel)
  await expect.poll(() => maya.store.typingIn(channel, Date.now())).toEqual([r.id])

  // Rhea writes to Maya: it shows at once in her session, then in Maya's as the server keeps it,
  // and ends her typing there.
  const id = crypto.randomUUID()
  const body = `${personMention(maya.id, OWNER.name)} hello`
  expect(r.session.change({ type: 'PostMessage', id, channel_id: channel, body })).toBeNull()
  expect(r.store.messages(channel)).toMatchObject([{ sending: true, record: { id, body, seq: 0 } }])
  await expect.poll(() => shown(maya, channel).map((m) => m.id)).toEqual([id])
  expect(shown(maya, channel)[0]).toMatchObject({ seq: 1, author_id: r.id, body, mentions: [maya.id] })
  expect(maya.store.typingIn(channel, Date.now())).toEqual([])
  expect(maya.store.shown!.reads[channel]).toMatchObject({ unread: 1, mentions: [1] })
  await expect.poll(() => shown(r, channel)[0]?.seq).toBe(1)

  expect(r.session.change({ type: 'EditMessage', id, channel_id: channel, body: 'hello, edited' })).toBeNull()
  await expect.poll(() => shown(maya, channel)[0]?.body).toBe('hello, edited')
  expect(shown(maya, channel)[0]!.edited_at).not.toBeNull()
  expect(maya.store.shown!.reads[channel]).toMatchObject({ unread: 1, mentions: [] })
  expect(r.session.change({ type: 'DeleteMessage', id, channel_id: channel })).toBeNull()
  await expect.poll(() => shown(maya, channel)[0]?.deleted_at ?? null).not.toBeNull()
  expect(maya.store.shown!.reads[channel]).toMatchObject({ unread: 0, mentions: [] })
  expect(await everything(o, channel)).toEqual(shown(maya, channel))

  // Rhea's session ends: she is gone from Maya's.
  r.session.stop()
  await expect.poll(() => maya.store.isOnline(r.id)).toBe(false)
})
