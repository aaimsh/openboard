// Two people's browsers stay in step with the server: what one changes shows in the other's at
// once, a project shows when access to it is given and goes when it is taken, and a browser that
// was offline catches up when it is back.
import { expect, test, type APIRequestContext, type Browser, type Page, type PlaywrightWorkerArgs } from '@playwright/test'
import { OWNER, PASSWORD } from './people.ts'

type Owner = { api: APIRequestContext; ws: string }

async function owner(playwright: PlaywrightWorkerArgs['playwright'], baseURL: string): Promise<Owner> {
  const anon = await playwright.request.newContext({ baseURL })
  const signed = await anon.post('/api/v1/auth/login', {
    data: { email: OWNER.email, password: PASSWORD, device: 'live check', cookie: false },
  })
  expect(signed.ok(), await signed.text()).toBe(true)
  const { token, workspaces } = (await signed.json()) as { token: string; workspaces: { id: string }[] }
  await anon.dispose()
  const api = await playwright.request.newContext({ baseURL, extraHTTPHeaders: { authorization: `Bearer ${token}` } })
  return { api, ws: workspaces[0]!.id }
}

async function call<T = { id: string }>(o: Owner, method: string, path: string, data?: object): Promise<T> {
  const response = await o.api.fetch(`/api/v1${path}`, { method, data })
  expect(response.ok(), `${method} ${path}: ${await response.text()}`).toBe(true)
  return (response.status() === 204 ? undefined : await response.json()) as T
}

/** A new member of the workspace, signed in in a browser of their own. */
async function member(o: Owner, browser: Browser, name: string, email: string) {
  const invite = await call<{ token: string }>(o, 'POST', `/workspaces/${o.ws}/invites`, { role: 'member', projects: [] })
  const accepted = await call<{ user: { id: string } }>(o, 'POST', `/invites/${invite.token}/accept`, {
    name,
    email,
    password: PASSWORD,
    device: 'live check',
    cookie: false,
  })
  const page = await signedIn(browser, email)
  return { id: accepted.user.id, page }
}

async function signedIn(browser: Browser, email: string): Promise<Page> {
  const page = await (await browser.newContext()).newPage()
  await page.goto('/')
  await page.getByLabel('Email').fill(email)
  await page.getByLabel('Password').fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await expect(page.getByText('Live', { exact: true })).toBeVisible()
  return page
}

const projectList = (page: Page) => page.getByRole('list', { name: 'Projects' })

test('what one person changes shows in another’s browser at once', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const mine = await signedIn(browser, OWNER.email)
  const lina = await member(o, browser, 'Lina Live', 'lina.live@example.com')

  const site = await call(o, 'POST', `/workspaces/${o.ws}/projects`, { name: 'Launch site' })
  for (const page of [mine, lina.page]) await expect(projectList(page).getByText('Launch site')).toBeVisible()
  await call(o, 'PATCH', `/projects/${site.id}`, { name: 'موقع الإطلاق' })
  for (const page of [mine, lina.page]) await expect(projectList(page).getByText('موقع الإطلاق')).toBeVisible()

  // A private project shows only once Lina is let in, and goes when they are taken out again.
  const secret = await call(o, 'POST', `/workspaces/${o.ws}/projects`, { name: 'Secret plans', visibility: 'private' })
  await expect(projectList(mine).getByText('Secret plans')).toBeVisible()
  await expect(projectList(lina.page).getByText('Secret plans')).toHaveCount(0)
  await call(o, 'PUT', `/projects/${secret.id}/members/${lina.id}`, { role: 'viewer' })
  await expect(projectList(lina.page).getByText('Secret plans')).toBeVisible()
  await call(o, 'DELETE', `/projects/${secret.id}/members/${lina.id}`)
  await expect(projectList(lina.page).getByText('Secret plans')).toHaveCount(0)
})

test('a browser that was offline catches up when it is back', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const nour = await member(o, browser, 'Nour Offline', 'nour.offline@example.com')
  const away = await call(o, 'POST', `/workspaces/${o.ws}/projects`, { name: 'While away' })
  await expect(projectList(nour.page).getByText('While away')).toBeVisible()

  await nour.page.context().setOffline(true)
  await expect(nour.page.getByText('Offline, trying again')).toBeVisible({ timeout: 45_000 })
  await call(o, 'PATCH', `/projects/${away.id}`, { name: 'Changed while away' })
  await nour.page.context().setOffline(false)
  await expect(nour.page.getByText('Live', { exact: true })).toBeVisible({ timeout: 15_000 })
  await expect(projectList(nour.page).getByText('Changed while away')).toBeVisible()
})
