// Account (M3): the person's name, password and sessions. A new name shows everywhere at once; a
// new password signs out the person's other sessions; a session ended here is signed out.
import { expect, test, type Page } from '@playwright/test'
import { deviceName } from '../../src/lib/device.ts'
import { call, owner } from './owner.ts'
import { OWNER, PASSWORD } from './people.ts'
import { connection, join, signedIn, signIn } from './team.ts'
import { watch } from './watch.ts'

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'
const CHANGED = 'Password changed. Your other sessions are signed out.'
const ENDED = 'Session revoked. That computer is signed out at its next request.'
const NEW_PASSWORD = 'a brand new password'
const NOTE = 'Changing your password signs out your other sessions.'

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
