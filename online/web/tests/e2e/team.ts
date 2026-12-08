// What the tests make through the API besides the owner: people who joined by invite, each with
// a sign-in of their own for the API, and signing them in in a browser.
import { expect, type Browser, type Page, type PlaywrightWorkerArgs } from '@playwright/test'
import { call, type Owner } from './owner.ts'
import { PASSWORD } from './people.ts'

/** Someone who joined the workspace; `call(person, …)` acts as them. */
export type Person = Owner & { id: string; name: string; email: string }

export async function join(
  o: Owner,
  playwright: PlaywrightWorkerArgs['playwright'],
  baseURL: string,
  { name, email, role = 'member', projects = [] }: Join,
): Promise<Person> {
  const invite = await call<{ token: string }>(o, 'POST', `/workspaces/${o.ws}/invites`, { role, projects })
  const joined = await call<{ token: string; user: { id: string } }>(o, 'POST', `/invites/${invite.token}/accept`, {
    name,
    email,
    password: PASSWORD,
    device: 'browser tests',
    cookie: false,
  })
  const api = await playwright.request.newContext({
    baseURL,
    extraHTTPHeaders: { authorization: `Bearer ${joined.token}` },
  })
  return { api, ws: o.ws, id: joined.user.id, name, email }
}

export interface Join {
  name: string
  email: string
  role?: 'admin' | 'member' | 'guest'
  projects?: { project_id: string; role: 'manager' | 'editor' | 'viewer' }[]
}

/** Home's greeting, which shows once the workspace is loaded. */
export function greeting(page: Page) {
  return page.getByRole('heading', { level: 1, name: /^Good (morning|afternoon|evening), / })
}

/** The connection, next to the person's name at the bottom of the sidebar. */
export function connection(page: Page) {
  return page.getByRole('navigation', { name: 'Workspace' }).locator('.me small')
}

/** Signs in on the sign-in screen, and waits for Home. */
export async function signIn(page: Page, email: string, password = PASSWORD) {
  await page.getByLabel('Email').fill(email)
  await page.getByLabel('Password').fill(password)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await expect(greeting(page)).toBeVisible()
}

/** A browser of the person's own, signed in and live on Home. */
export async function signedIn(browser: Browser, email: string): Promise<Page> {
  const page = await (await browser.newContext()).newPage()
  await page.goto('/')
  await signIn(page, email)
  await expect(connection(page)).toContainText('Connected')
  return page
}
