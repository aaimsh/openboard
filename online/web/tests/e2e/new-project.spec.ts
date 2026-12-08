// New project, from the sidebar's +: a name, a key (made from the name when left empty, as the
// server would make it), open or private. The project shows at once at its key's board with the
// four lanes the server makes, and the dialog says what is wrong before anything is sent.
import { expect, test, type Page } from '@playwright/test'
import { PROJECT_COLORS } from '../../src/lib/state/model.ts'
import type { ProjectMemberRecord } from '../../src/lib/types/ProjectMemberRecord.ts'
import type { ProjectRecord } from '../../src/lib/types/ProjectRecord.ts'
import { call, owner } from './owner.ts'
import { OWNER } from './people.ts'
import { project } from './projects.ts'
import { connection, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1600, height: 900 } })

type Sent = { method: string; path: string; body: unknown }

/** The changes the page asks the server for, as it sends them. */
function changes(page: Page): Sent[] {
  const sent: Sent[] = []
  page.on('request', (r) => {
    const path = new URL(r.url()).pathname
    if (r.method() !== 'GET' && path.startsWith('/api/v1/')) {
      sent.push({ method: r.method(), path: path.slice('/api/v1'.length), body: r.postDataJSON() })
    }
  })
  return sent
}

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })

function dialog(page: Page) {
  const box = page.getByRole('dialog', { name: 'New project' })
  return {
    box,
    name: box.getByRole('textbox', { name: 'Name' }),
    key: box.getByRole('textbox', { name: 'Key' }),
    open: box.getByRole('radio', { name: 'Open: every member' }),
    private: box.getByRole('radio', { name: 'Private: only people you add' }),
    error: box.getByRole('alert'),
    create: box.getByRole('button', { name: 'Create' }),
  }
}

const laneNames = (page: Page) => page.locator('.lane h3 > span:first-child')

test('New project makes the project at once: its board opens at the key its name gives, with four lanes', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = changes(page)
  const plus = sidebar(page).getByRole('button', { name: 'New project' })
  const d = dialog(page)

  await plus.click()
  await expect(d.name).toBeFocused()
  await expect(d.key).toHaveAccessibleDescription('Leave empty to use a key made from the name.')
  await expect(d.open).toBeChecked()
  await expect(d.box.getByText('New projects start with the lanes Backlog, To Do, In Progress and Done.')).toBeVisible()
  await expect(page.getByRole('main')).toHaveAttribute('inert', '')
  await d.name.fill('Nimble Penguin Quest')
  await expect(d.key).toHaveAccessibleDescription('Leave empty to use NPQ.')
  await d.name.press('Enter')

  await expect(d.box).toHaveCount(0)
  await expect(page).toHaveURL('/w/acme/p/NPQ')
  await expect(page).toHaveTitle('Nimble Penguin Quest · Acme')
  await expect(page.getByRole('heading', { level: 1, name: 'Nimble Penguin Quest' })).toBeVisible()
  await expect(page.getByText('Open to all members')).toBeVisible()
  await expect(laneNames(page)).toHaveText(['Backlog', 'To Do', 'In Progress', 'Done'])
  const link = sidebar(page).getByRole('link', { name: 'Nimble Penguin Quest' })
  await expect(link).toHaveAttribute('aria-current', 'page')
  await expect(plus).toBeFocused()

  // The key and the color were sent, so the project showed as the server keeps it.
  await expect.poll(() => sent.length).toBe(1)
  expect(sent).toEqual([
    {
      method: 'POST',
      path: `/workspaces/${o.ws}/projects`,
      body: { id: expect.any(String), name: 'Nimble Penguin Quest', key: 'NPQ', visibility: 'open', color: expect.any(String) },
    },
  ])
  const made = sent[0]!.body as { id: string; color: string }
  expect(PROJECT_COLORS).toContain(made.color)
  const stored = await call<ProjectRecord>(o, 'GET', `/projects/${made.id}`)
  expect([stored.key, stored.name, stored.visibility, stored.color]).toEqual(['NPQ', 'Nimble Penguin Quest', 'open', made.color])

  // A key typed in small letters is the key in capitals; a private project says so.
  await plus.click()
  await d.name.fill('Lowercase')
  await d.key.fill('npl')
  await expect(d.key).toHaveCSS('text-transform', 'uppercase')
  await d.private.check()
  await d.create.click()
  await expect(page).toHaveURL('/w/acme/p/NPL')
  await expect(page.locator('.head .chip', { hasText: 'Private' })).toBeVisible()
  await expect(sidebar(page).getByRole('link', { name: 'Lowercase' }).getByRole('img', { name: 'Private' })).toBeVisible()
  await expect.poll(() => sent[1]?.body).toMatchObject({ name: 'Lowercase', key: 'NPL', visibility: 'private' })
  expect(problems).toEqual([])
})

