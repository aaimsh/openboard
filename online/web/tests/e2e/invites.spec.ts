// Invites, the owner's and admins' screen (M3): the links that still work, with their role,
// projects, maker, expiry and uses; the invite dialog and its rules; the link shown once, which lets
// someone join and see only the projects it names; revoking; admins can't invite admins, and the
// screen is Not found for everyone else.
import { expect, test, type Locator, type Page } from '@playwright/test'
import { shortDate } from '../../src/lib/shell.ts'
import { localDate } from '../../src/lib/state/time.ts'
import type { InviteRecord } from '../../src/lib/types/InviteRecord.ts'
import type { PersonRecord } from '../../src/lib/types/PersonRecord.ts'
import type { ProjectMemberRecord } from '../../src/lib/types/ProjectMemberRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER, PASSWORD, WORKSPACE } from './people.ts'
import { project, type Made } from './projects.ts'
import { connection, greeting, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1400, height: 900 } })

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'
const MEMBER = 'Member: sees every open project and public channel'
const ADMIN = 'Admin: manages people and every project'
const GUEST = 'Guest: sees only the projects chosen below'
const NEEDS_A_PROJECT = 'A guest invite needs at least one project. That is what the guest will see.'
const NO_MANAGER = 'A guest can be editor or viewer, never manager.'
const LINK_GONE = 'This invite link no longer works'

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const projectList = (page: Page) => page.getByRole('list', { name: 'Projects' })
const invitesLink = (page: Page) => sidebar(page).getByRole('link', { name: /^Invites\s*\d+$/ })
/** The sidebar's Invites link says how many links still work. */
const counted = (n: number) => new RegExp(`^\\s*Invites\\s*${n}\\s*$`)
const toast = (page: Page, text: string) => page.locator('#toasts').getByRole('button', { name: text })

type Body = { role: string; projects?: { project_id: string; role: string }[]; max_uses?: number }

/** An invite made through the API, and its link. */
async function invite(o: Owner, baseURL: string, body: Body): Promise<string> {
  const made = await call<{ token: string }>(o, 'POST', `/workspaces/${o.ws}/invites`, { projects: [], ...body })
  return `${baseURL}/join#${made.token}`
}

/** The invites whose links still work, newest first, as the server has them. */
async function working(o: Owner): Promise<InviteRecord[]> {
  const all = await call<InviteRecord[]>(o, 'GET', `/workspaces/${o.ws}/invites`)
  return all.filter((i) => i.revoked_at === null && i.uses < i.max_uses && Date.parse(i.expires_at) > Date.now())
}

/** What the dialog asks the server for. */
function posted(page: Page, o: Owner) {
  return page.waitForRequest(
    (r) => r.method() === 'POST' && new URL(r.url()).pathname === `/api/v1/workspaces/${o.ws}/invites`,
  )
}

/** The changes and calls the page sends. */
function sent(page: Page): string[] {
  const list: string[] = []
  page.on('request', (r) => {
    const path = new URL(r.url()).pathname
    if (r.method() !== 'GET' && path.startsWith('/api/v1/')) list.push(`${r.method()} ${path.slice('/api/v1'.length)}`)
  })
  return list
}

async function openInvites(page: Page) {
  await invitesLink(page).click()
  await expect(page).toHaveURL('/w/acme/invites')
  await expect(page.getByRole('heading', { level: 1, name: 'Invites' })).toBeVisible()
  await expect(page).toHaveTitle('Invites · Acme')
}

/** An invite's row, found by a project key on it, and its cells. */
function row(page: Page, key: string) {
  const tr = page.getByRole('row').filter({ hasText: key })
  const cells = tr.getByRole('cell')
  return {
    tr,
    role: cells.nth(0),
    projects: cells.nth(1),
    by: cells.nth(2),
    expires: cells.nth(3),
    uses: cells.nth(4),
    revoke: tr.getByRole('button', { name: /^Revoke the / }),
  }
}

