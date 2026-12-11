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

test('signing out shows “Saving…” until the server has the last change, and asks once it can’t have it', async ({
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
  // The change let go after Sign Out Anyway reaches a server that has ended the sign-in (401); the
  // server's refusal is the test's (403).
  const problems = await watch(page, [401, 403])
  const changes = await held(page, item.id)
  const signOut = page.getByRole('button', { name: 'Sign out', exact: true })
  const signInHeading = page.getByRole('heading', { name: 'Sign in' })
  const saving = page.getByRole('dialog', { name: 'Saving…' })
  const asked = page.getByRole('dialog', { name: 'Sign out anyway?' })
  const priority = async () => (await call<TaskRecord>(o, 'GET', `/tasks/${item.id}`)).priority

  // Signing out goes on once the server has answered.
  changes.hold()
  await page.goto('/w/acme/p/STCK?item=STCK-1')
  await pickPriority(page, 'High')
  await page.keyboard.press('Escape')
  await signOut.click()
  await expect(saving).toHaveText(
    /Your last changes are on their way to the server\. You are signed out once they arrive\.\s*Cancel\s*$/,
  )
  await page.waitForTimeout(1000)
  await expect(signInHeading).toHaveCount(0)
  changes.letGo()
  await expect(signInHeading).toBeVisible()
  expect(await priority()).toBe('high')

  // Cancel stays; ten seconds without an answer, and it asks. Sign Out Anyway signs out, and the
  // change is lost.
  await signIn(page, sia.email)
  await expect(greeting(page)).toBeVisible()
  changes.hold()
  await page.goto('/w/acme/p/STCK?item=STCK-1')
  await pickPriority(page, 'Low')
  await page.keyboard.press('Escape')
  await signOut.click()
  await saving.getByRole('button', { name: 'Cancel' }).click()
  await expect(saving).toHaveCount(0)
  await expect(signOut, 'the keyboard back where it was').toBeFocused()
  await signOut.click()
  await expect(saving).toBeVisible()
  await page.waitForTimeout(8000)
  await expect(asked).toHaveCount(0)
  await expect(asked).toBeVisible({ timeout: 5000 })
  await expect(asked).toContainText(
    "The server hasn't confirmed your last changes in 10 seconds. Sign out now, and they may be lost.",
  )
  await expect(asked.locator('.sf button'), 'along the bottom').toHaveText(['Stay', 'Sign Out Anyway'])
  await expect(connection(page)).toContainText('Connected')
  await asked.getByRole('button', { name: 'Sign Out Anyway' }).click()
  await expect(signInHeading).toBeVisible()
  const late = page.waitForResponse(
    (r) => r.url().endsWith(`/api/v1/tasks/${item.id}`) && r.request().method() === 'PATCH',
  )
  changes.letGo()
  expect((await late).status(), 'it came after the sign-in had ended').toBe(401)
  expect(await priority(), 'lost, as it said').toBe('high')

  // A change the server refuses meanwhile: the question says so, and Stay stays.
  await signIn(page, sia.email)
  await expect(greeting(page)).toBeVisible()
  await page.unroute(`**/api/v1/tasks/${item.id}`)
  let refuse = () => {}
  const refusing = new Promise<void>((go) => (refuse = go))
  await page.route(`**/api/v1/tasks/${item.id}`, async (route) => {
    if (route.request().method() !== 'PATCH') return route.continue()
    await refusing
    await route.fulfill({
      status: 403,
      json: { error: { code: 'forbidden', message: 'You can view this project but not change it.' } },
    })
  })
  await page.goto('/w/acme/p/STCK?item=STCK-1')
  await pickPriority(page, 'Urgent')
  await page.keyboard.press('Escape')
  await signOut.click()
  await expect(saving).toBeVisible()
  refuse()
  await expect(asked).toContainText("A change wasn't saved: You can view this project but not change it.")
  await expect(page.locator('#toasts'), 'said once, in the question').not.toContainText('You can view this project')
  await asked.getByRole('button', { name: 'Stay' }).click()
  await expect(asked).toHaveCount(0)
  await expect(signOut).toBeFocused()
  await expect(signInHeading).toHaveCount(0)
  expect(await priority()).toBe('high')
  // Nothing on its way now: signing out goes at once.
  await signOut.click()
  await expect(signInHeading).toBeVisible()
  await expect(saving).toHaveCount(0)

  // Offline, signing out waits for the connection: only the server can end the sign-in.
  await page.unroute(`**/api/v1/tasks/${item.id}`)
  await signIn(page, sia.email)
  await expect(connection(page)).toContainText('Connected')
  const cookie = (await page.context().cookies()).find((c) => c.name === 'ob_session')!
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  const waiting = page.getByRole('dialog', { name: 'Waiting for the connection' })
  await signOut.click()
  await expect(waiting).toHaveText(
    /You're offline, and signing out needs the server\. You are signed out once the connection is back\.\s*Cancel\s*$/,
  )
  await waiting.getByRole('button', { name: 'Cancel' }).click()
  await expect(waiting).toHaveCount(0)
  await signOut.click()
  await expect(waiting).toBeVisible()
  await page.context().setOffline(false)
  await expect(signInHeading).toBeVisible({ timeout: 15_000 })
  // Signed out for good: the server ended the sign-in.
  const me = await request.get('/api/v1/me', { headers: { cookie: `ob_session=${cookie.value}` } })
  expect(me.status()).toBe(401)

  // The server can't be told this moment: signing out waits for the connection, then goes.
  await signIn(page, sia.email)
  await expect(connection(page)).toContainText('Connected')
  let logouts = 0
  await page.route('**/api/v1/auth/logout', (route) =>
    ++logouts === 1 ? route.abort('internetdisconnected') : route.continue(),
  )
  await signOut.click()
  await expect(waiting).toBeVisible()
  await expect(signInHeading).toBeVisible({ timeout: 15_000 })
  expect(logouts, 'tried again once the connection was back').toBe(2)
  await page.unroute('**/api/v1/auth/logout')

  // Offline with a change on its way, it waits; once the change can't be sent, it asks, and Sign
  // Out Anyway still waits for the connection.
  await signIn(page, sia.email)
  await expect(greeting(page)).toBeVisible()
  const last = await held(page, item.id)
  last.hold()
  await page.goto('/w/acme/p/STCK?item=STCK-1')
  await pickPriority(page, 'Medium')
  await page.keyboard.press('Escape')
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await signOut.click()
  await expect(waiting).toContainText(
    "You're offline, so your last changes haven't reached the server, and signing out needs the server too. " +
      'You are signed out once the connection is back and they arrive.',
  )
  last.letGo()
  await expect(asked).toContainText("A change wasn't saved: The server could not be reached; the change was not saved.")
  await asked.getByRole('button', { name: 'Sign Out Anyway' }).click()
  await expect(waiting).toHaveText(
    /You're offline, and signing out needs the server\. You are signed out once the connection is back\.\s*Cancel\s*$/,
  )
  await page.context().setOffline(false)
  await expect(signInHeading).toBeVisible({ timeout: 15_000 })
  expect(await priority(), 'it never reached the server').toBe('high')
  expect(problems).toEqual([])
})
