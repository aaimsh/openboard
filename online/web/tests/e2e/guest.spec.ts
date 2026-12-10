// M3's exit check: the guest flow end to end through the page, in two browsers. The owner invites
// a guest to one project; the guest joins from the link and sees only that project, in the page and
// from the server; the owner gives them a work item, adds them to a second project and removes them
// again, deactivates them, which signs them out at once, and gives them a reset link to come back
// with a new password.
//
// M4's exit check: a guest can't see or find other channels. Their page shows and finds only their
// project's channel, offers no new channel, and opens no other by link; nothing said, typed or
// done elsewhere reaches it live; and the server answers them as if the rest weren't there.
import { expect, test, type Page } from '@playwright/test'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { MessageRecord } from '../../src/lib/types/MessageRecord.ts'
import type { PersonRecord } from '../../src/lib/types/PersonRecord.ts'
import type { ProjectRecord } from '../../src/lib/types/ProjectRecord.ts'
import type { Snapshot } from '../../src/lib/types/Snapshot.ts'
import { isolated } from '../../src/lib/state/text.ts'
import type { TaskRecord } from '../../src/lib/types/TaskRecord.ts'
import { call, owner } from './owner.ts'
import { OWNER, PASSWORD, WORKSPACE } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { connection, greeting, join, signedIn, signIn } from './team.ts'
import { watch } from './watch.ts'

const SIGNED_OUT =
  'You were signed out: your session ended or your account was deactivated. Sign in again to continue.'
const NEW_PASSWORD = 'gus is back in the garden'

const side = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const projectList = (page: Page) => page.getByRole('list', { name: 'Projects' })
/** The names of the projects in the sidebar, in its order. */
const shown = (page: Page) => projectList(page).locator('li .t')
const head = (page: Page) => page.getByRole('main').locator('.head')
const assignedLink = (page: Page) => side(page).getByRole('link', { name: /^Assigned to me/ })
/** The sidebar's Assigned to me link, with how many open work items are the person's. */
const assigned = (n: number) => new RegExp(`^\\s*Assigned to me\\s*${n}\\s*$`)

/** A person's row on Members, and its buttons. */
function member(page: Page, name: string) {
  const tr = page.getByRole('row').filter({ has: page.getByText(name, { exact: true }) })
  return {
    tr,
    status: tr.getByRole('cell').nth(4),
    deactivate: tr.getByRole('button', { name: `Deactivate ${name}` }),
    reactivate: tr.getByRole('button', { name: `Reactivate ${name}` }),
    reset: tr.getByRole('button', { name: `Reset link for ${name}` }),
  }
}

