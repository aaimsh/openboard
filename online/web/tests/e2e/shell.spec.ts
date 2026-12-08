// The shell around every screen of a workspace: the sidebar and its addresses, Home, Assigned to
// me, Pinned, Not found, the line that says the page is offline, and the fonts.
import { expect, test, type Page } from '@playwright/test'
import { shortDate } from '../../src/lib/shell.ts'
import { addDays, localDate } from '../../src/lib/state/time.ts'
import type { ProjectBundle } from '../../src/lib/types/ProjectBundle.ts'
import type { TaskStatus } from '../../src/lib/types/TaskStatus.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { connection, greeting, join, signIn, signedIn } from './team.ts'
import { watch } from './watch.ts'

type Made = { id: string; key: string }

async function project(o: Owner, name: string, key: string, visibility = 'open'): Promise<Made> {
  return call<Made>(o, 'POST', `/workspaces/${o.ws}/projects`, { name, key, visibility })
}

/** A project's lane of each status. */
async function lanes(o: Owner, p: Made): Promise<Record<TaskStatus, string>> {
  const bundle = await call<ProjectBundle>(o, 'GET', `/projects/${p.id}/snapshot`)
  return Object.fromEntries(bundle.lanes.map((l) => [l.status, l.id])) as Record<TaskStatus, string>
}

async function task(o: Owner, p: Made, body: object): Promise<{ id: string }> {
  return call(o, 'POST', `/projects/${p.id}/tasks`, body)
}

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })

/** Marks the page, to see later that the app never loaded it again. */
async function mark(page: Page) {
  await page.evaluate(() => Object.assign(window, { stillHere: true }))
}

async function stillHere(page: Page) {
  expect(await page.evaluate(() => (window as { stillHere?: boolean }).stillHere)).toBe(true)
}

test('the sidebar goes where it says, and the address, the tab’s title and back follow', async ({
  page,
  playwright,
  baseURL,
}) => {
  const problems = await watch(page)
  const o = await owner(playwright, baseURL!)
  await project(o, 'Sidebar trip', 'TRIP')
  await page.goto('/')
  await signIn(page, OWNER.email)
  await expect(page).toHaveURL('/w/acme')
  await expect(page).toHaveTitle('Home · Acme')
  await mark(page)
  const side = sidebar(page)
  await expect(side.getByRole('link', { name: 'Home', exact: true })).toHaveAttribute('aria-current', 'page')

  await side.getByRole('link', { name: /^Assigned to me/ }).click()
  await expect(page).toHaveURL('/w/acme/assigned')
  await expect(page.getByRole('heading', { name: 'Assigned to me' })).toBeVisible()
  await expect(page.getByText('Open work in projects you can see.')).toBeVisible()
  await expect(page).toHaveTitle('Assigned to me · Acme')
  await expect(side.getByRole('link', { name: 'Home', exact: true })).not.toHaveAttribute('aria-current')

  await side.getByRole('link', { name: /^Pinned/ }).click()
  await expect(page).toHaveURL('/w/acme/pinned')
  await expect(page.getByText('Pins are yours alone. Anyone who can view a project can pin from it.')).toBeVisible()
  await expect(page).toHaveTitle('Pinned · Acme')

  await side.getByRole('link', { name: 'Sidebar trip' }).click()
  await expect(page).toHaveURL('/w/acme/p/TRIP')
  await expect(page.getByRole('heading', { level: 1, name: 'Sidebar trip' })).toBeVisible()
  await expect(side.getByRole('link', { name: 'Sidebar trip' })).toHaveAttribute('aria-current', 'page')
  await expect(page).toHaveTitle('Sidebar trip · Acme')
  const tabs = page.getByRole('navigation', { name: 'Project' })
  await expect(tabs.getByRole('link', { name: 'Board' })).toHaveAttribute('aria-current', 'page')
  await tabs.getByRole('link', { name: 'Archive' }).click()
  await expect(page).toHaveURL('/w/acme/p/TRIP/archive')
  await expect(page).toHaveTitle('Archive · Sidebar trip · Acme')
  await tabs.getByRole('link', { name: 'Labels and modules' }).click()
  await expect(page).toHaveTitle('Labels and modules · Sidebar trip · Acme')

  await page.goBack()
  await expect(page).toHaveURL('/w/acme/p/TRIP/archive')
  await page.goBack()
  await page.goBack()
  await expect(page).toHaveURL('/w/acme/pinned')
  await expect(page.getByRole('heading', { name: 'Pinned' })).toBeVisible()
  await page.goForward()
  await expect(side.getByRole('link', { name: 'Sidebar trip' })).toHaveAttribute('aria-current', 'page')
  await side.getByRole('link', { name: 'Home', exact: true }).click()
  await expect(page).toHaveURL('/w/acme')
  await expect(greeting(page)).toHaveText(/, Maya$/)
  await stillHere(page)

  // A key in small letters finds the project too.
  await page.goto('/w/acme/p/trip')
  await expect(page.getByRole('heading', { level: 1, name: 'Sidebar trip' })).toBeVisible()
  expect(problems).toEqual([])
})

