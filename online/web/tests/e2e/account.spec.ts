// Account (M3): the person's name, password and sessions. A new name shows everywhere at once; a
// new password signs out the person's other sessions; a session ended here is signed out. And its
// API tokens (M7): a token made here works through the API as its person until it is revoked here.
import { expect, test, type Page } from '@playwright/test'
import { deviceName } from '../../src/lib/device.ts'
import { readyNote, REVOKE_NOTE, TOKEN_REVOKED, tokenDate, TOKENS_NOTE, WHERE_OB } from '../../src/lib/tokens.ts'
import type { ApiTokenRecord } from '../../src/lib/types/ApiTokenRecord.ts'
import type { MadeApiToken } from '../../src/lib/types/MadeApiToken.ts'
import { call, owner } from './owner.ts'
import { OWNER, PASSWORD } from './people.ts'
import { lanes, project } from './projects.ts'
import { connection, join, signedIn, signIn } from './team.ts'
import { watch } from './watch.ts'

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'
const CHANGED = 'Password changed. Your other sessions are signed out.'
const ENDED = 'Session revoked. That computer is signed out at its next request.'
const NEW_PASSWORD = 'a brand new password'
const NOTE =
  'Changing your password signs out your other sessions. API tokens keep working until they expire or you revoke ' +
  'them below.'

const side = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const toast = (page: Page, text: string) => page.locator('#toasts').getByRole('button', { name: text })

/** The screen's parts. */
function account(page: Page) {
  const sessions = page.getByRole('table', { name: 'Sessions' })
  return {
    header: page.locator('.account > .row').first(),
    name: page.getByLabel('Name', { exact: true }),
    save: page.getByRole('button', { name: 'Save', exact: true }),
    current: page.getByLabel('Current password'),
    next: page.getByLabel('New password'),
    change: page.getByRole('button', { name: /^(Change password|Changing…)$/ }),
    alerts: page.getByRole('main').getByRole('alert'),
    sessions,
    rows: sessions.getByRole('row'),
    signOuts: sessions.getByRole('button', { name: /^Sign out / }),
  }
}

