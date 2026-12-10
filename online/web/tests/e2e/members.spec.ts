// Members, the owner's and admins' screen (M3): everyone with their role, projects and status; a
// role change, a deactivation and a reactivation show in that person's browser at once; a reset
// link is shown once, copies, and works; admins can't make admins or change the owner, and the
// screen is Not found for everyone else.
import { expect, test, type Page } from '@playwright/test'
import type { PersonRecord } from '../../src/lib/types/PersonRecord.ts'
import type { TaskRecord } from '../../src/lib/types/TaskRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER, PASSWORD } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { onOneLine } from './layout.ts'
import { connection, greeting, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1400, height: 900 } })

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'
const SIGNED_OUT =
  'You were signed out: your session ended or your account was deactivated. Sign in again to continue.'

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const projectList = (page: Page) => page.getByRole('list', { name: 'Projects' })
const membersLink = (page: Page) => sidebar(page).getByRole('link', { name: /^Members\s*\d+$/ })
/** The sidebar's Members link says how many people are active. */
const counted = (n: number) => new RegExp(`^\\s*Members\\s*${n}\\s*$`)

/** A person's row on Members, and its cells. */
function row(page: Page, name: string) {
  const tr = page.getByRole('row').filter({ has: page.getByText(name, { exact: true }) })
  const cells = tr.getByRole('cell')
  return {
    tr,
    email: cells.nth(1),
    role: tr.getByRole('combobox', { name: `Role of ${name}` }),
    chip: cells.nth(2),
    projects: cells.nth(3),
    status: cells.nth(4),
    actions: cells.nth(5),
    reset: tr.getByRole('button', { name: `Reset link for ${name}` }),
    deactivate: tr.getByRole('button', { name: `Deactivate ${name}` }),
    reactivate: tr.getByRole('button', { name: `Reactivate ${name}` }),
  }
}

async function openMembers(page: Page) {
  await membersLink(page).click()
  await expect(page).toHaveURL('/w/acme/members')
  await expect(page.getByRole('heading', { level: 1, name: 'Members' })).toBeVisible()
  await expect(page).toHaveTitle('Members · Acme')
}

/** The changes the page asks the server for. */
function changes(page: Page): string[] {
  const sent: string[] = []
  page.on('request', (r) => {
    const path = new URL(r.url()).pathname
    if (r.method() !== 'GET' && path.startsWith('/api/v1/')) sent.push(`${r.method()} ${path.slice('/api/v1'.length)}`)
  })
  return sent
}

async function person(o: Owner, id: string): Promise<PersonRecord> {
  const people = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
  return people.find((p) => p.id === id)!
}

test('Members lists everyone; a role change shows in that person’s browser at once', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  await project(o, 'Members site', 'MEMS')
  const secret = await project(o, 'Members secret', 'MEMP', 'private')
  const mia = await join(o, playwright, baseURL!, { name: 'Mia Members', email: 'mia.members@example.com' })
  await call(o, 'PUT', `/projects/${secret.id}/members/${mia.id}`, { role: 'editor' })
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)
  const mias = await signedIn(browser, mia.email)

  await openMembers(mine)
  const people = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
  const active = people.filter((p) => !p.deactivated).length
  await expect(mine.getByRole('main').locator('.head')).toContainText(`${active} active`)
  await expect(membersLink(mine)).toHaveText(counted(active))
  await expect(mine.getByRole('row')).toHaveCount(people.length + 1)

  const maya = row(mine, OWNER.name)
  await expect(maya.chip).toHaveText('owner')
  await expect(maya.actions).toHaveText('The owner can’t be changed by admins')
  await expect(maya.tr.getByRole('button')).toHaveCount(0)
  await expect(maya.tr.getByRole('combobox')).toHaveCount(0)

  const m = row(mine, 'Mia Members')
  await expect(m.email).toHaveText('mia.members@example.com')
  await expect(m.role).toHaveValue('member')
  await expect(m.projects).toContainText('MEMS')
  await expect(m.projects).toContainText('MEMP')
  await expect(m.status).toHaveText('active')
  await expect(m.reset).toBeEnabled()
  await expect(m.deactivate).toBeEnabled()
  await expect(projectList(mias).getByText('Members site')).toBeVisible()

  // A guest sees only the projects they were added to; open ones go from their sidebar at once.
  await m.role.selectOption('guest')
  await expect(connection(mias)).toContainText('Connected · guest')
  await expect(projectList(mias).getByText('Members site')).toHaveCount(0)
  await expect(projectList(mias).getByText('Members secret')).toBeVisible()
  await expect(m.projects).toHaveText('MEMP')
  expect((await person(o, mia.id)).role).toBe('guest')

  // An admin gets the Workspace section.
  await expect(membersLink(mias)).toHaveCount(0)
  await m.role.selectOption('admin')
  await expect(connection(mias)).toContainText('Connected · admin')
  await expect(membersLink(mias)).toBeVisible()
  await expect(projectList(mias).getByText('Members site')).toBeVisible()

  await m.role.selectOption('member')
  await expect(connection(mias)).toContainText('Connected · member')
  await expect(membersLink(mias)).toHaveCount(0)
  expect((await person(o, mia.id)).role).toBe('member')
  expect(problems).toEqual([])
})

