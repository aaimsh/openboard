// The web app's replica against a real server: a snapshot, plus the events after it applied as the
// web app applies them (src/lib/state/replica.ts), equals the snapshot read afterwards, for an
// owner, a member and a guest. Ports of the server's checks of the Rust replica
// (crates/ob-server/tests/snapshot.rs, chat.rs and docs.rs), on the workspace the other browser
// tests use: each test makes people and projects of its own and leaves the workspace's name as
// it found it.
import { expect, test, type APIRequestContext, type PlaywrightWorkerArgs } from '@playwright/test'
import { addBundle, addChannelBundle, applyEvent } from '../../src/lib/state/replica.ts'
import type { ChannelBundle } from '../../src/lib/types/ChannelBundle.ts'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import type { EventEnvelope } from '../../src/lib/types/EventEnvelope.ts'
import type { MessageRecord } from '../../src/lib/types/MessageRecord.ts'
import type { ProjectBundle } from '../../src/lib/types/ProjectBundle.ts'
import type { SignedIn } from '../../src/lib/types/SignedIn.ts'
import type { Snapshot } from '../../src/lib/types/Snapshot.ts'
import { OWNER, PASSWORD, WORKSPACE } from './people.ts'

type Playwright = PlaywrightWorkerArgs['playwright']
type Made = { id: string }

/** Someone signed in through the API with a session of their own, as an app is. */
class Person {
  readonly id: string
  readonly ws: string
  readonly #http: APIRequestContext

  constructor(id: string, ws: string, http: APIRequestContext) {
    this.id = id
    this.ws = ws
    this.#http = http
  }

  async call<T>(method: string, path: string, body?: unknown): Promise<T> {
    const response = await this.#http.fetch(`/api/v1${path}`, { method, data: body })
    const text = await response.text()
    expect(response.ok(), `${method} ${path}: ${response.status()} ${text}`).toBe(true)
    return (text ? JSON.parse(text) : undefined) as T
  }

  get<T>(path: string) {
    return this.call<T>('GET', path)
  }
  post<T = Made>(path: string, body: unknown = {}) {
    return this.call<T>('POST', path, body)
  }
  patch<T = Made>(path: string, body: unknown) {
    return this.call<T>('PATCH', path, body)
  }
  put<T = Made>(path: string, body: unknown = {}) {
    return this.call<T>('PUT', path, body)
  }
  delete(path: string) {
    return this.call<unknown>('DELETE', path)
  }

  snapshot() {
    return this.get<Snapshot>(`/workspaces/${this.ws}/snapshot`)
  }
}

async function signedIn(playwright: Playwright, baseURL: string, path: string, body: object): Promise<Person> {
  const anon = await playwright.request.newContext({ baseURL })
  const response = await anon.post(`/api/v1${path}`, {
    data: { ...body, password: PASSWORD, device: 'replica check', cookie: false },
  })
  expect(response.ok(), await response.text()).toBe(true)
  const signed = (await response.json()) as SignedIn
  await anon.dispose()
  const http = await playwright.request.newContext({
    baseURL,
    extraHTTPHeaders: { authorization: `Bearer ${signed.token}` },
  })
  return new Person(signed.user.id, signed.workspaces[0]!.id, http)
}

/** A workspace of people for one test: the owner, and a member and a guest who join now. */
async function team(playwright: Playwright, baseURL: string | undefined, tag: string) {
  const base = baseURL ?? ''
  const owner = await signedIn(playwright, base, '/auth/login', { email: OWNER.email })
  const join = async (name: string, role: string, projects: object[]) => {
    const invite = await owner.post<{ token: string }>(`/workspaces/${owner.ws}/invites`, { role, projects })
    const email = `${name.split(' ')[0]!.toLowerCase()}.${tag}@example.com`
    return signedIn(playwright, base, `/invites/${invite.token}/accept`, { name, email })
  }
  return { owner, join }
}

const project = (owner: Person, name: string, visibility = 'open') =>
  owner.post(`/workspaces/${owner.ws}/projects`, { name, visibility })