async function openAccount(page: Page) {
  await side(page).getByRole('link', { name: 'Account' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Account' })).toBeVisible()
  await expect(page).toHaveTitle('Account · Acme')
  await expect(side(page).getByRole('link', { name: 'Account' })).toHaveAttribute('aria-current', 'page')
}

/** Whether the server takes this password for this email. */
async function signsIn(page: Page, email: string, password: string) {
  const response = await page.request.post('/api/v1/auth/login', {
    data: { email, password, device: 'browser tests', cookie: false },
  })
  return response.ok()
}

test('a new name shows everywhere at once; an empty one is refused', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const pia = await join(o, playwright, baseURL!, { name: 'Pia Name', email: 'pia.name@example.com' })
  const pias = await signedIn(browser, pia.email)
  const problems = await watch(pias)
  const mine = await signedIn(browser, OWNER.email)
  await side(mine).getByRole('link', { name: /^Members/ }).click()
  await openAccount(pias)
  const a = account(pias)
  await expect(a.header).toContainText('Pia Name')
  await expect(a.header).toContainText('pia.name@example.com · member')
  await expect(a.name).toHaveValue('Pia Name')

  await a.name.fill('   ')
  await a.save.click()
  await expect(a.alerts).toHaveText(['Name cannot be empty.'])
  await expect(a.header.locator('b'), 'the name as it is').toHaveText('Pia Name')
  await a.name.fill('Pia')
  await expect(a.alerts, 'typing clears it').toHaveCount(0)

  await a.name.fill('  Pia Renamed  ')
  await a.name.press('Enter')
  await expect(a.header.locator('b')).toHaveText('Pia Renamed')
  await expect(a.name, 'the name as saved').toHaveValue('Pia Renamed')
  await expect(side(pias).locator('.me bdi')).toHaveText('Pia Renamed')
  await expect(mine.getByRole('row').filter({ hasText: 'pia.name@example.com' })).toContainText('Pia Renamed')
  await expect.poll(async () => (await call<{ user: { name: string } }>(pia, 'GET', '/me')).user.name).toBe(
    'Pia Renamed',
  )
  expect(problems).toEqual([])
})

test('a new password signs out the other sessions; a wrong one is refused', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  // Joining signed Pat in for the API too: that is a session as well, "browser tests".
  const pat = await join(o, playwright, baseURL!, { name: 'Pat Password', email: 'pat.password@example.com' })
  const here = await signedIn(browser, pat.email)
  // 422 is how the server refuses a wrong current password.
  const problems = await watch(here, [401, 422])
  const there = await signedIn(browser, pat.email)
  await openAccount(here)
  const a = account(here)
  await expect(here.getByText(NOTE)).toBeVisible()
  const device = deviceName(await here.evaluate(() => navigator.userAgent))
  await expect(a.rows).toHaveCount(3)
  // Newest first: the other browser, this one, then the API's.
  await expect(a.rows.nth(0).getByRole('cell')).toHaveText([device, /^(just now|1m ago)$/, 'Sign out'])
  await expect(a.rows.nth(1).getByRole('cell')).toHaveText([device, 'now', 'This browser'])
  await expect(a.rows.nth(2).getByRole('cell').first()).toHaveText('browser tests')
  await expect(a.signOuts).toHaveCount(2)

  // Checked before it is sent, and then refused by the server, which says why.
  await a.change.click()
  await expect(a.alerts).toHaveText(['Type your current password.'])
  await a.current.fill('not the password')
  await expect(a.alerts).toHaveCount(0)
  await a.next.fill('too short')
  await a.next.press('Enter')
  await expect(a.alerts).toHaveText(['Use at least 10 characters.'])
  await expect(a.next).toBeFocused()
  await a.next.fill(NEW_PASSWORD)
  await a.change.click()
  await expect(a.alerts).toHaveText(['The current password is wrong.'])
  await expect(a.change, 'back on the button once the answer came').toBeFocused()
  await expect(connection(there)).toContainText('Connected')
  expect(await signsIn(here, pat.email, PASSWORD)).toBe(true)

  await a.current.fill(PASSWORD)
  await a.change.click()
  await expect(toast(here, CHANGED)).toBeVisible()
  await expect(a.current).toHaveValue('')
  await expect(a.next).toHaveValue('')
  await expect(a.change).toBeFocused()
  // The other browser is signed out at once, and so is the API's session; the list is read again.
  await expect(there.getByRole('button', { name: 'Sign in' })).toBeVisible()
  await expect(a.rows).toHaveCount(1)
  await expect(a.rows.getByRole('cell')).toHaveText([device, 'now', 'This browser'])
  const api = await pat.api.get('/api/v1/me')
  expect(api.status()).toBe(401)
  expect(await signsIn(here, pat.email, PASSWORD)).toBe(false)
  await signIn(there, pat.email, NEW_PASSWORD)
  await expect(connection(here)).toContainText('Connected')
  expect(problems).toEqual([])
})

test('a session ended here is signed out', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const sam = await join(o, playwright, baseURL!, { name: 'Sam Sessions', email: 'sam.sessions@example.com' })
  const here = await signedIn(browser, sam.email)
  const problems = await watch(here)
  const there = await signedIn(browser, sam.email)
  await openAccount(here)
  const a = account(here)
  await expect(a.signOuts).toHaveCount(2)
  const device = deviceName(await here.evaluate(() => navigator.userAgent))

  // The other browser, newest, is first: the keyboard goes on to the next Sign out.
  await a.signOuts.first().click()
  await expect(toast(here, ENDED)).toBeVisible()
  await expect(there.getByRole('button', { name: 'Sign in' })).toBeVisible()
  await expect(a.rows).toHaveCount(2)
  await expect(a.rows.nth(0).getByRole('cell')).toHaveText([device, 'now', 'This browser'])
  await expect(a.signOuts).toHaveCount(1)
  await expect(a.signOuts).toBeFocused()
  await expect(a.signOuts).toHaveAccessibleName(/^Sign out browser tests, last used /)

  // The last one: the keyboard goes to the Sessions heading.
  await a.signOuts.click()
  await expect(a.rows).toHaveCount(1)
  await expect(here.getByRole('heading', { name: 'Sessions' })).toBeFocused()
  expect((await sam.api.get('/api/v1/me')).status()).toBe(401)
  await expect(connection(here)).toContainText('Connected')
  expect(problems).toEqual([])
})