/** The invite dialog, and a project's checkbox and role menu in it. */
function dialog(page: Page) {
  const d = page.getByRole('dialog', { name: 'Invite people' })
  return {
    d,
    role: d.getByLabel('Role', { exact: true }),
    uses: d.getByLabel('Can be used'),
    error: d.getByRole('alert'),
    create: d.getByRole('button', { name: /^(Create link|Creating…)$/ }),
    project: (name: string) => ({
      box: d.getByRole('checkbox', { name }),
      role: d.getByRole('combobox', { name: `Role in ${name}` }),
    }),
  }
}

/** A click as Safari makes it: the button doesn't get the keyboard, and nothing else has it. */
async function clickWithoutFocus(button: Locator) {
  await button.page().evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
  await button.dispatchEvent('click')
}

/** When an invite stops working, as the page shows it. */
const expiry = (invite: InviteRecord) => shortDate(localDate(new Date(invite.expires_at)))

test('someone who joins from a link made here sees only the projects it names, in its roles', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const open = await project(o, 'Invite open', 'INVO')
  const secret = await project(o, 'Invite secret', 'INVS', 'private')
  const left = await project(o, 'Invite left out', 'INVL')
  const archived = await project(o, 'Invite archived', 'INVA')
  await call(o, 'POST', `/projects/${archived.id}/archive`)
  const mine = await signedIn(browser, OWNER.email)
  await mine.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: baseURL! })
  const problems = await watch(mine)
  const before = (await working(o)).length
  await openInvites(mine)
  await expect(invitesLink(mine)).toHaveText(counted(before))
  await expect(mine.getByRole('button', { name: /^Revoke the / })).toHaveCount(before)
  const asked = sent(mine)

  // A guest invite used once, unless changed; the owner may also invite admins.
  const invitePeople = mine.getByRole('button', { name: 'Invite people' })
  await invitePeople.click()
  const f = dialog(mine)
  await expect(f.role).toBeFocused()
  await expect(f.role).toHaveValue('guest')
  await expect(f.role.locator('option')).toHaveText([MEMBER, ADMIN, GUEST])
  await expect(f.uses).toHaveValue('1')
  await expect(f.uses.locator('option')).toHaveText(['once', '5 times', '25 times'])
  await expect(f.d).toContainText('expires in 7 days')
  for (const name of ['Invite open', 'Invite secret', 'Invite left out']) {
    await expect(f.project(name).box).not.toBeChecked()
    await expect(f.project(name).role).toHaveValue('editor')
  }
  await expect(f.d.getByRole('checkbox', { name: 'Invite archived' })).toHaveCount(0)
  await expect(f.d.getByText(NO_MANAGER)).toBeVisible()
  const manager = f.project('Invite secret').role.locator('option[value="manager"]')
  await expect(manager).toBeDisabled()
  // Were the menu to offer it anyway, it goes back, and the project isn't picked.
  await manager.evaluate((o: HTMLOptionElement) => (o.disabled = false))
  await f.project('Invite secret').role.selectOption('manager')
  await expect(f.project('Invite secret').role).toHaveValue('editor')
  await expect(f.project('Invite secret').box).not.toBeChecked()

  // All a guest sees is the invite's projects, so it names one; nothing is sent until it does.
  await f.create.click()
  await expect(f.error).toHaveText(NEEDS_A_PROJECT)
  expect(asked).toEqual([])

  // A member may manage a project; a role picked for a project picks the project. Made a guest
  // again, the manager becomes an editor. Any change clears the error.
  await f.role.selectOption('member')
  await expect(f.error).toHaveCount(0)
  await expect(f.d.getByText(NO_MANAGER)).toHaveCount(0)
  await f.project('Invite secret').role.selectOption('manager')
  await expect(f.project('Invite secret').box).toBeChecked()
  await f.role.selectOption('guest')
  await expect(f.project('Invite secret').role).toHaveValue('editor')
  await expect(f.project('Invite secret').box).toBeChecked()
  await f.project('Invite secret').role.selectOption('viewer')
  await f.project('Invite open').box.check()
  await f.uses.selectOption({ label: '5 times' })

  const request = posted(mine, o)
  await f.create.click()
  expect((await request).postDataJSON()).toEqual({
    role: 'guest',
    projects: [
      { project_id: open.id, role: 'editor' },
      { project_id: secret.id, role: 'viewer' },
    ],
    max_uses: 5,
  })

  // The link, shown this once.
  const ready = mine.getByRole('dialog', { name: 'Invite link ready' })
  await expect(ready).toContainText('Send this link yourself; OpenBoard Online sends no email.')
  const box = ready.locator('.box')
  await expect(box).toHaveText(new RegExp(`^${baseURL!}/join#[A-Za-z0-9_-]{20,}$`))
  await expect(ready).toContainText(
    'Accepting creates the account, the workspace membership and the project rows in one step. ' +
      'This is the only time the link is shown.',
  )
  const link = (await box.textContent())!
  await ready.getByRole('button', { name: 'Copy' }).click()
  await expect(toast(mine, 'Copied.')).toBeVisible()
  expect(await mine.evaluate(() => navigator.clipboard.readText())).toBe(link)
  await ready.getByRole('button', { name: 'Done' }).click()
  await expect(mine.getByRole('dialog')).toHaveCount(0)
  await expect(invitePeople).toBeFocused()

  // Its row, without the link: the server keeps only a hash of it.
  const [made] = await working(o)
  expect(made!.projects.map((p) => p.project_id).sort()).toEqual([open.id, secret.id].sort())
  const r = row(mine, 'INVO')
  await expect(r.role).toHaveText('guest')
  await expect(r.projects).toHaveText('INVO editor, INVS viewer')
  await expect(r.by).toHaveText(OWNER.name)
  await expect(r.expires).toHaveText(expiry(made!))
  await expect(r.uses).toHaveText('0/5')
  await expect(r.revoke).toHaveAccessibleName(`Revoke the guest invite to INVO, INVS from ${OWNER.name}`)
  await expect(mine.getByText('/join#')).toHaveCount(0)
  await expect(invitesLink(mine)).toHaveText(counted(before + 1))

  // Someone opens the link in a browser of their own.
  const gias = await (await browser.newContext()).newPage()
  const theirs = await watch(gias)
  await gias.goto(link)
  await expect(gias.getByText(`${OWNER.name} invited you to ${WORKSPACE}`, { exact: true })).toBeVisible()
  await expect(gias.getByRole('heading', { name: 'Join as a guest' })).toBeVisible()
  await expect(projectList(gias).getByRole('listitem')).toHaveText(['Invite open editor', 'Invite secret viewer'])
  await gias.getByLabel('Your name').fill('Gia Guest')
  await gias.getByLabel('Email').fill('gia.guest@example.com')
  await gias.getByLabel('Password (at least 10 characters)').fill(PASSWORD)
  await gias.getByRole('button', { name: `Join ${WORKSPACE}` }).click()
  await expect(greeting(gias)).toContainText('Gia')
  await expect(connection(gias)).toContainText('Connected · guest')
  await expect(projectList(gias).getByRole('listitem')).toHaveCount(2)
  await expect(projectList(gias).getByText('Invite open', { exact: true })).toBeVisible()
  await expect(projectList(gias).getByText('Invite secret', { exact: true })).toBeVisible()
  await expect(invitesLink(gias)).toHaveCount(0)

  // The use shows here at once; the link works four more times.
  await expect(r.uses).toHaveText('1/5')
  await expect(invitesLink(mine)).toHaveText(counted(before + 1))
  const people = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
  const gia = people.find((p) => p.email === 'gia.guest@example.com')!
  expect(gia.role).toBe('guest')
  const roleIn = async (p: Made) =>
    (await call<ProjectMemberRecord[]>(o, 'GET', `/projects/${p.id}/members`)).find((m) => m.user_id === gia.id)?.role
  expect(await roleIn(open)).toBe('editor')
  expect(await roleIn(secret)).toBe('viewer')
  expect(await roleIn(left)).toBeUndefined()
  expect(problems).toEqual([])
  expect(theirs).toEqual([])
})

