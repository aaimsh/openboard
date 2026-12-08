import { expect, test, type Page } from '@playwright/test'
import { OWNER, PASSWORD, WORKSPACE } from './people.ts'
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
  await expect(page.getByRole('heading', { name: 'Signed in' })).toBeVisible()
  await expect(page).toHaveURL('/w/acme')
  await expect(page.getByText(OWNER.name)).toBeVisible()
  await expect(page.getByText(WORKSPACE)).toBeVisible()
  await expect(page.getByText('Live', { exact: true })).toBeVisible()

  const cookies = await context.cookies()
  const session = cookies.find((c) => c.name === 'ob_session')
  expect(session).toMatchObject({ httpOnly: true, sameSite: 'Strict', path: '/' })
  expect(await page.evaluate(() => document.cookie)).not.toContain('ob_session')

  // The browser keeps the sign-in: a reload, or the app in a new tab, is signed in.
  await page.reload()
  await expect(page.getByText('Live', { exact: true })).toBeVisible()
  const tab = await context.newPage()
  await tab.goto('/w/acme')
  await expect(tab.getByRole('heading', { name: 'Signed in' })).toBeVisible()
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
  await expect(page.getByText('Live', { exact: true })).toBeVisible()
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
  await expect(page.getByText('Live', { exact: true })).toBeVisible()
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
  await expect(page.getByRole('heading', { name: 'Signed in' })).toBeVisible()
  await expect(page).toHaveURL('/w/acme')
  await expect(page.getByRole('status')).toHaveCount(0)
})

test('the note on an ended session goes once another screen opens', async ({ page, context, request }) => {
  await page.goto('/')
  await signIn(page)
  await expect(page.getByText('Live', { exact: true })).toBeVisible()
  const cookie = (await context.cookies()).find((c) => c.name === 'ob_session')!
  await request.post('/api/v1/auth/logout', { headers: { cookie: `ob_session=${cookie.value}` } })
  await expect(page.getByRole('status')).toBeVisible({ timeout: 15_000 })
  await page.getByRole('link', { name: 'I have an invite or reset link' }).click()
  await page.getByRole('link', { name: 'Back to sign in' }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await expect(page.getByRole('status')).toHaveCount(0)
})