test('offline, nothing is sent and the buttons say why; a list that didn’t come can be read again', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const ola = await join(o, playwright, baseURL!, { name: 'Ola Account', email: 'ola.account@example.com' })
  const here = await signedIn(browser, ola.email)
  const problems = await watch(here, [401])
  await openAccount(here)
  const a = account(here)
  await expect(a.signOuts).toHaveCount(1)

  await here.context().setOffline(true)
  await expect(connection(here)).not.toContainText('Connected')
  for (const button of [a.save, a.change, a.signOuts]) {
    await expect(button).toBeDisabled()
    await expect(button).toHaveAttribute('title', OFFLINE)
  }
  await expect(a.name).toBeEditable()
  await expect(a.current).toBeEditable()
  await here.context().setOffline(false)
  await expect(connection(here)).toContainText('Connected')
  for (const button of [a.save, a.change, a.signOuts]) {
    await expect(button).toBeEnabled()
    await expect(button).not.toHaveAttribute('title')
  }

  // The sessions can't be read: the screen says why, and reads them again when asked.
  await here.route('**/api/v1/me/sessions', (route) => route.abort())
  await side(here).getByRole('link', { name: 'Home' }).click()
  await openAccount(here)
  await expect(a.alerts).toHaveText(["Can't reach the server. Check the connection and try again."])
  await here.unroute('**/api/v1/me/sessions')
  await here.getByRole('button', { name: 'Try again' }).click()
  await expect(a.rows).toHaveCount(2)
  await expect(a.alerts).toHaveCount(0)
  expect(problems.filter((p) => !p.includes('net::ERR_FAILED'))).toEqual([])
})

/** Account's API Tokens. */
function apiTokens(page: Page) {
  const table = page.getByRole('table', { name: 'API Tokens' })
  return {
    heading: page.getByRole('heading', { name: 'API Tokens' }),
    add: page.getByRole('button', { name: 'New API Token…' }),
    table,
    rows: table.locator('tbody > tr'),
    revokes: table.getByRole('button', { name: /^Revok(e|ing) / }),
    empty: page.getByText('No API tokens yet.', { exact: true }),
  }
}

/** The New API Token dialog. */
function newToken(page: Page) {
  const dialog = page.getByRole('dialog', { name: 'New API Token' })
  return {
    dialog,
    name: dialog.getByLabel('Name', { exact: true }),
    write: dialog.getByRole('radio', { name: 'Read and change: works on what you can change, as you' }),
    read: dialog.getByRole('radio', { name: 'Read only: never changes anything' }),
    lasts: (text: string) => dialog.getByRole('radio', { name: text, exact: true }),
    create: dialog.getByRole('button', { name: /^(Create Token|Creating…)$/ }),
    alerts: dialog.getByRole('alert'),
  }
}

/** Waits for the token the page asks the server for, and gives its request and answer. */
async function making(page: Page, ws: string, make: () => Promise<void>) {
  const answered = page.waitForResponse(
    (r) => r.url().endsWith(`/api/v1/workspaces/${ws}/api-tokens`) && r.request().method() === 'POST',
  )
  await make()
  const response = await answered
  return { asked: response.request().postDataJSON() as unknown, made: (await response.json()) as MadeApiToken }
}

/** The lines that sign `ob` in, as the page shows them for this server. */
const lines = (server: string) => `ob login ${server}\nclaude mcp add openboard-online -- ob mcp`