test('a guest invited to one project works in it, is added elsewhere and removed, and comes back after being deactivated', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const everyone = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
  const maya = everyone.find((p) => p.email === OWNER.email)!
  const garden = await project(o, 'Guest garden', 'GGAR', 'private')
  const shed = await project(o, 'Guest shed', 'GSHD', 'private')
  // Open to every member, but not to guests unless they are added.
  const opened = await project(o, 'Guest open', 'GOPN')
  const ln = await lanes(o, garden)
  const item = await task(o, garden, { title: 'Water the tomatoes', lane_id: ln.todo })
  // Someone else's work there, which never counts as theirs.
  await task(o, garden, { title: 'Mend the fence', lane_id: ln.todo, assignee_id: maya.id })
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)

  // The owner invites a guest to the garden, as editor, with a link that works once.
  await side(mine).getByRole('link', { name: /^Invites/ }).click()
  await mine.getByRole('button', { name: 'Invite people' }).click()
  const dialog = mine.getByRole('dialog', { name: 'Invite people' })
  await dialog.getByLabel('Role', { exact: true }).selectOption('guest')
  await dialog.getByRole('checkbox', { name: 'Guest garden' }).check()
  await expect(dialog.getByRole('combobox', { name: 'Role in Guest garden' })).toHaveValue('editor')
  await dialog.getByRole('button', { name: 'Create link' }).click()
  const ready = mine.getByRole('dialog', { name: 'Invite link ready' })
  const link = (await ready.locator('.box').textContent())!
  expect(link).toMatch(new RegExp(`^${baseURL!}/join#[A-Za-z0-9_-]{20,}$`))
  await ready.getByRole('button', { name: 'Done' }).click()

  // The guest joins from the link, in a browser of their own, and sees only the garden.
  const gus = await (await browser.newContext()).newPage()
  const theirs = await watch(gus, [401, 403])
  await gus.goto(link)
  await expect(gus.getByRole('heading', { name: 'Join as a guest' })).toBeVisible()
  await expect(gus.getByRole('list', { name: 'Projects' }).getByRole('listitem')).toHaveText(['Guest garden editor'])
  await gus.getByLabel('Your name').fill('Gus Garden')
  await gus.getByLabel('Email').fill('gus.garden@example.com')
  await gus.getByLabel('Password (at least 10 characters)').fill(PASSWORD)
  await gus.getByRole('button', { name: `Join ${WORKSPACE}` }).click()
  await expect(greeting(gus)).toContainText('Gus')
  await expect(connection(gus)).toContainText('Connected · guest')
  await expect(shown(gus)).toHaveText(['Guest garden'])
  await expect(side(gus).getByText('Workspace', { exact: true })).toHaveCount(0)
  await expect(side(gus).getByRole('button', { name: 'New project' })).toHaveCount(0)
  await expect(assignedLink(gus)).toHaveText(assigned(0))
  // Nor does the server show them more: not the open project, nor its work.
  const seen = (await (await gus.request.get(`/api/v1/workspaces/${o.ws}/projects`)).json()) as ProjectRecord[]
  expect(seen.map((p) => p.name)).toEqual(['Guest garden'])
  expect((await gus.request.get(`/api/v1/projects/${opened.id}/snapshot`)).status()).toBe(404)
  const members = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
  const gusId = members.find((p) => p.email === 'gus.garden@example.com')!.id

  // The owner gives them the work item: it is theirs at once, and they can change it.
  await projectList(mine).getByText('Guest garden', { exact: true }).click()
  await mine
    .locator('.board .card')
    .filter({ has: mine.getByText('Water the tomatoes', { exact: true }) })
    .getByRole('link')
    .click()
  const assignee = mine.getByRole('dialog').getByRole('combobox', { name: 'Assignee', exact: true })
  await assignee.selectOption({ label: 'Gus Garden' })
  await mine.keyboard.press('Escape')
  await expect(assignedLink(gus)).toHaveText(assigned(1))
  await assignedLink(gus).click()
  await gus.getByRole('main').getByRole('link').filter({ hasText: 'Water the tomatoes' }).click()
  const title = gus.getByRole('dialog').getByRole('textbox', { name: 'Title', exact: true })
  await expect(title).toBeEditable()
  await title.fill('Water the tomatoes twice')
  await title.press('Enter')
  await expect.poll(async () => (await call<TaskRecord>(o, 'GET', `/tasks/${item.id}`)).title).toBe(
    'Water the tomatoes twice',
  )
  await gus.keyboard.press('Escape')

  // Added to the shed as viewer, they see it at once and can only look; removed, it goes at once.
  await projectList(mine).getByText('Guest shed', { exact: true }).click()
  await mine.getByRole('navigation', { name: 'Project' }).getByRole('link', { name: 'Members & access' }).click()
  const people = mine.getByLabel('Person to add')
  await expect(people.locator('option', { hasText: 'Gus Garden' })).toHaveText('\u2068Gus Garden\u2069 (guest)')
  await people.selectOption(gusId)
  await mine.getByLabel('Role to add as').selectOption('viewer')
  await mine.getByRole('button', { name: 'Add to project' }).click()
  await expect(shown(gus)).toHaveText(['Guest garden', 'Guest shed'])
  await projectList(gus).getByText('Guest shed', { exact: true }).click()
  await expect(head(gus).getByText('You can view')).toBeVisible()
  await expect(gus.getByRole('button', { name: 'New work item' })).toBeDisabled()
  await mine.getByRole('button', { name: 'Remove Gus Garden from Guest shed' }).click()
  await expect(shown(gus)).toHaveText(['Guest garden'])
  await expect(gus.getByRole('heading', { name: '404 · Not found' })).toBeVisible()
  const left = await call<{ user_id: string }[]>(o, 'GET', `/projects/${shed.id}/members`)
  expect(left.map((m) => m.user_id)).not.toContain(gusId)

  // Deactivated, they are signed out at once, their open work goes back, and they can't sign in.
  await side(mine).getByRole('link', { name: /^Members/ }).click()
  const g = member(mine, 'Gus Garden')
  await g.deactivate.click()
  await expect(g.status).toHaveText('deactivated')
  await expect(gus.getByText(SIGNED_OUT)).toBeVisible()
  await expect.poll(async () => (await call<TaskRecord>(o, 'GET', `/tasks/${item.id}`)).assignee_id).toBeNull()
  await gus.getByLabel('Email').fill('gus.garden@example.com')
  await gus.getByLabel('Password').fill(PASSWORD)
  await gus.getByRole('button', { name: 'Sign in' }).click()
  await expect(gus.getByText('This account is deactivated. Ask an admin.')).toBeVisible()

  // Reactivated, they come back with a reset link and a new password, to the garden alone.
  await g.reactivate.click()
  await expect(g.status).toHaveText('away')
  // Their sessions ended for good: reactivating brings none back.
  await gus.reload()
  await expect(gus.getByRole('button', { name: 'Sign in' })).toBeVisible()
  await expect(greeting(gus)).toHaveCount(0)
  await g.reset.click()
  const reset = mine.getByRole('dialog', { name: 'Reset link for Gus Garden' })
  const resetLink = (await reset.locator('.box').textContent())!
  await reset.getByRole('button', { name: 'Done' }).click()
  await gus.goto(resetLink)
  await expect(gus.getByRole('heading', { name: 'Choose a new password' })).toBeVisible()
  await gus.getByLabel('New password (at least 10 characters)').fill(NEW_PASSWORD)
  await gus.getByRole('button', { name: 'Save and sign in' }).click()
  await expect(greeting(gus)).toContainText('Gus')
  await expect(connection(gus)).toContainText('Connected · guest')
  await expect(shown(gus)).toHaveText(['Guest garden'])
  await expect(assignedLink(gus)).toHaveText(assigned(0))
  // Still an editor there, where their change stayed.
  await projectList(gus).getByText('Guest garden', { exact: true }).click()
  await expect(head(gus).getByText('You can edit')).toBeVisible()
  await expect(gus.locator('.board .card').getByText('Water the tomatoes twice', { exact: true })).toBeVisible()
  // The new password is theirs from now on.
  await side(gus).getByRole('button', { name: 'Sign out' }).click()
  await signIn(gus, 'gus.garden@example.com', NEW_PASSWORD)
  await expect(shown(gus)).toHaveText(['Guest garden'])
  expect(problems).toEqual([])
  expect(theirs).toEqual([])
})