test('revoking takes an invite off the list at once and its link stops working', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  // Only this test's invites are open.
  for (const i of await working(o)) await call(o, 'DELETE', `/workspaces/${o.ws}/invites/${i.id}`)
  const keys = ['REVA', 'REVB', 'REVC', 'REVD', 'REVE']
  const made: Made[] = []
  for (const key of keys) made.push(await project(o, `Revoke ${key}`, key))
  const links: string[] = []
  for (const p of made.slice(0, 4)) {
    links.push(await invite(o, baseURL!, { role: 'member', projects: [{ project_id: p.id, role: 'editor' }] }))
  }
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine, [401, 410])
  await openInvites(mine)
  await expect(invitesLink(mine)).toHaveText(counted(4))
  // Newest first.
  await expect(mine.getByRole('row').nth(1)).toContainText('REVD')
  await expect(mine.getByRole('row').nth(4)).toContainText('REVA')

  // One made or revoked elsewhere shows here at once.
  await invite(o, baseURL!, { role: 'guest', projects: [{ project_id: made[4]!.id, role: 'viewer' }] })
  await expect(row(mine, 'REVE').role).toHaveText('guest')
  await expect(invitesLink(mine)).toHaveText(counted(5))
  const [e] = await working(o)
  await call(o, 'DELETE', `/workspaces/${o.ws}/invites/${e!.id}`)
  await expect(row(mine, 'REVE').tr).toHaveCount(0)
  await expect(invitesLink(mine)).toHaveText(counted(4))

  // The keyboard goes to the next row's Revoke, else the one before, else to Invite people.
  await row(mine, 'REVC').revoke.click()
  await expect(row(mine, 'REVC').tr).toHaveCount(0)
  await expect(row(mine, 'REVB').revoke).toBeFocused()
  await expect(invitesLink(mine)).toHaveText(counted(3))
  await row(mine, 'REVA').revoke.click()
  await expect(row(mine, 'REVB').revoke).toBeFocused()
  await row(mine, 'REVD').revoke.click()
  await expect(row(mine, 'REVB').revoke).toBeFocused()
  await row(mine, 'REVB').revoke.click()
  await expect(mine.getByRole('button', { name: 'Invite people' })).toBeFocused()
  await expect(mine.getByRole('row').nth(1)).toHaveText('No open invites.')
  await expect(invitesLink(mine)).toHaveText(counted(0))
  await expect.poll(async () => (await working(o)).length).toBe(0)

  const other = await (await browser.newContext()).newPage()
  for (const link of links) {
    await other.goto(link)
    await expect(other.getByRole('heading', { name: LINK_GONE })).toBeVisible()
  }
  expect(problems).toEqual([])
})