test('Home shows the person’s work, what is overdue and due this week, and each project’s progress', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const hana = await join(o, playwright, baseURL!, { name: 'Hana Home', email: 'hana.home@example.com' })
  const p = await project(o, 'Home check', 'HOMEC')
  const lane = await lanes(o, p)
  const today = localDate()
  const [late, soon] = [addDays(today, -2), addDays(today, 3)]
  await task(o, p, { title: 'Late invoice', assignee_id: hana.id, due_date: late, lane_id: lane.todo })
  await task(o, p, { title: 'Soon brochure', assignee_id: hana.id, due_date: soon, lane_id: lane.todo })
  await task(o, p, { title: 'Busy banner', lane_id: lane.doing })
  await task(o, p, { title: 'Done deal', lane_id: lane.done })
  await task(o, p, { title: 'Far fair', due_date: addDays(today, 8), lane_id: lane.todo })

  const page = await signedIn(browser, hana.email)
  const problems = await watch(page)
  await expect(greeting(page)).toHaveText(/, Hana$/)
  await expect(page.getByText(new RegExp(`^${weekday(today)}, `))).toBeVisible()
  const card = (name: string) => page.getByRole('region', { name })
  await expect(card('Assigned to me').getByRole('link')).toHaveText([/HOMEC-1\s*Late invoice/, /Soon brochure/])
  await expect(card('Assigned to me').getByRole('heading')).toContainText('2')
  const overdue = card('Overdue').getByRole('link', { name: /Late invoice/ })
  await expect(overdue.getByText(shortDate(late))).toHaveClass(/late/)
  await expect(card('Overdue').getByRole('link', { name: /Soon brochure/ })).toHaveCount(0)
  await expect(card('Due this week').getByRole('link', { name: /Soon brochure/ })).toBeVisible()
  await expect(card('Due this week').getByText(shortDate(soon))).not.toHaveClass(/late/)
  await expect(card('Due this week').getByRole('link', { name: /Far fair/ }), 'eight days is next week').toHaveCount(0)
  await expect(card('In progress').getByRole('link', { name: /Busy banner/ })).toBeVisible()

  // Four of five not done: 20% done, and the person can edit the open project.
  const progress = page.getByRole('main').getByRole('link', { name: /Home check/ })
  await expect(progress).toContainText('4 open')
  await expect(progress).toContainText('20%')
  await expect(progress.locator('.role')).toHaveText('edit')
  await progress.click()
  await expect(page).toHaveURL('/w/acme/p/HOMEC')

  // A row leads to its project.
  await sidebar(page).getByRole('link', { name: 'Home', exact: true }).click()
  await card('Overdue').getByRole('link', { name: /Late invoice/ }).click()
  await expect(page).toHaveURL('/w/acme/p/HOMEC')

  // What someone else changes shows at once: the item is done, so it is no one's open work.
  await sidebar(page).getByRole('link', { name: /^Assigned to me/ }).click()
  await expect(page.getByRole('main').getByRole('link')).toHaveText([/Late invoice/, /Soon brochure/])
  await expect(sidebar(page).getByRole('link', { name: /^Assigned to me/ })).toHaveText(/2$/)
  const items = await call<{ id: string; title: string }[]>(o, 'GET', `/projects/${p.id}/tasks`)
  await call(o, 'POST', `/tasks/${items.find((t) => t.title === 'Late invoice')!.id}/status`, { status: 'done' })
  await expect(page.getByRole('main').getByRole('link')).toHaveText([/Soon brochure/])
  await expect(sidebar(page).getByRole('link', { name: /^Assigned to me/ })).toHaveText(/1$/)
  expect(problems).toEqual([])
})

test('a guest sees only the projects they were added to, and is told so', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const room = await project(o, 'Guest room', 'GROOM')
  await project(o, 'Open hall', 'HALL')
  await project(o, 'Locked vault', 'VAULT', 'private')
  const gus = await join(o, playwright, baseURL!, {
    name: 'Gus Guest',
    email: 'gus.guest@example.com',
    role: 'guest',
    projects: [{ project_id: room.id, role: 'viewer' }],
  })
  const page = await signedIn(browser, gus.email)
  const problems = await watch(page)
  await expect(page.getByText('You are a guest: you see only the projects you were added to.')).toBeVisible()
  await expect(connection(page)).toHaveText(/Connected · guest/)
  const projects = sidebar(page).getByRole('list', { name: 'Projects' })
  await expect(projects.getByRole('link')).toHaveCount(1)
  await expect(projects.getByRole('link', { name: 'Guest room' })).toBeVisible()
  await projects.getByRole('link', { name: 'Guest room' }).click()
  await expect(page.getByText('You can view')).toBeVisible()

  // Projects they can't see answer as if they didn't exist, and so does any other address.
  for (const address of ['/w/acme/p/VAULT', '/w/acme/p/HALL', '/w/acme/p/NOPE', '/w/acme/nope']) {
    await page.goto(address)
    await expect(page.getByRole('heading', { name: '404 · Not found' }), address).toBeVisible()
    await expect(page).toHaveTitle('Not found · Acme')
  }
  await expect(page.getByText("This doesn't exist, or you don't have access.")).toBeVisible()
  await page.getByRole('link', { name: 'Go to Home' }).click()
  await expect(page).toHaveURL('/w/acme')
  await expect(greeting(page)).toHaveText(/, Gus$/)
  expect(problems).toEqual([])
})