test('a reset link is shown once, copies, and lets that person choose a new password', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const rita = await join(o, playwright, baseURL!, { name: 'Rita Reset', email: 'rita.reset@example.com' })
  const ritas = await signedIn(browser, rita.email)
  const mine = await signedIn(browser, OWNER.email)
  await mine.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: baseURL! })
  const problems = await watch(mine, [401, 403])
  await openMembers(mine)
  const r = row(mine, 'Rita Reset')

  // A refusal says why, and the button works again.
  const refusal = { error: { code: 'forbidden', message: 'Refused for this test.' } }
  await mine.route('**/password-reset', (route) => route.fulfill({ status: 403, json: refusal }))
  await r.reset.click()
  await expect(mine.locator('#toasts').getByRole('button', { name: 'Refused for this test.' })).toBeVisible()
  await expect(r.reset).toBeEnabled()
  await expect(mine.getByRole('dialog')).toHaveCount(0)
  await mine.unroute('**/password-reset')

  await r.reset.click()
  const dialog = mine.getByRole('dialog', { name: 'Reset link for Rita Reset' })
  await expect(dialog).toBeVisible()
  const link = dialog.locator('.box')
  await expect(link).toHaveText(new RegExp(`^${baseURL!}/join#reset-[A-Za-z0-9_-]{20,}$`))
  await expect(dialog).toContainText(
    'Works once, for 24 hours. Give it to Rita Reset yourself. This is the only time the link is shown.',
  )
  const made = (await link.textContent())!
  await dialog.getByRole('button', { name: 'Copy' }).click()
  await expect(mine.locator('#toasts').getByRole('button', { name: 'Copied.' })).toBeVisible()
  expect(await mine.evaluate(() => navigator.clipboard.readText())).toBe(made)
  await dialog.getByRole('button', { name: 'Done' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(r.reset).toBeFocused()

  // The link sets a new password, signs in here, and signs out Rita's other browsers.
  const fresh = await (await browser.newContext()).newPage()
  await fresh.goto(made)
  await expect(fresh.getByRole('heading', { name: 'Choose a new password' })).toBeVisible()
  await fresh.getByLabel('New password (at least 10 characters)').fill('a new password for rita')
  await fresh.getByRole('button', { name: 'Save and sign in' }).click()
  await expect(greeting(fresh)).toContainText('Rita')
  await expect(ritas.getByText(SIGNED_OUT)).toBeVisible()

  // Used once, it no longer works.
  const again = await (await browser.newContext()).newPage()
  await again.goto(made)
  await expect(again.getByRole('heading', { name: 'This reset link no longer works' })).toBeVisible()
  expect(problems).toEqual([])
})