test('admins invite members and guests but not admins; Invites is Not found for everyone else', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const ada = await join(o, playwright, baseURL!, { name: 'Ada Inviter', email: 'ada.inviter@example.com', role: 'admin' })
  const p = await project(o, 'Admin invites', 'ADMI')
  const adas = await signedIn(browser, ada.email)
  const problems = await watch(adas)

  // Members has Invite people too, and the keyboard comes back to it, even where a click doesn't
  // give a button the keyboard (Safari).
  await sidebar(adas).getByRole('link', { name: /^Members\s*\d+$/ }).click()
  await expect(adas.getByRole('heading', { level: 1, name: 'Members' })).toBeVisible()
  const fromMembers = adas.getByRole('button', { name: 'Invite people' })
  await clickWithoutFocus(fromMembers)
  const f = dialog(adas)
  await expect(f.role.locator('option')).toHaveText([MEMBER, GUEST])
  await f.d.getByRole('button', { name: 'Cancel' }).click()
  await expect(f.d).toHaveCount(0)
  await expect(fromMembers).toBeFocused()

  await openInvites(adas)
  const fromInvites = adas.getByRole('button', { name: 'Invite people' })
  await clickWithoutFocus(fromInvites)
  await f.role.selectOption('member')
  await f.project('Admin invites').role.selectOption('manager')
  await f.create.click()
  const ready = adas.getByRole('dialog', { name: 'Invite link ready' })
  await ready.getByRole('button', { name: 'Done' }).click()
  await expect(fromInvites).toBeFocused()
  const r = row(adas, 'ADMI')
  await expect(r.role).toHaveText('member')
  await expect(r.projects).toHaveText('ADMI manager')
  await expect(r.by).toHaveText('Ada Inviter')
  await expect(r.uses).toHaveText('0/1')
  const [made] = await working(o)
  expect(made).toMatchObject({ role: 'member', created_by: ada.id, projects: [{ project_id: p.id, role: 'manager' }] })

  // Made a member, the screen and the dialog are gone at once, and so is the way to them.
  await fromInvites.click()
  await expect(f.d).toBeVisible()
  await call(o, 'PATCH', `/workspaces/${o.ws}/members/${ada.id}`, { role: 'member' })
  await expect(adas.getByRole('heading', { name: '404 · Not found' })).toBeVisible()
  await expect(f.d).toHaveCount(0)
  await expect(adas).toHaveTitle('Not found · Acme')
  await expect(invitesLink(adas)).toHaveCount(0)
  await adas.goto('/w/acme/invites')
  await expect(adas.getByRole('heading', { name: '404 · Not found' })).toBeVisible()
  expect(problems).toEqual([])
})