test('Pinned lists the person’s own pins, and a module’s pin leads to its project’s modules', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const pia = await join(o, playwright, baseURL!, { name: 'Pia Pins', email: 'pia.pins@example.com' })
  const p = await project(o, 'Pin board', 'PINB')
  const poster = await task(o, p, { title: 'Pinned poster' })
  const other = await task(o, p, { title: 'Owner’s own pin' })
  const kit = await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'Launch kit' })
  await call(pia, 'POST', `/workspaces/${o.ws}/pins`, { kind: 'task', item_id: poster.id })
  const pin = await call(pia, 'POST', `/workspaces/${o.ws}/pins`, { kind: 'module', item_id: kit.id })
  await call(o, 'POST', `/workspaces/${o.ws}/pins`, { kind: 'task', item_id: other.id })

  const page = await signedIn(browser, pia.email)
  const problems = await watch(page)
  const pinned = sidebar(page).getByRole('link', { name: /^Pinned/ })
  await expect(pinned).toHaveText(/2$/)
  await pinned.click()
  const rows = page.getByRole('main').getByRole('link')
  await expect(rows).toHaveText([/PINB-1\s*Pinned poster/, /Module: Launch kit/])
  await rows.filter({ hasText: 'Module: Launch kit' }).click()
  await expect(page).toHaveURL('/w/acme/p/PINB/labels')
  await expect(page.getByRole('navigation', { name: 'Project' }).getByRole('link', { name: 'Labels and modules' }))
    .toHaveAttribute('aria-current', 'page')

  // Unpinned elsewhere, it goes here too.
  await page.goBack()
  await call(pia, 'DELETE', `/pins/${pin.id}`)
  await expect(rows).toHaveText([/Pinned poster/])
  await expect(pinned).toHaveText(/1$/)
  expect(problems).toEqual([])
})

test('offline, the page says what it shows is old and when it tries again, and is live again after', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const otto = await join(o, playwright, baseURL!, { name: 'Otto Offline', email: 'otto.offline@example.com' })
  const page = await signedIn(browser, otto.email)
  const problems = await watch(page)
  const old = 'Showing what you saw last; nothing can be changed until the connection is back.'
  const banner = page.getByText(new RegExp(`^(Disconnected\\. ${old} Retrying in \\d+ s\\.|Reconnecting… ${old})$`))
  await expect(banner).toHaveCount(0)

  await page.context().setOffline(true)
  await expect(page.getByText(new RegExp(`^Disconnected\\. ${old} Retrying in \\d+ s\\.$`))).toBeVisible()
  await expect(connection(page)).toHaveText(/(Offline|Connecting) · member/)
  await expect(greeting(page), 'what was shown stays').toBeVisible()
  await page.context().setOffline(false)
  await expect(connection(page)).toHaveText(/Connected · member/)
  await expect(banner).toHaveCount(0)
  expect(problems).toEqual([])
})

test('the fonts come from the server itself: IBM Plex Sans Arabic for Latin and Arabic text', async ({
  page,
  browserName,
  playwright,
  baseURL,
}) => {
  test.skip(browserName !== 'chromium', 'asks Chromium which fonts it drew with')
  const o = await owner(playwright, baseURL!)
  await project(o, 'خطة الإطلاق', 'ARAB')
  const fonts: string[] = []
  page.on('response', (r) => {
    if (r.request().resourceType() === 'font') fonts.push(`${new URL(r.url()).origin} ${r.headers()['content-type']}`)
  })
  await page.goto('/')
  await signIn(page, OWNER.email)
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('DOM.enable')
  await cdp.send('CSS.enable')
  const { root } = await cdp.send('DOM.getDocument', { depth: -1 })
  for (const selector of ['main h1', '.nav a[href="/w/acme/p/ARAB"] .t']) {
    await expect(page.locator(selector)).toBeVisible()
    const { nodeId } = await cdp.send('DOM.querySelector', { nodeId: root.nodeId, selector })
    const used = await cdp.send('CSS.getPlatformFontsForNode', { nodeId })
    expect(used.fonts.map((f) => [f.familyName, f.isCustomFont]), selector).toEqual([['IBM Plex Sans Arabic', true]])
  }
  expect(fonts.length).toBeGreaterThan(0)
  expect(new Set(fonts)).toEqual(new Set([`${baseURL} font/woff2`]))
})

/** The day of the week of a `YYYY-MM-DD` date. */
function weekday(date: string): string {
  return new Date(`${date}T12:00:00Z`).toLocaleDateString('en-US', { weekday: 'long', timeZone: 'UTC' })
}