test('deactivating someone signs them out and unassigns their open work; reactivating lets them back', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Deactivation', 'DEAC')
  const ln = await lanes(o, p)
  const dina = await join(o, playwright, baseURL!, { name: 'Dina Deactivated', email: 'dina.gone@example.com' })
  const open = await task(o, p, { title: 'Open for Dina', lane_id: ln.todo, assignee_id: dina.id })
  const done = await task(o, p, { title: 'Done by Dina', lane_id: ln.done, assignee_id: dina.id })
  const dinas = await signedIn(browser, dina.email)
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)
  await openMembers(mine)
  const head = mine.getByRole('main').locator('.head')
  const before = Number((await head.textContent())!.match(/(\d+) active/)![1])

  const d = row(mine, 'Dina Deactivated')
  await d.deactivate.click()
  await expect(d.status).toHaveText('deactivated')
  await expect(d.reactivate).toBeFocused()
  await expect(d.role).toBeDisabled()
  await expect(d.reset).toBeDisabled()
  await expect(head).toContainText(`${before - 1} active`)
  await expect(membersLink(mine)).toHaveText(counted(before - 1))
  await expect(dinas.getByText(SIGNED_OUT)).toBeVisible()
  expect((await person(o, dina.id)).deactivated).toBe(true)
  expect((await call<TaskRecord>(o, 'GET', `/tasks/${open.id}`)).assignee_id, 'open work goes back').toBeNull()
  expect((await call<TaskRecord>(o, 'GET', `/tasks/${done.id}`)).assignee_id, 'done work keeps it').toBe(dina.id)

  await dinas.getByLabel('Email').fill(dina.email)
  await dinas.getByLabel('Password').fill(PASSWORD)
  await dinas.getByRole('button', { name: 'Sign in' }).click()
  await expect(dinas.getByText('This account is deactivated. Ask an admin.')).toBeVisible()

  await d.reactivate.click()
  await expect(d.status).toHaveText('active')
  await expect(d.deactivate).toBeFocused()
  await expect(d.role).toBeEnabled()
  await expect(head).toContainText(`${before} active`)
  await dinas.getByRole('button', { name: 'Sign in' }).click()
  await expect(greeting(dinas)).toContainText('Dina')
  expect(problems).toEqual([])
})

test('admins can’t make admins or change the owner; made a member, they lose Members at once', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const ada = await join(o, playwright, baseURL!, { name: 'Ada Admin', email: 'ada.admin@example.com', role: 'admin' })
  await join(o, playwright, baseURL!, { name: 'Ali Admin', email: 'ali.admin@example.com', role: 'admin' })
  await join(o, playwright, baseURL!, { name: 'Max Member', email: 'max.member@example.com' })
  const adas = await signedIn(browser, ada.email)
  const problems = await watch(adas)
  await openMembers(adas)

  const maya = row(adas, OWNER.name)
  await expect(maya.actions).toHaveText('The owner can’t be changed by admins')
  await expect(maya.tr.getByRole('button')).toHaveCount(0)
  const self = row(adas, 'Ada Admin')
  await expect(self.chip).toHaveText('admin')
  await expect(self.tr.getByRole('button')).toHaveCount(0)
  await expect(self.tr.getByRole('combobox')).toHaveCount(0)
  const max = row(adas, 'Max Member')
  await expect(max.role.locator('option')).toHaveText(['admin', 'member', 'guest'])
  await expect(max.role.locator('option[value="admin"]')).toBeDisabled()
  await expect(max.role.locator('option[value="guest"]')).toBeEnabled()
  const ali = row(adas, 'Ali Admin')
  await expect(ali.role).toHaveValue('admin')
  await expect(ali.role.locator('option[value="admin"]')).toBeEnabled()

  // Were the menu to offer admin anyway, nothing is sent, the page says so, and the menu goes back.
  const sent = changes(adas)
  await max.role.locator('option[value="admin"]').evaluate((o: HTMLOptionElement) => (o.disabled = false))
  await max.role.selectOption('admin')
  await expect(adas.locator('#toasts').getByRole('button', { name: 'You can view this, not change it.' })).toBeVisible()
  await expect(max.role).toHaveValue('member')
  expect(sent).toEqual([])

  await call(o, 'PATCH', `/workspaces/${o.ws}/members/${ada.id}`, { role: 'member' })
  await expect(adas.getByRole('heading', { name: '404 · Not found' })).toBeVisible()
  await expect(adas).toHaveTitle('Not found · Acme')
  await expect(membersLink(adas)).toHaveCount(0)
  await expect(sidebar(adas).getByText('Workspace', { exact: true })).toHaveCount(0)

  // Nobody else finds it by its address either.
  const max2 = await signedIn(browser, 'max.member@example.com')
  await max2.goto('/w/acme/members')
  await expect(max2.getByRole('heading', { name: '404 · Not found' })).toBeVisible()
  expect(problems).toEqual([])
})

