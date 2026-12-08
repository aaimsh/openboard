import { expect, test, type Page } from '@playwright/test'
import { OWNER, PASSWORD, WORKSPACE } from './people.ts'

/** The browser's own note on an answer of 401, which is how the server says nobody is signed in. */
const NOT_SIGNED_IN = /Failed to load resource: the server responded with a status of 401/

/** Records what the page's Content-Security-Policy blocks and what goes to the console as errors. */
async function watch(page: Page) {
  const problems: string[] = []
  page.on('console', (message) => {
    if (message.type() === 'error' && !NOT_SIGNED_IN.test(message.text())) problems.push(`console: ${message.text()}`)
  })
  page.on('pageerror', (error) => problems.push(`error: ${error.message}`))
  await page.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (event) => {
      console.error(`CSP blocked ${event.blockedURI || 'inline'} (${event.violatedDirective})`)
    })
  })
  return problems
}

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

  await signIn(page)
  await expect(page.getByRole('heading', { name: 'Signed in' })).toBeVisible()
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
  expect((await context.cookies()).find((c) => c.name === 'ob_session')).toBeUndefined()
  await page.reload()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect(problems).toEqual([])
})

test('a wrong password says so, and nothing is kept', async ({ page, context }) => {
  const problems = await watch(page)
  await page.goto('/')
  await signIn(page, OWNER.email, 'not the password')
  await expect(page.getByRole('alert')).toHaveText('The email or password is wrong.')
  expect(await context.cookies()).toEqual([])
  expect(problems).toEqual([])
})

test('a session that ends elsewhere sends the page back to sign-in', async ({ page, context, request }) => {
  await page.goto('/')
  await signIn(page)
  await expect(page.getByText('Live', { exact: true })).toBeVisible()
  // Sign out with the same cookie from outside the page, as Account > Sessions elsewhere would.
  const cookie = (await context.cookies()).find((c) => c.name === 'ob_session')!
  const out = await request.post('/api/v1/auth/logout', { headers: { cookie: `ob_session=${cookie.value}` } })
  expect(out.status()).toBe(204)
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible({ timeout: 15_000 })
})