async function lane(person: Person, projectId: string, status: string): Promise<string> {
  const bundle = await person.get<ProjectBundle>(`/projects/${projectId}/snapshot`)
  return bundle.lanes.find((l) => l.status === status)!.id
}

const task = (person: Person, laneId: string, projectId: string, title: string) =>
  person.post(`/projects/${projectId}/tasks`, { lane_id: laneId, title })

const mention = (id: string, name: string) => `@[${name}](user:${id})`

type Caught = { snap: Snapshot; bundles: string[]; reloads: number }

/** What a client does: applies the events after its snapshot, fetching a project's or a
 * channel's bundle when let in, and reloading when told to. */
async function catchUp(person: Person, start: Snapshot): Promise<Caught> {
  const caught: Caught = { snap: structuredClone(start), bundles: [], reloads: 0 }
  pages: for (;;) {
    const page = await person.get<{ head_seq: number; events: EventEnvelope[] }>(
      `/workspaces/${person.ws}/events?after=${caught.snap.head_seq}`,
    )
    expect(page.events.length, 'one page is enough for this test').toBeLessThan(500)
    for (const ev of page.events) {
      const applied = applyEvent(caught.snap, ev)
      switch (applied.type) {
        case 'done':
        case 'ignored':
          break
        case 'needs-project':
          addBundle(caught.snap, await person.get<ProjectBundle>(`/projects/${applied.project}/snapshot`))
          caught.bundles.push(applied.project)
          break
        case 'needs-channel':
          addChannelBundle(caught.snap, await person.get<ChannelBundle>(`/channels/${applied.channel}`))
          break
        case 'needs-resync':
          caught.snap = await person.snapshot()
          caught.reloads += 1
          continue pages
        case 'malformed':
          throw new Error(`${applied.reason} in ${JSON.stringify(ev)}`)
      }
    }
    // Events the person may not see still move their cursor.
    caught.snap.head_seq = page.head_seq
    return caught
  }
}

/** Each person's snapshot from before the changes, caught up, equals their snapshot now. */
async function expectCaughtUp(viewers: [string, Person, Snapshot][]): Promise<Map<string, Caught>> {
  const results = new Map<string, Caught>()
  for (const [who, person, before] of viewers) {
    const caught = await catchUp(person, before)
    const after = await person.snapshot()
    for (const table of ['projects', 'lanes', 'labels', 'modules', 'tasks', 'pins', 'people'] as const) {
      expect(caught.snap[table], `${who}: ${table}`).toEqual(after[table])
    }
    for (const table of ['project_members', 'channels', 'channel_members', 'reads', 'docs'] as const) {
      expect(caught.snap[table], `${who}: ${table}`).toEqual(after[table])
    }
    expect(caught.snap, who).toEqual(after)
    results.set(who, caught)
  }
  return results
}