test('a token made here works through the API as its person until it is revoked; its secret shows once', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Token works', 'TOKW')
  const todo = (await lanes(o, p)).todo
  const tam = await join(o, playwright, baseURL!, { name: 'Tamsin Token', email: 'tamsin.token@example.com' })
  const here = await signedIn(browser, tam.email)
  await here.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: baseURL! })
  const problems = await watch(here)
  await openAccount(here)
  const t = apiTokens(here)
  await expect(here.getByText(TOKENS_NOTE)).toBeVisible()
  await expect(t.empty).toBeVisible()

  // Read and change for 90 days unless picked otherwise; a name the server would refuse is refused
  // here, and the name field keeps the keyboard.
  await t.add.click()
  const d = newToken(here)
  await expect(d.name).toBeFocused()
  await expect(d.name).toHaveAttribute('placeholder', 'Claude on my laptop')
  await expect(d.write).toBeChecked()
  await expect(d.lasts('90 days')).toBeChecked()
  await expect(d.dialog.getByRole('radiogroup')).toHaveText([
    /^\s*Read and change: works on what you can change, as you\s*Read only: never changes anything\s*$/,
    /^\s*30 days\s*90 days\s*a year\s*never\s*$/,
  ])
  // What it may do reads down, a long choice a line; how long it lasts reads across.
  await expect(d.dialog.getByRole('radiogroup').first()).toHaveCSS('flex-direction', 'column')
  await expect(d.dialog.getByRole('radiogroup').last()).toHaveCSS('flex-direction', 'row')
  await d.create.click()
  await expect(d.alerts).toHaveText(['Name the token, such as the agent or computer that uses it.'])
  await expect(d.name).toBeFocused()
  await d.name.fill('x'.repeat(61))
  await expect(d.alerts, 'typing clears it').toHaveCount(0)
  await d.name.press('Enter')
  await expect(d.alerts).toHaveText(["A token's name has at most 60 characters."])
  await d.name.fill('  Tamsin night agent ')
  await d.lasts('30 days').check()
  const { asked, made } = await making(here, o.ws, () => d.create.click())
  expect(asked).toEqual({ name: 'Tamsin night agent', scope: 'write', expires_in_days: 30 })
  expect(made.secret).toMatch(/^obo_[A-Za-z0-9_-]{43}$/)

  // Shown once: the secret, what it may do until when, the lines that sign ob in to this server.
  const ready = here.getByRole('dialog', { name: '“Tamsin night agent” is ready' })
  await expect(ready).toBeVisible()
  await expect(d.dialog).toHaveCount(0)
  const until = tokenDate(made.token.expires_at!, new Date())
  await expect(ready.getByText(/^Copy the token now/)).toHaveText(readyNote('write', made.token.expires_at, new Date()))
  await expect(ready.getByText(/^Copy the token now/)).toContainText(`in this workspace, until ${until}.`)
  await expect(ready.locator('.secret')).toHaveText(made.secret)
  expect(await ready.locator('.lines').textContent()).toBe(lines(baseURL!))
  await expect(ready.getByText(WHERE_OB)).toBeVisible()
  await ready.getByRole('button', { name: 'Copy Token' }).click()
  await expect(toast(here, 'Copied.')).toBeVisible()
  await expect.poll(() => here.evaluate(() => navigator.clipboard.readText())).toBe(made.secret)
  await ready.getByRole('button', { name: 'Copy Commands' }).click()
  await expect.poll(() => here.evaluate(() => navigator.clipboard.readText())).toBe(lines(baseURL!))
  await ready.getByRole('button', { name: 'Done' }).click()
  await expect(ready).toHaveCount(0)
  await expect(t.add, 'the keyboard back where it was').toBeFocused()

  // Listed: what it may do and when it was made, never used yet, and when it expires.
  await expect(t.rows).toHaveCount(1)
  const row = t.rows.first()
  await expect(row.locator('.name')).toHaveText('Tamsin night agent')
  await expect(row.locator('.about')).toHaveText(
    `Read and change · made ${tokenDate(made.token.created_at, new Date())}`,
  )
  await expect(row.getByRole('cell').nth(1)).toHaveText('never')
  await expect(row.getByRole('cell').nth(2)).toHaveText(until)

  // It works as Tamsin: it reads, and it changes.
  const agent = await playwright.request.newContext({
    baseURL,
    extraHTTPHeaders: { authorization: `Bearer ${made.secret}` },
  })
  const me = await agent.get('/api/v1/me')
  expect(me.status()).toBe(200)
  const who = (await me.json()) as { user: { name: string }; token: { name: string; scope: string } }
  expect([who.user.name, who.token.name, who.token.scope]).toEqual(['Tamsin Token', 'Tamsin night agent', 'write'])
  const added = await agent.post(`/api/v1/projects/${p.id}/tasks`, { data: { title: 'Night shift', lane_id: todo } })
  expect(added.ok(), await added.text()).toBe(true)

  // Read again when Account opens: now it was used.
  await side(here).getByRole('link', { name: 'Home' }).click()
  await openAccount(here)
  await expect(t.rows.first().getByRole('cell').nth(1)).toHaveText(/^(just now|1m ago)$/)

  // Revoke asks first; Cancel keeps it, and the keyboard goes back to its Revoke.
  const ask = here.getByRole('dialog', { name: 'Revoke “Tamsin night agent”?' })
  await t.revokes.first().click()
  await expect(ask).toContainText(REVOKE_NOTE)
  await ask.getByRole('button', { name: 'Cancel' }).click()
  await expect(ask).toHaveCount(0)
  await expect(t.revokes.first()).toBeFocused()
  expect((await agent.get('/api/v1/me')).status(), 'still works').toBe(200)
  await t.revokes.first().click()
  await ask.getByRole('button', { name: 'Revoke Token' }).click()
  await expect(toast(here, TOKEN_REVOKED)).toBeVisible()
  await expect(ask).toHaveCount(0)
  await expect(t.empty).toBeVisible()
  await expect(t.heading, 'none left: the keyboard goes to the heading').toBeFocused()
  expect((await agent.get('/api/v1/me')).status(), 'stopped at once').toBe(401)
  await agent.dispose()
  expect(problems).toEqual([])
})

