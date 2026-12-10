import { expect, test, type Page } from '@playwright/test'
import type { TaskRecord } from '../../src/lib/types/TaskRecord.ts'
import { call, owner } from './owner.ts'
import { OWNER, PASSWORD, WORKSPACE } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { connection, greeting, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

async function signIn(page: Page, email = OWNER.email, password = PASSWORD) {
  await page.getByLabel('Email').fill(email)
  await page.getByLabel('Password').fill(password)
  await page.getByRole('button', { name: 'Sign in' }).click()
}

test('signs in with a cookie scripts can’t read, goes live, and signs out', async ({ page, context }) => {
  const problems = await watch(page)
  const first = await page.goto('/')
  expect(first?.headers()['content-security-policy']).toContain("script-src 'self'")
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  // The server is set up, so sign-in doesn't offer setup.
  await expect(page.getByRole('link', { name: 'I have an invite or reset link' })).toBeVisible()
  await expect(page.getByRole('link', { name: 'First-time setup' })).toHaveCount(0)

  await signIn(page)
  await expect(greeting(page)).toBeVisible()
  await expect(page).toHaveURL('/w/acme')
  await expect(page.getByText(OWNER.name)).toBeVisible()
  await expect(page.getByText(WORKSPACE)).toBeVisible()
  await expect(connection(page)).toContainText('Connected')

  const cookies = await context.cookies()
  const session = cookies.find((c) => c.name === 'ob_session')
  expect(session).toMatchObject({ httpOnly: true, sameSite: 'Strict', path: '/' })
  expect(await page.evaluate(() => document.cookie)).not.toContain('ob_session')

  // The browser keeps the sign-in: a reload, or the app in a new tab, is signed in.
  await page.reload()
  await expect(connection(page)).toContainText('Connected')
  const tab = await context.newPage()
  await tab.goto('/w/acme')
  await expect(greeting(tab)).toBeVisible()
  await tab.close()

  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(page).toHaveURL('/')
  await expect(page.getByRole('status')).toHaveCount(0)
  expect((await context.cookies()).find((c) => c.name === 'ob_session')).toBeUndefined()
  await page.reload()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect(problems).toEqual([])
})

test('signing out says nothing of an ended session, though the server ends the live connection first', async ({
  page,
}) => {
  // Notes whether the page ever showed a status line, however briefly.
  await page.addInitScript(() => {
    new MutationObserver(() => {
      if (document.querySelector('[role=status]')) Object.assign(window, { statusShown: true })
    }).observe(document, { childList: true, subtree: true })
  })
  const socket = page.waitForEvent('websocket')
  await page.goto('/')
  await signIn(page)
  await expect(connection(page)).toContainText('Connected')
  const live = await socket
  const closed = new Promise<void>((resolve) => live.on('close', () => resolve()))
  // The answer to signing out arrives after the server has closed the live connection.
  await page.route('**/api/v1/auth/logout', async (route) => {
    const response = await route.fetch()
    await closed
    await route.fulfill({ response })
  })
  await page.getByRole('button', { name: 'Sign out' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(page).toHaveURL('/')
  expect(await page.evaluate(() => (window as { statusShown?: boolean }).statusShown)).toBeUndefined()
})

test('a wrong password says so, and nothing is kept', async ({ page, context }) => {
  const problems = await watch(page)
  await page.goto('/')
  await signIn(page, OWNER.email, 'not the password')
  await expect(page.getByRole('alert')).toHaveText('The email or password is wrong.')
  expect(await context.cookies()).toEqual([])
  expect(problems).toEqual([])
})

test('a session that ends elsewhere sends the page back to sign-in, which says why', async ({
  page,
  context,
  request,
}) => {
  await page.goto('/')
  await signIn(page)
  await expect(connection(page)).toContainText('Connected')
  // Sign out with the same cookie from outside the page, as Account > Sessions elsewhere would.
  const cookie = (await context.cookies()).find((c) => c.name === 'ob_session')!
  const out = await request.post('/api/v1/auth/logout', { headers: { cookie: `ob_session=${cookie.value}` } })
  expect(out.status()).toBe(204)
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible({ timeout: 15_000 })
  await expect(page.getByRole('status')).toHaveText(
    'You were signed out: your session ended or your account was deactivated. Sign in again to continue.',
  )
  // Signing in again opens the workspace where it was, and the note goes.
  await expect(page).toHaveURL('/w/acme')
  await signIn(page)
  await expect(greeting(page)).toBeVisible()
  await expect(page).toHaveURL('/w/acme')
  await expect(page.getByRole('status')).toHaveCount(0)
})

test('the note on an ended session goes once another screen opens', async ({ page, context, request }) => {
  await page.goto('/')
  await signIn(page)
  await expect(connection(page)).toContainText('Connected')
  const cookie = (await context.cookies()).find((c) => c.name === 'ob_session')!
  await request.post('/api/v1/auth/logout', { headers: { cookie: `ob_session=${cookie.value}` } })
  await expect(page.getByRole('status')).toBeVisible({ timeout: 15_000 })
  await page.getByRole('link', { name: 'I have an invite or reset link' }).click()
  await page.getByRole('link', { name: 'Back to sign in' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(page.getByRole('status')).toHaveCount(0)
})

/** Holds the page's changes to a work item on their way to the server while `hold()` holds. */
async function held(page: Page, id: string) {
  let gate = Promise.resolve()
  let open = () => {}
  await page.route(`**/api/v1/tasks/${id}`, async (route) => {
    if (route.request().method() === 'PATCH') await gate
    await route.continue()
  })
  return {
    hold: () => (gate = new Promise<void>((go) => (open = go))),
    letGo: () => open(),
  }
}

/** Picks a priority in the work item's sheet, after a click: browsers ask before closing only
 * pages the person has used. */
async function pickPriority(page: Page, priority: string) {
  const sheet = page.getByRole('dialog')
  await sheet.getByRole('textbox', { name: 'Title', exact: true }).click()
  await sheet.getByRole('combobox', { name: 'Priority', exact: true }).selectOption({ label: priority })
}

/** The dialogs the page opens, each answered No. */
function dialogs(page: Page): string[] {
  const asked: string[] = []
  page.on('dialog', async (dialog) => {
    asked.push(dialog.type())
    await dialog.dismiss()
  })
  return asked
}

test('closing the tab asks first while a change is on its way to the server, and only then', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const wim = await join(o, playwright, baseURL!, { name: 'Wim Waitwell', email: 'wim.waitwell@example.com' })
  const p = await project(o, 'Leaving checks', 'LVCK')
  const item = await task(o, p, { title: 'Hold me', lane_id: (await lanes(o, p)).todo })
  const page = await signedIn(browser, wim.email)
  const problems = await watch(page)
  const changes = await held(page, item.id)
  changes.hold()
  await page.goto('/w/acme/p/LVCK?item=LVCK-1')
  await pickPriority(page, 'High')
  const asked = dialogs(page)
  await page.close({ runBeforeUnload: true })
  await expect.poll(() => asked).toEqual(['beforeunload'])
  expect(page.isClosed()).toBe(false)
  changes.letGo()
  await expect.poll(async () => (await call<TaskRecord>(o, 'GET', `/tasks/${item.id}`)).priority).toBe('high')

  // A page with nothing on its way closes without asking.
  const quiet = await signedIn(browser, wim.email)
  const none = dialogs(quiet)
  await quiet.getByRole('link', { name: 'Home', exact: true }).click()
  const closed = quiet.waitForEvent('close')
  await quiet.close({ runBeforeUnload: true })
  await closed
  expect(none).toEqual([])
  expect(problems).toEqual([])
})

test('signing out waits for the server to take the last change, and stays signed in when it doesn’t in time', async ({
  browser,
  playwright,
  baseURL,
  request,
}) => {
  test.slow()
  const o = await owner(playwright, baseURL!)
  const sia = await join(o, playwright, baseURL!, { name: 'Sia Stayput', email: 'sia.stayput@example.com' })
  const p = await project(o, 'Staying checks', 'STCK')
  const item = await task(o, p, { title: 'Wait for me', lane_id: (await lanes(o, p)).todo })
  const page = await signedIn(browser, sia.email)
  const problems = await watch(page)
  const changes = await held(page, item.id)
  const signOut = page.getByRole('button', { name: 'Sign out', exact: true })
  const notYet = "The server hasn't confirmed your last changes yet. Sign out once it has."
  const toast = page.locator('#toasts').getByRole('button', { name: notYet })
  const signInHeading = page.getByRole('heading', { name: 'Sign in' })

  // Signing out goes on once the server has answered.
  changes.hold()
  await page.goto('/w/acme/p/STCK?item=STCK-1')
  await pickPriority(page, 'High')
  await page.keyboard.press('Escape')
  await signOut.click()
  await page.waitForTimeout(1000)
  await expect(signOut).toBeVisible()
  await expect(signInHeading).toHaveCount(0)
  changes.letGo()
  await expect(signInHeading).toBeVisible()
  expect((await call<TaskRecord>(o, 'GET', `/tasks/${item.id}`)).priority).toBe('high')

  // An answer that doesn't come keeps the person signed in after a while, and says why.
  await signIn(page, sia.email)
  await expect(greeting(page)).toBeVisible()
  changes.hold()
  await page.goto('/w/acme/p/STCK?item=STCK-1')
  await pickPriority(page, 'Low')
  await page.keyboard.press('Escape')
  await signOut.click()
  await page.waitForTimeout(1000)
  await expect(toast).toHaveCount(0)
  await expect(toast).toBeVisible({ timeout: 15_000 })
  await expect(signInHeading).toHaveCount(0)
  await expect(connection(page)).toContainText('Connected')
  changes.letGo()
  await expect.poll(async () => (await call<TaskRecord>(o, 'GET', `/tasks/${item.id}`)).priority).toBe('low')
  // Still signed in as before: a session ended elsewhere sends the page back to sign-in, saying so.
  const cookie = (await page.context().cookies()).find((c) => c.name === 'ob_session')!
  const out = await request.post('/api/v1/auth/logout', { headers: { cookie: `ob_session=${cookie.value}` } })
  expect(out.status()).toBe(204)
  await expect(signInHeading).toBeVisible({ timeout: 15_000 })
  await expect(page.getByRole('status')).toHaveText(
    'You were signed out: your session ended or your account was deactivated. Sign in again to continue.',
  )
  expect(problems).toEqual([])
})