test('a snapshot plus the later events equals the later snapshot', async ({ playwright, baseURL }) => {
  const { owner, join } = await team(playwright, baseURL, 'board')
  const web = (await project(owner, 'Website')).id
  const app = (await project(owner, 'App', 'private')).id
  const gone = (await project(owner, 'Old')).id
  const member = await join('Mia Member', 'member', [])
  const guest = await join('Gus Guest', 'guest', [{ project_id: web, role: 'editor' }])
  const viewers: [string, Person, Snapshot][] = []
  for (const [who, person] of [['owner', owner], ['member', member], ['guest', guest]] as const) {
    viewers.push([who, person, await person.snapshot()])
  }

  // A day's work across every kind of change.
  const todo = await lane(owner, web, 'todo')
  const doing = await lane(owner, web, 'doing')
  const a = (await task(owner, todo, web, 'تصميم الصفحة')).id
  const b = (await task(member, todo, web, 'Fix the header')).id
  const c = (await task(guest, doing, web, 'Guest’s item')).id
  const label = (await owner.post(`/projects/${web}/labels`, { name: 'Bug' })).id
  const module = (await owner.post(`/projects/${web}/modules`, { name: 'Launch' })).id
  await owner.patch(`/tasks/${a}`, { label_ids: [label], module_id: module, priority: 'high', assignee_id: member.id })
  await member.patch(`/tasks/${b}`, { notes: 'مرحبا', notes_version: 0 })
  await owner.post(`/tasks/${b}/move`, { lane_id: doing })
  await owner.post(`/tasks/${c}/status`, { status: 'done' })
  for (const person of [owner, member, guest]) {
    await person.post(`/workspaces/${owner.ws}/pins`, { kind: 'task', item_id: a })
  }
  await owner.post(`/workspaces/${owner.ws}/pins`, { kind: 'module', item_id: module })
  await owner.delete(`/modules/${module}`)
  const review = (await owner.post(`/projects/${web}/lanes`, { name: 'Review', status: 'doing' })).id
  await owner.patch(`/lanes/${review}`, { status: 'done' })
  await owner.delete(`/lanes/${review}?move_to=${todo}`)
  await owner.delete(`/labels/${label}`)
  await owner.post(`/tasks/${c}/archive`)
  await owner.delete(`/tasks/${b}`)
  await owner.patch(`/projects/${web}`, { name: 'Site' })
  // Access moves: the guest gains App, the member loses Website when it goes private, Old goes.
  const appTodo = await lane(owner, app, 'todo')
  await task(owner, appTodo, app, 'Before the guest')
  await owner.put(`/projects/${app}/members/${guest.id}`, { role: 'viewer' })
  await task(owner, appTodo, app, 'After the guest')
  await owner.patch(`/projects/${web}`, { visibility: 'private' })
  await owner.delete(`/projects/${gone}`)
  await owner.patch(`/workspaces/${owner.ws}`, { name: 'الفريق' })
  await owner.patch(`/workspaces/${owner.ws}/members/${member.id}`, { role: 'admin' })
  await owner.patch(`/workspaces/${owner.ws}`, { name: WORKSPACE })

  const caught = await expectCaughtUp(viewers)
  for (const [who, , before] of viewers) {
    expect(caught.get(who)!.snap.tasks, `${who}: the work changed what they see`).not.toEqual(before.tasks)
  }
  // The guest gains App. The member, made admin at the end, gains Website and App, and manages
  // every other project now, which comes again too (other tests' projects among them).
  expect(caught.get('owner')!.bundles).toEqual([])
  expect(caught.get('guest')!.bundles).toEqual([app])
  const memberBundles = caught.get('member')!.bundles
  expect(memberBundles).toEqual(expect.arrayContaining([web, app]))
  const memberNow = caught.get('member')!.snap
  for (const id of memberBundles) expect(memberNow.projects[id], 'a project it sees now').toBeDefined()
  // The member reloads for their new role; the guest when Website goes private and the member,
  // who saw it as open, drops out of the people the guest may see.
  expect([...caught].map(([who, c]) => [who, c.reloads])).toEqual([
    ['owner', 0],
    ['member', 1],
    ['guest', 1],
  ])
})