test('a guest’s read-only token only reads and may never expire; the list is newest first, an expired one in red', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Token reads', 'TOKR', 'private')
  const todo = (await lanes(o, p)).todo
  const reed = await join(o, playwright, baseURL!, {
    name: 'Reed Readonly',
    email: 'reed.readonly@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'editor' }],
  })
  const here = await signedIn(browser, reed.email)
  // The server answers 403 to the read-only token's change, and 404 to revoking one gone already.
  const problems = await watch(here, [401, 404])
  // One made earlier, from Reed's other sign-in (another computer).
  const earlier = await call<MadeApiToken>(reed, 'POST', `/workspaces/${o.ws}/api-tokens`, {
    name: 'Reed laptop',
    scope: 'write',
    expires_in_days: 365,
  })
  await openAccount(here)
  const t = apiTokens(here)
  await expect(t.rows).toHaveCount(1)
  await expect(t.rows.first().locator('.about')).toHaveText(/^Read and change · made /)
  await expect(t.rows.first().getByRole('cell').nth(2)).toHaveText(tokenDate(earlier.token.expires_at!, new Date()))

  await t.add.click()
  const d = newToken(here)
  await d.name.fill('Reed report reader')
  await d.read.check()
  await d.lasts('never').check()
  const { asked, made } = await making(here, o.ws, () => d.name.press('Enter'))
  expect(asked).toEqual({ name: 'Reed report reader', scope: 'read', expires_in_days: null })
  const ready = here.getByRole('dialog', { name: '“Reed report reader” is ready' })
  await expect(ready.getByText(/^Copy the token now/)).toHaveText(
    'Copy the token now: this is the only time it is shown. It only reads what you can see, as you, in this ' +
      'workspace, and never expires.',
  )
  await here.keyboard.press('Escape')
  await expect(ready).toHaveCount(0)

  // Newest first; "never" for one that never expires.
  await expect(t.rows.locator('.name')).toHaveText(['Reed report reader', 'Reed laptop'])
  await expect(t.rows.first().locator('.about')).toHaveText(/^Read only · made /)
  await expect(t.rows.first().getByRole('cell').nth(2)).toHaveText('never')

  // It reads what Reed can see, and changes nothing.
  const agent = await playwright.request.newContext({
    baseURL,
    extraHTTPHeaders: { authorization: `Bearer ${made.secret}` },
  })
  const me = (await (await agent.get('/api/v1/me')).json()) as { token: { scope: string; expires_at: string | null } }
  expect(me.token).toMatchObject({ scope: 'read', expires_at: null })
  expect((await agent.get(`/api/v1/projects/${p.id}/snapshot`)).status()).toBe(200)
  const refused = await agent.post(`/api/v1/projects/${p.id}/tasks`, {
    data: { title: 'Not from here', lane_id: todo },
  })
  expect(refused.status()).toBe(403)
  expect(await refused.text()).toContain('This token can only read.')
  await agent.dispose()

  // Revoked meanwhile elsewhere: Revoke here takes it off the list all the same, with nothing to say.
  await call(reed, 'DELETE', `/workspaces/${o.ws}/api-tokens/${earlier.token.id}`)
  await t.revokes.nth(1).click()
  await here
    .getByRole('dialog', { name: 'Revoke “Reed laptop”?' })
    .getByRole('button', { name: 'Revoke Token' })
    .click()
  await expect(t.rows.locator('.name')).toHaveText(['Reed report reader'])
  await expect(here.locator('#toasts')).not.toContainText(TOKEN_REVOKED)
  await expect(t.revokes.first(), 'the one before gets the keyboard').toBeFocused()

  // An expired token stays listed, in red, so the person sees why an agent stopped.
  const lapsed: ApiTokenRecord = {
    ...made.token,
    id: '00000000-0000-4000-8000-000000000001',
    name: 'Reed old script',
    expires_at: '2026-01-02T12:00:00Z',
  }
  await here.route(`**/api/v1/workspaces/${o.ws}/api-tokens`, async (route) => {
    const response = await route.fetch()
    const list = (await response.json()) as ApiTokenRecord[]
    await route.fulfill({ response, json: [...list, lapsed] })
  })
  await side(here).getByRole('link', { name: 'Home' }).click()
  await openAccount(here)
  const old = t.rows.filter({ hasText: 'Reed old script' })
  await expect(old.getByRole('cell').nth(2)).toHaveText(`expired ${tokenDate(lapsed.expires_at!, new Date())}`)
  await expect(old.getByRole('cell').nth(2)).toHaveCSS('color', 'rgb(224, 49, 49)')
  await expect(t.rows.first().getByRole('cell').nth(2)).not.toHaveCSS('color', 'rgb(224, 49, 49)')
  await here.unroute(`**/api/v1/workspaces/${o.ws}/api-tokens`)
  expect(problems).toEqual([])
})

