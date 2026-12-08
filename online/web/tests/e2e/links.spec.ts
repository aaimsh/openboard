// The links people pass on (invite links, password reset links, pasting either), and the app's
// addresses: a link into a workspace opens there after signing in, and back and forward move
// between screens without loading the page again.
import { expect, test, type Page } from '@playwright/test'
import { call, owner, type Owner } from './owner.ts'
import { OWNER, PASSWORD, WORKSPACE } from './people.ts'
import { connection, greeting } from './team.ts'
import { watch } from './watch.ts'

const invite = (o: Owner, role: string, projects: { project_id: string; role: string }[] = []) =>
  call<{ token: string }>(o, 'POST', `/workspaces/${o.ws}/invites`, { role, projects })

/** Marks the page, to see later that the app never loaded it again. */
async function mark(page: Page) {
  await page.evaluate(() => Object.assign(window, { stillHere: true }))
}

async function stillHere(page: Page) {
  expect(await page.evaluate(() => (window as { stillHere?: boolean }).stillHere)).toBe(true)
}

test('a pasted invite link says who invites to what, and joining signs in to the workspace', async ({
  page,
  browser,
  playwright,
  baseURL,
}) => {
  const problems = await watch(page)
  const o = await owner(playwright, baseURL!)
  const site = await call(o, 'POST', `/workspaces/${o.ws}/projects`, { name: 'Invite site' })
  const link = `${baseURL}/join#${(await invite(o, 'member', [{ project_id: site.id, role: 'editor' }])).token}`

  await page.goto('/')
  await mark(page)
  await page.getByRole('link', { name: 'I have an invite or reset link' }).click()
  await expect(page.getByRole('heading', { name: 'Use a link' })).toBeVisible()
  await expect(page).toHaveURL('/join')
  await page.getByLabel('Link').fill('https://board.example.com/join')
  await page.getByRole('button', { name: 'Continue' }).click()
  await expect(page.getByRole('alert')).toHaveText("That isn't an invite or reset link.")
  await page.getByLabel('Link').fill(` ${link} `)
  await page.getByRole('button', { name: 'Continue' }).click()

  await expect(page.getByText(`${OWNER.name} invited you to ${WORKSPACE}`, { exact: true })).toBeVisible()
  // Beside it, the inviter's initials in their color: the server's `blue` is M2's #1c7ed6.
  await expect(page.locator('.av')).toHaveText('MC')
  await expect(page.locator('.av')).toHaveCSS('background-color', 'rgb(28, 126, 214)')
  await expect(page.getByRole('heading', { name: 'Join as a member' })).toBeVisible()
  await expect(page.getByText('You are also added to:')).toBeVisible()
  await expect(page.getByRole('list', { name: 'Projects' })).toHaveText('Invite site editor')
  await page.getByLabel('Your name').fill('Jude Joiner')
  await page.getByLabel('Email').fill('jude.joiner@example.com')
  await page.getByLabel('Password (at least 10 characters)').fill(PASSWORD)
  await page.getByRole('button', { name: `Join ${WORKSPACE}` }).click()
  await expect(greeting(page)).toBeVisible()
  await expect(page).toHaveURL('/w/acme')
  await expect(page.getByText('Jude Joiner')).toBeVisible()
  await expect(connection(page)).toContainText('Connected')
  await expect(page.getByRole('list', { name: 'Projects' }).getByText('Invite site')).toBeVisible()
  await stillHere(page)

  // The used link left the history: Back goes to where it was pasted.
  await page.goBack()
  await expect(page).toHaveURL('/join')
  await expect(page.getByRole('heading', { name: 'Use a link' })).toBeVisible()
  await stillHere(page)
  expect(problems).toEqual([])

  // An invite is used once (unless it says otherwise).
  const other = await (await browser.newContext()).newPage()
  await other.goto(link)
  await expect(other.getByRole('heading', { name: 'This invite link no longer works' })).toBeVisible()
  await expect(other.getByText('It was used, revoked or has expired. Ask an admin for a new one.')).toBeVisible()
  await other.getByRole('link', { name: 'Back to sign in' }).click()
  await expect(other.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await other.context().close()
})

test('an invite says what joining makes you, and an account joins with its own password', async ({
  page,
  playwright,
  baseURL,
}) => {
  const problems = await watch(page, [401, 409, 422])
  const o = await owner(playwright, baseURL!)
  const shop = await call(o, 'POST', `/workspaces/${o.ws}/projects`, { name: 'متجر', visibility: 'private' })

  await page.goto(`/join#${(await invite(o, 'guest', [{ project_id: shop.id, role: 'viewer' }])).token}`)
  await expect(page.getByRole('heading', { name: 'Join as a guest' })).toBeVisible()
  await expect(
    page.getByText('You will see only these projects, their channels and the people on them:'),
  ).toBeVisible()
  await expect(page.getByRole('list', { name: 'Projects' })).toHaveText('متجر viewer')

  // Another link typed into the address bar opens in its place.
  await mark(page)
  const admin = (await invite(o, 'admin')).token
  await page.evaluate((token) => (location.hash = token), admin)
  await expect(page.getByRole('heading', { name: 'Join as an admin' })).toBeVisible()
  await stillHere(page)
  await expect(page.getByRole('list', { name: 'Projects' })).toHaveCount(0)
  await expect(page.getByText('You are also added to:')).toHaveCount(0)

  // Someone with an account here joins with its password; they are in already, so they sign in.
  await page.getByLabel('Your name').fill(OWNER.name)
  await page.getByLabel('Email').fill(OWNER.email)
  await page.getByLabel('Password (at least 10 characters)').fill('not the password')
  await page.getByRole('button', { name: `Join ${WORKSPACE}` }).click()
  await expect(page.getByRole('alert')).toHaveText('This email has an account. Enter its password.')
  await page.getByLabel('Password (at least 10 characters)').fill(PASSWORD)
  await page.getByRole('button', { name: `Join ${WORKSPACE}` }).click()
  await expect(page.getByRole('alert')).toHaveText('You are already in this workspace. Sign in instead.')
  expect(problems).toEqual([])
})

test('a link that can’t be checked says why, and can be tried again', async ({ page, playwright, baseURL }) => {
  const problems = await watch(page)
  const o = await owner(playwright, baseURL!)
  await page.route('**/api/v1/invites/*', (route) => route.abort('internetdisconnected'))
  await page.goto(`/join#${(await invite(o, 'member')).token}`)
  await expect(page.getByRole('heading', { name: "Couldn't check this link" })).toBeVisible()
  await expect(page.getByText("Can't reach the server. Check the connection and try again.")).toBeVisible()
  await page.unroute('**/api/v1/invites/*')
  await page.getByRole('button', { name: 'Try again' }).click()
  await expect(page.getByRole('heading', { name: 'Join as a member' })).toBeVisible()
  expect(problems).toEqual([])
})

test('a reset link sets a new password, signs in here and out everywhere else', async ({
  page,
  browser,
  playwright,
  baseURL,
}) => {
  const problems = await watch(page)
  const o = await owner(playwright, baseURL!)
  const rana = await call<{ token: string; user: { id: string } }>(
    o,
    'POST',
    `/invites/${(await invite(o, 'member')).token}/accept`,
    { name: 'Rana Reset', email: 'rana.reset@example.com', password: PASSWORD, device: 'elsewhere', cookie: false },
  )
  const reset = await call<{ token: string }>(o, 'POST', `/workspaces/${o.ws}/members/${rana.user.id}/password-reset`)
  const elsewhere = await playwright.request.newContext({
    baseURL,
    extraHTTPHeaders: { authorization: `Bearer ${rana.token}` },
  })
  expect((await elsewhere.get('/api/v1/me')).status()).toBe(200)

  await page.goto(`/join#reset-${reset.token}`)
  await expect(page.getByRole('heading', { name: 'Choose a new password' })).toBeVisible()
  await expect(
    page.getByText('For Rana Reset. This link works once and for 24 hours. Your other sessions are signed out.'),
  ).toBeVisible()
  await page.getByLabel('New password (at least 10 characters)').fill('a whole new password')
  await page.getByRole('button', { name: 'Save and sign in' }).click()
  await expect(greeting(page)).toBeVisible()
  const saved = page.getByRole('button', { name: 'Password saved. The reset link no longer works.' })
  await expect(saved).toBeVisible()
  await saved.click()
  await expect(saved, 'a click puts the note away').toHaveCount(0)
  await expect(page).toHaveURL('/w/acme')
  await expect(page.getByText('Rana Reset')).toBeVisible()
  await expect(connection(page)).toContainText('Connected')
  expect((await elsewhere.get('/api/v1/me')).status()).toBe(401)
  await elsewhere.dispose()
  expect(problems).toEqual([])

  const other = await (await browser.newContext()).newPage()
  await other.goto(`/join#reset-${reset.token}`)
  await expect(other.getByRole('heading', { name: 'This reset link no longer works' })).toBeVisible()
  await expect(other.getByText('It was used or has expired. Ask an admin for a new one.')).toBeVisible()
  await other.context().close()
})

test('a link into the workspace opens there after signing in; back and forward move between screens', async ({
  page,
  playwright,
  baseURL,
}) => {
  const problems = await watch(page)
  const o = await owner(playwright, baseURL!)
  await call(o, 'POST', `/workspaces/${o.ws}/projects`, { name: 'Deep link', key: 'DEEP' })
  await page.goto('/w/acme/p/DEEP')
  await mark(page)
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  await page.getByLabel('Email').fill(OWNER.email)
  await page.getByLabel('Password').fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign in' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Deep link' })).toBeVisible()
  await expect(page).toHaveURL('/w/acme/p/DEEP')

  // A workspace that isn't yours, and an address that is nothing, are not found.
  await page.goto('/w/elsewhere')
  await mark(page)
  await expect(page.getByRole('heading', { name: 'Not found' })).toBeVisible()
  await expect(page.getByText("This doesn't exist, or you don't have access.")).toBeVisible()
  await page.getByRole('link', { name: `Back to ${WORKSPACE}` }).click()
  await expect(page).toHaveURL('/w/acme')
  await expect(greeting(page)).toBeVisible()
  await page.goBack()
  await expect(page.getByRole('heading', { name: 'Not found' })).toBeVisible()
  await page.goForward()
  await expect(greeting(page)).toBeVisible()
  await stillHere(page)

  // Signed in, the app's own address opens the workspace in its place.
  await page.goto('/')
  await expect(page).toHaveURL('/w/acme')
  await expect(greeting(page)).toBeVisible()
  await page.goto('/nope')
  await expect(page.getByRole('heading', { name: 'Not found' })).toBeVisible()
  expect(problems).toEqual([])
})