test('the dialog says what is wrong and sends nothing: no name, a key against the rule, a key in use', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  await project(o, 'Taken', 'NPTKN')
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = changes(page)
  const plus = sidebar(page).getByRole('button', { name: 'New project' })
  const d = dialog(page)
  await plus.click()

  await d.create.click()
  await expect(d.error).toHaveText('A project needs a name.')
  await d.name.fill('Rules')
  for (const key of ['9AB', 'TOOLONG', 'A-B']) {
    await d.key.fill(key)
    await d.key.press('Enter')
    await expect(d.error).toHaveText('A project key is 1 to 5 letters or digits and starts with a letter.')
  }
  await d.key.fill(' nptkn ')
  await d.create.click()
  await expect(d.error).toHaveText('Another project already uses the key NPTKN.')
  await expect(d.name).toHaveValue('Rules')
  expect(sent).toEqual([])

  // Closed, nothing was made, and the keyboard is back on the +.
  await page.keyboard.press('Escape')
  await expect(d.box).toHaveCount(0)
  await expect(plus).toBeFocused()
  await plus.click()
  await expect(d.name).toHaveValue('')
  await d.box.getByRole('button', { name: 'Cancel' }).click()
  await expect(d.box).toHaveCount(0)
  await expect(page).toHaveURL('/w/acme')
  expect(sent).toEqual([])
  expect(problems).toEqual([])
})

test("an empty key takes the server's: it knows the keys of projects this person can't see", async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  await project(o, 'Hidden', 'NPH', 'private')
  await join(o, playwright, baseURL!, { name: 'Nina Maker', email: 'nina.maker@example.com' })
  const page = await signedIn(browser, 'nina.maker@example.com')
  const problems = await watch(page)
  const d = dialog(page)
  await sidebar(page).getByRole('button', { name: 'New project' }).click()

  // Made here from the projects she sees, the key would be NPH.
  await d.name.fill('Nested Pine Hollow')
  await expect(d.key).toHaveAccessibleDescription('Leave empty to use NPH2.')
  await d.create.click()
  await expect(page).toHaveURL('/w/acme/p/NPH2')
  await expect(page.getByRole('heading', { level: 1, name: 'Nested Pine Hollow' })).toBeVisible()
  await expect(laneNames(page)).toHaveText(['Backlog', 'To Do', 'In Progress', 'Done'])
  // A member edits an open project.
  await expect(page.getByText('You can edit')).toBeVisible()
  expect(problems).toEqual([])
})