test('offline, nothing can be invited or revoked, and the page says why', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Offline invites', 'OFFI')
  await invite(o, baseURL!, { role: 'member', projects: [{ project_id: p.id, role: 'viewer' }] })
  const mine = await signedIn(browser, OWNER.email)
  await openInvites(mine)
  const r = row(mine, 'OFFI')
  await mine.getByRole('button', { name: 'Invite people' }).click()
  const f = dialog(mine)
  await f.role.selectOption('member')

  await mine.context().setOffline(true)
  await expect(connection(mine)).not.toContainText('Connected')
  await expect(f.create).toBeDisabled()
  await expect(f.create).toHaveAttribute('title', OFFLINE)
  await mine.keyboard.press('Escape')
  await expect(r.revoke).toBeDisabled()
  await expect(r.revoke).toHaveAttribute('title', OFFLINE)

  await mine.context().setOffline(false)
  await expect(connection(mine)).toContainText('Connected')
  await expect(r.revoke).toBeEnabled()
  await expect(r.revoke).not.toHaveAttribute('title')
  await mine.getByRole('button', { name: 'Invite people' }).click()
  await expect(f.create).toBeEnabled()
  await expect(f.create).not.toHaveAttribute('title')
})

test('a refusal shows in the dialog; closed before the answer, the link shows all the same', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine, [401, 403])
  await openInvites(mine)
  const f = dialog(mine)
  const endpoint = `**/api/v1/workspaces/${o.ws}/invites`
  const refusal = { error: { code: 'forbidden', message: 'Refused for this test.' } }

  await mine.getByRole('button', { name: 'Invite people' }).click()
  await f.role.selectOption('member')
  await mine.route(endpoint, (route) => route.fulfill({ status: 403, json: refusal }))
  await f.create.click()
  await expect(f.error).toHaveText('Refused for this test.')
  await expect(f.create).toHaveText('Create link')
  await expect(f.create).toBeEnabled()
  await mine.unroute(endpoint)

  // While the server is answering, the button waits; the dialog can still be closed.
  let answer!: () => void
  const answered = new Promise<void>((resolve) => (answer = resolve))
  await mine.route(endpoint, async (route) => {
    await answered
    await route.continue()
  })
  const before = (await working(o)).length
  await f.create.click()
  await expect(f.create).toHaveText('Creating…')
  await expect(f.create).toBeDisabled()
  await mine.keyboard.press('Escape')
  await expect(f.d).toHaveCount(0)
  answer()
  const ready = mine.getByRole('dialog', { name: 'Invite link ready' })
  await expect(ready.locator('.box')).toHaveText(new RegExp(`^${baseURL!}/join#[A-Za-z0-9_-]{20,}$`))
  expect((await working(o)).length).toBe(before + 1)
  await ready.getByRole('button', { name: 'Done' }).click()
  await mine.unroute(endpoint)

  // A refusal that comes after the dialog closed shows as a note.
  let refuse!: () => void
  const refused = new Promise<void>((resolve) => (refuse = resolve))
  await mine.route(endpoint, async (route) => {
    await refused
    await route.fulfill({ status: 403, json: refusal })
  })
  await mine.getByRole('button', { name: 'Invite people' }).click()
  await f.role.selectOption('member')
  await f.create.click()
  await mine.keyboard.press('Escape')
  refuse()
  await expect(toast(mine, 'Refused for this test.')).toBeVisible()
  await expect(mine.getByRole('dialog')).toHaveCount(0)
  expect(problems).toEqual([])
})