/** What the server answers this browser's own sign-in (its cookie): the status, and the data. */
async function asked<T = unknown>(page: Page, method: string, path: string, data?: object) {
  const r = await page.request.fetch(`/api/v1${path}`, { method, data })
  return { status: r.status(), data: (r.ok() && r.status() !== 204 ? await r.json() : null) as T | null }
}

test('a guest sees and finds only their project’s channel and their own conversations, in the page and from the server', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const maya = (await call<{ user: PersonRecord }>(o, 'GET', '/me')).user
  // Private, so the guest sees only the owner, admins and the people on it.
  const home = await project(o, 'Guest chat home', 'GCHM', 'private')
  const away = await project(o, 'Guest chat away', 'GCAW', 'private')
  const item = await task(o, home, { title: 'Trim the hedge' })
  const moe = await join(o, playwright, baseURL!, { name: 'Moe Lobbyist', email: 'moe.lobbyist@example.com' })
  const ines = await join(o, playwright, baseURL!, {
    name: 'Ines Insider',
    email: 'ines.insider@example.com',
    role: 'guest',
    projects: [{ project_id: home.id, role: 'editor' }],
  })
  const lobby = await call<ChannelRecord>(moe, 'POST', `/workspaces/${o.ws}/channels`, {
    kind: 'public',
    name: 'guest-lobby',
  })
  const leads = await call<ChannelRecord>(moe, 'POST', `/workspaces/${o.ws}/channels`, {
    kind: 'private',
    name: 'guest-leads',
    members: [maya.id],
  })
  const theirs = await call<ChannelRecord>(moe, 'POST', `/workspaces/${o.ws}/dms`, { user_id: maya.id })
  const snap = await call<Snapshot>(o, 'GET', `/workspaces/${o.ws}/snapshot`)
  const channelOf = (p: { id: string }) => Object.values(snap.channels).find((c) => c.project_id === p.id)!
  const [own, other] = [channelOf(home), channelOf(away)]
  const unseen = [lobby, leads, theirs, other]
  const post = (c: { id: string }, body: string) =>
    call<MessageRecord>(o, 'POST', `/channels/${c.id}/messages`, { body })
  for (const c of unseen) await post(c, 'The zebrafinch budget, for @GCHM-1')
  await post(own, 'The zebrafinch on Monday, for @GCHM-1')

  const page = await (await browser.newContext()).newPage()
  const problems = await watch(page)
  const frames: string[] = []
  page.on('websocket', (ws) => ws.on('framereceived', (f) => frames.push(String(f.payload))))
  const requests: string[] = []
  page.on('request', (r) => {
    const { pathname } = new URL(r.url())
    if (pathname.startsWith('/api/')) requests.push(`${r.method()} ${pathname}`)
  })
  await page.goto('/')
  await signIn(page, ines.email)
  await expect(connection(page)).toContainText('Connected · guest')

  // Their project's channel, and nothing else; they can message someone, but make no channel.
  const channels = side(page).getByRole('list', { name: 'Channels' }).getByRole('link')
  await expect(channels).toHaveCount(1)
  await expect(channels).toHaveAccessibleName(/^gchm\b/)
  await expect(side(page).getByText('None yet.')).toBeVisible()
  await expect(side(page).getByRole('button', { name: 'New channel' })).toHaveCount(0)
  await expect(side(page).getByRole('button', { name: 'New message' })).toBeVisible()
  await page.keyboard.press('n')
  await page.keyboard.press('c')
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // Cmd-K finds no other channel, no one they can't see, and only the message they can.
  const k = page.getByRole('dialog', { name: 'Search' })
  const group = (name: string) =>
    k.getByRole('listbox', { name: 'Results' }).getByRole('group', { name, exact: true }).getByRole('option')
  const field = k.getByRole('combobox', { name: 'Search' })
  await page.keyboard.press('ControlOrMeta+k')
  for (const q of ['guest-', 'lobby', 'leads', 'gcaw']) {
    await field.fill(q)
    await expect(group('Channels')).toHaveCount(0)
  }
  await field.fill('gchm')
  await expect(group('Channels')).toHaveAccessibleName('#gchm')
  await field.fill('Moe')
  await expect(group('People')).toHaveCount(0)
  await field.fill('New Channel')
  await expect(k.getByText('Nothing you can see matches.')).toBeVisible()
  await field.fill('zebrafinch')
  await expect(group('Messages')).toHaveAccessibleName(
    '#gchm · Maya Chen: The zebrafinch on Monday, for \u2068@GCHM-1\u2069',
  )
  await page.keyboard.press('Escape')
  // Nor anyone to message they can't see.
  await side(page).getByRole('button', { name: 'New message' }).click()
  const whom = page.getByRole('dialog', { name: 'New message' }).getByRole('list', { name: 'People' })
  await expect(whom.getByRole('button', { name: /Maya Chen/ })).toBeVisible()
  await expect(whom.getByRole('button', { name: /Moe Lobbyist/ })).toHaveCount(0)
  await page.keyboard.press('Escape')

  // A link to another channel is Not found, as one that doesn't exist, and nothing is asked for it.
  for (const c of unseen) {
    await page.goto(`/w/acme/c/${c.id}`)
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Not found')
    await expect(connection(page)).toContainText('Connected')
  }
  expect(requests.filter((r) => unseen.some((c) => r.includes(c.id)))).toEqual([])

  // Live: someone they can't see comes online and types elsewhere, and things are said everywhere;
  // what reaches them is what is said and typed in their channel.
  const said = (text: string) => page.locator('.msg').filter({ hasText: text })
  await page.goto(`/w/acme/c/${own.id}`)
  await expect(said('The zebrafinch on Monday, for')).toBeVisible()
  // (What it asks for its own channel is seen here: so the check above would have seen the others.)
  expect(requests).toContain(`GET /api/v1/channels/${own.id}/messages`)
  const moes = await signedIn(browser, moe.email)
  await moes.goto(`/w/acme/c/${lobby.id}`)
  await moes.getByRole('textbox', { name: 'Message #guest-lobby' }).pressSequentially('zebrafinch typing')
  const mayas = await signedIn(browser, OWNER.email)
  await mayas.goto(`/w/acme/c/${own.id}`)
  await mayas.getByRole('textbox', { name: 'Message #gchm' }).pressSequentially('hello')
  await expect(page.locator('.typing')).toHaveText(`${isolated('Maya Chen')} is typing…`)
  await call(moe, 'POST', `/channels/${lobby.id}/messages`, { body: 'zebrafinch live' })
  for (const c of [leads, theirs, other]) await post(c, 'zebrafinch live too')
  await post(own, 'The zebrafinch is here')
  await expect(said('The zebrafinch is here')).toBeVisible()
  const leaked = frames.filter(
    (f) => [...unseen, moe].some((x) => f.includes(x.id)) || (f.includes('zebrafinch') && !f.includes(own.id)),
  )
  expect(leaked).toEqual([])
  expect(frames.filter((f) => f.includes('The zebrafinch is here'))).toHaveLength(1)

  // The server: the snapshot has their channel alone; the others can't be opened, read, posted in
  // or joined; search finds only what they can see; no direct message with someone they can't see.
  const theirSnap = await asked<Snapshot>(page, 'GET', `/workspaces/${o.ws}/snapshot`)
  expect(Object.keys(theirSnap.data!.channels)).toEqual([own.id])
  expect(Object.keys(theirSnap.data!.people)).not.toContain(moe.id)
  const listed = await asked<ChannelRecord[]>(page, 'GET', `/workspaces/${o.ws}/channels`)
  expect(listed.data!.map((c) => c.id)).toEqual([own.id])
  for (const c of unseen) {
    for (const path of [`/channels/${c.id}`, `/channels/${c.id}/messages`, `/channels/${c.id}/members`]) {
      expect((await asked(page, 'GET', path)).status, path).toBe(404)
    }
    expect((await asked(page, 'POST', `/channels/${c.id}/messages`, { body: 'hi' })).status).toBe(404)
    expect((await asked(page, 'PUT', `/channels/${c.id}/members/${ines.id}`, {})).status).toBe(404)
  }
  const found = await asked<{ messages: MessageRecord[] }>(page, 'GET', `/workspaces/${o.ws}/search?q=zebrafinch`)
  expect(found.data!.messages.map((m) => m.body)).toEqual([
    'The zebrafinch is here',
    'The zebrafinch on Monday, for @GCHM-1',
  ])
  expect((await asked(page, 'POST', `/workspaces/${o.ws}/dms`, { user_id: moe.id })).status).toBe(404)
  const mentions = await asked<MessageRecord[]>(page, 'GET', `/tasks/${item.id}/mentions`)
  expect(mentions.data!.map((m) => m.channel_id)).toEqual([own.id])

  // And a work item they can see lists the mention in their channel alone.
  await page.goto('/w/acme/p/GCHM?item=GCHM-1')
  const sheet = page.getByRole('dialog', { name: 'GCHM-1 Trim the hedge' })
  await expect(sheet.getByRole('heading', { name: 'Mentioned in 1' })).toBeVisible()
  await expect(sheet.getByRole('list', { name: /^Mentioned in/ }).getByRole('link')).toHaveAccessibleName(
    /^#gchm Maya Chen · /,
  )
  await expect(sheet.getByText('Only places you can see are listed.')).toBeVisible()
  expect(problems).toEqual([])
})