test('a private project its member makes is theirs to manage at once', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const omar = await join(o, playwright, baseURL!, { name: 'Omar Private', email: 'omar.private@example.com' })
  const page = await signedIn(browser, 'omar.private@example.com')
  const problems = await watch(page)
  const sent = changes(page)
  const d = dialog(page)
  await sidebar(page).getByRole('button', { name: 'New project' }).click()
  await d.name.fill('My Notebook')
  await d.key.fill('NPPRV')
  await d.private.check()
  // Whatever the page draws from here on, the project never goes missing.
  await page.evaluate(() => {
    const seen: string[] = ((window as unknown as { notFound: string[] }).notFound = [])
    new MutationObserver(() => {
      if (document.querySelector('main h1')?.textContent === 'Not found') seen.push(location.pathname)
    }).observe(document.body, { childList: true, subtree: true, characterData: true })
  })
  await d.create.click()
  await expect(page).toHaveURL('/w/acme/p/NPPRV')
  await expect(page.getByText('You can manage')).toBeVisible()
  await expect(laneNames(page)).toHaveText(['Backlog', 'To Do', 'In Progress', 'Done'])
  expect(await page.evaluate(() => (window as unknown as { notFound: string[] }).notFound)).toEqual([])
  const id = (sent[0]!.body as { id: string }).id
  const members = await call<ProjectMemberRecord[]>(o, 'GET', `/projects/${id}/members`)
  expect(members).toEqual([{ project_id: id, user_id: omar.id, role: 'manager' }])
  // The owner sees it too: owners manage every project.
  const stored = await call<ProjectRecord>(o, 'GET', `/projects/${id}`)
  expect(stored.visibility).toBe('private')
  expect(problems).toEqual([])
})

test("a key the server refuses takes the person back to where they made the project, and says why", async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  await project(o, 'Secret keeper', 'NPSEC', 'private')
  await join(o, playwright, baseURL!, { name: 'Rida Refused', email: 'rida.refused@example.com' })
  const page = await signedIn(browser, 'rida.refused@example.com')
  const problems = await watch(page, [401, 422])
  const d = dialog(page)
  await page.goto('/w/acme/assigned')
  await expect(connection(page)).toContainText('Connected')
  // The server's answer waits until the project has shown.
  let answer!: () => void
  const answered = new Promise<void>((done) => (answer = done))
  await page.route('**/api/v1/workspaces/*/projects', async (route) => {
    await answered
    await route.continue()
  })

  await sidebar(page).getByRole('button', { name: 'New project' }).click()
  await d.name.fill('Mine now')
  await d.key.fill('NPSEC')
  await d.create.click()
  await expect(page).toHaveURL('/w/acme/p/NPSEC')
  await expect(page.getByRole('heading', { level: 1, name: 'Mine now' })).toBeVisible()
  answer()
  await expect(page.getByRole('button', { name: 'Another project already uses the key NPSEC.' })).toBeVisible()
  await expect(page).toHaveURL('/w/acme/assigned')
  await expect(page.getByRole('heading', { level: 1, name: 'Assigned to me' })).toBeVisible()
  await expect(sidebar(page).getByRole('link', { name: 'Mine now' })).toHaveCount(0)
  expect(problems).toEqual([])
})

test("guests can't make projects, and nobody can while offline", async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Guest room', 'NPGST')
  await join(o, playwright, baseURL!, {
    name: 'Gil Guest',
    email: 'gil.guest@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'editor' }],
  })
  const guest = await signedIn(browser, 'gil.guest@example.com')
  await expect(sidebar(guest).getByRole('link', { name: 'Guest room' })).toBeVisible()
  await expect(sidebar(guest).getByRole('button', { name: 'New project' })).toHaveCount(0)

  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const plus = sidebar(page).getByRole('button', { name: 'New project' })
  const d = dialog(page)
  const offline = 'Offline: nothing can be changed until the connection is back.'
  await page.context().setOffline(true)
  await expect(plus).toBeDisabled()
  await expect(plus).toHaveAttribute('title', offline)
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(plus).toHaveAttribute('title', 'New project')

  // The connection goes while the dialog is open: it stays, with what was typed.
  await plus.click()
  await d.name.fill('Typed while away')
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await d.name.press('Enter')
  await expect(page.getByRole('button', { name: offline })).toBeVisible()
  await expect(d.name).toHaveValue('Typed while away')
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await d.key.fill('NPOFF')
  await d.name.press('Enter')
  await expect(page).toHaveURL('/w/acme/p/NPOFF')
  expect(problems).toEqual([])
})