test('offline, Members changes nothing and says why', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  await join(o, playwright, baseURL!, { name: 'Olga Offline', email: 'olga.offline@example.com' })
  const mine = await signedIn(browser, OWNER.email)
  await openMembers(mine)
  const olga = row(mine, 'Olga Offline')
  await mine.context().setOffline(true)
  await expect(connection(mine)).not.toContainText('Connected')
  for (const control of [olga.role, olga.reset, olga.deactivate]) {
    await expect(control).toBeDisabled()
    await expect(control).toHaveAttribute('title', OFFLINE)
  }
  await mine.context().setOffline(false)
  await expect(connection(mine)).toContainText('Connected')
  for (const control of [olga.role, olga.reset, olga.deactivate]) {
    await expect(control).toBeEnabled()
    await expect(control).not.toHaveAttribute('title')
  }
})

test('Copy works where the page can’t use the Clipboard API, as on a plain-http server', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  await join(o, playwright, baseURL!, { name: 'Hana Http', email: 'hana.http@example.com' })
  const context = await browser.newContext()
  await context.addInitScript(() => Object.defineProperty(Navigator.prototype, 'clipboard', { get: () => undefined }))
  const mine = await context.newPage()
  await mine.goto('/')
  await mine.getByLabel('Email').fill(OWNER.email)
  await mine.getByLabel('Password').fill(PASSWORD)
  await mine.getByRole('button', { name: 'Sign in' }).click()
  await expect(greeting(mine)).toBeVisible()
  const problems = await watch(mine)
  expect(await mine.evaluate(() => navigator.clipboard)).toBeUndefined()
  await openMembers(mine)

  await row(mine, 'Hana Http').reset.click()
  const dialog = mine.getByRole('dialog', { name: 'Reset link for Hana Http' })
  const made = (await dialog.locator('.box').textContent())!
  const copy = dialog.getByRole('button', { name: 'Copy' })
  await copy.click()
  await expect(mine.locator('#toasts').getByRole('button', { name: 'Copied.' })).toBeVisible()
  await expect(copy, 'the keyboard stays on Copy').toBeFocused()

  const reader = await browser.newContext()
  await reader.grantPermissions(['clipboard-read'], { origin: baseURL! })
  const page = await reader.newPage()
  await page.goto('/')
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(made)
  expect(problems).toEqual([])
})

test('each person shows on one line, their initials then their whole name, however little room the table has', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  await join(o, playwright, baseURL!, { name: 'Winifred Widecolumn', email: 'winifred.widecolumn@example.com' })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await openMembers(page)
  const people = page.getByRole('main').locator('tbody tr > td:first-child')
  await expect(people.getByText('Winifred Widecolumn', { exact: true })).toBeVisible()
  await onOneLine(people)
  // A narrow window leaves the table less room than its columns want, as a long list of projects does:
  // the projects wrap, not the names.
  await page.setViewportSize({ width: 800, height: 900 })
  await onOneLine(people)
  expect(problems).toEqual([])
})