test('a snapshot plus the later events on people and access equals the later snapshot', async ({
  playwright,
  baseURL,
}) => {
  const { owner, join } = await team(playwright, baseURL, 'people')
  const ws = owner.ws
  const web = (await project(owner, 'Website')).id
  const app = (await project(owner, 'App', 'private')).id
  const member = await join('Mia Member', 'member', [])
  const other = await join('Omar Other', 'member', [])
  const gone = await join('Dan Gone', 'member', [])
  const guest = await join('Gus Guest', 'guest', [{ project_id: web, role: 'editor' }])
  const todo = await lane(owner, web, 'todo')
  const done = await lane(owner, web, 'done')
  const assigned = async (laneId: string, title: string, who: Person) => {
    const id = (await task(owner, laneId, web, title)).id
    await owner.patch(`/tasks/${id}`, { assignee_id: who.id })
    return id
  }
  await assigned(todo, 'Header', member)
  await assigned(todo, 'Footer', other)
  await assigned(done, 'Logo', other)
  await assigned(todo, 'Menu', gone)
  await assigned(todo, 'تصميم', guest)
  const viewers: [string, Person, Snapshot][] = []
  for (const [who, person] of [['owner', owner], ['member', member], ['other', other], ['guest', guest]] as const) {
    viewers.push([who, person, await person.snapshot()])
  }

  // Invites: one revoked, one used by someone new, one left open; a reset link.
  const revoked = await owner.post(`/workspaces/${ws}/invites`, {
    role: 'guest',
    projects: [{ project_id: app, role: 'viewer' }],
    max_uses: 5,
  })
  await owner.delete(`/workspaces/${ws}/invites/${revoked.id}`)
  await join('Nadia New', 'member', [{ project_id: app, role: 'editor' }])
  await owner.post(`/workspaces/${ws}/invites`, { role: 'member', projects: [] })
  await owner.post(`/workspaces/${ws}/members/${other.id}/password-reset`)
  // People: a new name; a member made a guest, who loses the open project and their open work in
  // it; someone deactivated (their open work unassigned) and back again.
  await member.patch('/me', { name: 'مي Member' })
  await owner.patch(`/workspaces/${ws}/members/${other.id}`, { role: 'guest' })
  await owner.post(`/workspaces/${ws}/members/${gone.id}/deactivate`)
  await owner.post(`/workspaces/${ws}/members/${gone.id}/reactivate`)
  // Project access: the guest is let into App, then only views Website (their item there is
  // unassigned), then leaves it; the member manages App.
  await owner.put(`/projects/${app}/members/${guest.id}`, { role: 'editor' })
  await owner.put(`/projects/${web}/members/${guest.id}`, { role: 'viewer' })
  await owner.delete(`/projects/${web}/members/${guest.id}`)
  await owner.put(`/projects/${app}/members/${member.id}`, { role: 'manager' })

  const caught = await expectCaughtUp(viewers)
  const now = caught.get('owner')!.snap
  const stillAssigned = Object.values(now.tasks)
    .filter((t) => t.project_id === web && t.assignee_id !== null)
    .map((t) => t.title)
  expect(stillAssigned.sort(), 'open work of those who can no longer edit is unassigned').toEqual(['Header', 'Logo'])
  expect(now.people[gone.id]?.deactivated, 'back again').toBe(false)
  // Of this test's invites (other tests' share the workspace), the one revoked.
  const made = Object.values(now.invites).filter((i) => !(i.id in viewers[0]![2].invites))
  expect(made.filter((i) => i.revoked_at !== null).map((i) => i.id)).toEqual([revoked.id])
  // The guest's people change with their projects, so they reload rather than fetch App alone.
  const guestNow = caught.get('guest')!.snap
  expect(guestNow.projects[app], 'let into App').toBeDefined()
  expect(guestNow.projects[web], 'out of Website').toBeUndefined()
  expect(caught.get('other')!.reloads, 'made a guest').toBeGreaterThan(0)
})