test('offline, tokens wait and say why; a refusal shows in the dialog, and a token made after it closed still shows', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const odile = await join(o, playwright, baseURL!, { name: 'Odile Offtoken', email: 'odile.offtoken@example.com' })
  await call(odile, 'POST', `/workspaces/${o.ws}/api-tokens`, {
    name: 'Odile desk',
    scope: 'read',
    expires_in_days: 30,
  })
  const here = await signedIn(browser, odile.email)
  const problems = await watch(here, [401, 422])
  await openAccount(here)
  const t = apiTokens(here)
  await expect(t.rows).toHaveCount(1)

  await here.context().setOffline(true)
  await expect(connection(here)).not.toContainText('Connected')
  for (const button of [t.add, t.revokes.first()]) {
    await expect(button).toBeDisabled()
    await expect(button).toHaveAttribute('title', OFFLINE)
  }
  await here.context().setOffline(false)
  await expect(connection(here)).toContainText('Connected')
  await expect(t.add).toBeEnabled()

  // The server's refusal shows in the dialog, which stays.
  await here.route(`**/api/v1/workspaces/${o.ws}/api-tokens`, (route) =>
    route.request().method() === 'POST'
      ? route.fulfill({
          status: 422,
          json: { error: { code: 'invalid', message: "A token's name is one line.", field: 'name' } },
        })
      : route.fallback(),
  )
  await t.add.click()
  const d = newToken(here)
  await d.name.fill('Odile refused')
  await d.create.click()
  await expect(d.alerts).toHaveText(["A token's name is one line."])
  await expect(d.dialog).toBeVisible()
  await here.unroute(`**/api/v1/workspaces/${o.ws}/api-tokens`)

  // Put away before the server answered: the new token shows all the same, since it never will again.
  let answer: () => void = () => {}
  const held = new Promise<void>((done) => (answer = done))
  await here.route(`**/api/v1/workspaces/${o.ws}/api-tokens`, async (route) => {
    if (route.request().method() === 'POST') await held
    await route.fallback()
  })
  await d.name.fill('Odile late agent')
  await d.create.click()
  await expect(d.create).toHaveText('Creating…')
  await expect(d.create).toBeDisabled()
  await here.keyboard.press('Escape')
  await expect(d.dialog).toHaveCount(0)
  answer()
  await expect(here.getByRole('dialog', { name: '“Odile late agent” is ready' })).toBeVisible()
  await here.keyboard.press('Escape')
  await expect(t.rows.locator('.name')).toHaveText(['Odile late agent', 'Odile desk'])
  await here.unroute(`**/api/v1/workspaces/${o.ws}/api-tokens`)

  // N T opens it from anywhere, over Account.
  await side(here).getByRole('link', { name: 'Home' }).click()
  await here.keyboard.press('n')
  await here.keyboard.press('t')
  await expect(newToken(here).dialog).toBeVisible()
  await expect(here).toHaveURL(/\/w\/acme\/account$/)
  await expect(newToken(here).name).toBeFocused()
  expect(problems).toEqual([])
})