test('a snapshot plus the later chat events equals the later snapshot', async ({ playwright, baseURL }) => {
  const { owner, join } = await team(playwright, baseURL, 'chat')
  const web = (await project(owner, 'Website')).id
  const app = (await project(owner, 'App', 'private')).id
  const member = await join('Mia Member', 'member', [])
  const guest = await join('Gus Guest', 'guest', [{ project_id: web, role: 'editor' }])
  const viewers: [string, Person, Snapshot][] = []
  for (const [who, person] of [['owner', owner], ['member', member], ['guest', guest]] as const) {
    viewers.push([who, person, await person.snapshot()])
  }
  const channel = (person: Person, kind: string, name: string, members: string[]) =>
    person.post<ChannelRecord>(`/workspaces/${owner.ws}/channels`, { kind, name, members })
  const projectChannel = async (projectId: string) =>
    Object.values((await owner.snapshot()).channels).find((c) => c.project_id === projectId)!.id
  const post = (person: Person, channelId: string, body: string) =>
    person.post<MessageRecord>(`/channels/${channelId}/messages`, { body })

  const general = (await channel(member, 'public', 'Replica general', [])).id
  const leads = (await channel(member, 'private', 'Replica leads', [owner.id])).id
  const webChannel = await projectChannel(web)
  const appChannel = await projectChannel(app)
  await post(owner, general, `${mention(member.id, 'Mia')} hello`)
  const deleted = await post(member, general, 'to be deleted')
  await post(guest, webChannel, `${mention(owner.id, 'Owner')} سؤال`)
  await post(owner, webChannel, `${mention(guest.id, 'Gus')} جواب`)
  const edited = await post(owner, leads, 'draft')
  await owner.patch(`/messages/${edited.id}`, { body: 'final' })
  await member.delete(`/messages/${deleted.id}`)
  await member.post(`/channels/${general}/read`, { seq: 2 })
  const withGuest = (await member.post<ChannelRecord>(`/workspaces/${owner.ws}/dms`, { user_id: guest.id })).id
  await post(guest, withGuest, 'hi Mia')
  await member.put(`/channels/${leads}/members/${guest.id}`)
  await post(member, leads, `welcome ${mention(guest.id, 'Gus')}`)
  // The guest gains App and its channel; the project's key and name change.
  await post(owner, appChannel, 'before the guest')
  await owner.put(`/projects/${app}/members/${guest.id}`, { role: 'viewer' })
  await owner.patch(`/projects/${app}`, { key: 'CHAT2', name: 'The App' })
  await owner.patch(`/channels/${general}`, { topic: 'News' })
  const newer = (await project(owner, 'Newer')).id
  await post(owner, await projectChannel(newer), 'new project')

  const caught = await expectCaughtUp(viewers)
  for (const [who, , before] of viewers) {
    expect(caught.get(who)!.snap.reads, `${who}: what they have read changed`).not.toEqual(before.reads)
  }
})

test('a snapshot plus the later page events equals the later snapshot', async ({ playwright, baseURL }) => {
  const { owner, join } = await team(playwright, baseURL, 'pages')
  const web = (await project(owner, 'Website')).id
  const app = (await project(owner, 'App', 'private')).id
  const member = await join('Mia Member', 'member', [])
  const guest = await join('Gus Guest', 'guest', [{ project_id: web, role: 'editor' }])
  const viewers: [string, Person, Snapshot][] = []
  for (const [who, person] of [['owner', owner], ['member', member], ['guest', guest]] as const) {
    viewers.push([who, person, await person.snapshot()])
  }
  const page = (person: Person, body: object) => person.post<DocRecord>(`/workspaces/${owner.ws}/docs`, body)
  const save = (person: Person, doc: DocRecord, content: string) =>
    person.put<DocRecord>(`/docs/${doc.id}/content`, { base_version: doc.version, content })

  const handbook = await page(member, { title: 'Handbook', content: 'كيف نعمل' })
  const under = await page(member, { title: 'Onboarding', parent_id: handbook.id })
  await save(member, under, 'Day one')
  const plan = await save(guest, await page(guest, { project_id: web, title: 'Launch plan' }), 'Dates')
  await save(owner, plan, 'Dates, fixed')
  const secret = await page(owner, { project_id: app, title: 'App spec' })
  await owner.patch(`/docs/${handbook.id}`, { title: 'Team handbook' })
  await member.post(`/docs/${under.id}/move`, { parent_id: null })
  await member.post(`/docs/${handbook.id}/archive`)
  await member.delete(`/docs/${handbook.id}`)
  const draft = await page(owner, { project_id: web, title: 'Draft' })
  await owner.post(`/docs/${draft.id}/archive`)
  await owner.post(`/docs/${draft.id}/restore`)
  // The guest is let into App, with its page made before.
  await owner.put(`/projects/${app}/members/${guest.id}`, { role: 'viewer' })
  await save(owner, secret, 'Spec text')

  const caught = await expectCaughtUp(viewers)
  for (const [who, , before] of viewers) {
    expect(caught.get(who)!.snap.docs, `${who}: the pages they see changed`).not.toEqual(before.docs)
  }
})
