// M3's exit check: the guest flow end to end through the page, in two browsers. The owner invites
// a guest to one project; the guest joins from the link and sees only that project, in the page and
// from the server; the owner gives them a work item, adds them to a second project and removes them
// again, deactivates them, which signs them out at once, and gives them a reset link to come back
// with a new password.
import { expect, test, type Page } from '@playwright/test'
import type { PersonRecord } from '../../src/lib/types/PersonRecord.ts'
import type { ProjectRecord } from '../../src/lib/types/ProjectRecord.ts'
import type { TaskRecord } from '../../src/lib/types/TaskRecord.ts'
import { call, owner } from './owner.ts'
import { OWNER, PASSWORD, WORKSPACE } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { connection, greeting, signedIn, signIn } from './team.ts'
import { watch } from './watch.ts'

const SIGNED_OUT =
  'You were signed out: your session ended or your account was deactivated. Sign in again to continue.'
const NEW_PASSWORD = 'gus is back in the garden'

const side = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const projectList = (page: Page) => page.getByRole('list', { name: 'Projects' })
/** The names of the projects in the sidebar, in its order. */
const shown = (page: Page) => projectList(page).locator('li .t')
const head = (page: Page) => page.getByRole('main').locator('.head')
const assignedLink = (page: Page) => side(page).getByRole('link', { name: /^Assigned to me/ })
/** The sidebar's Assigned to me link, with how many open work items are the person's. */
const assigned = (n: number) => new RegExp(`^\\s*Assigned to me\\s*${n}\\s*$`)

/** A person's row on Members, and its buttons. */
function member(page: Page, name: string) {
  const tr = page.getByRole('row').filter({ has: page.getByText(name, { exact: true }) })
  return {
    tr,
    status: tr.getByRole('cell').nth(4),
    deactivate: tr.getByRole('button', { name: `Deactivate ${name}` }),
    reactivate: tr.getByRole('button', { name: `Reactivate ${name}` }),
    reset: tr.getByRole('button', { name: `Reset link for ${name}` }),
  }
}

test('a guest invited to one project works in it, is added elsewhere and removed, and comes back after being deactivated', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const everyone = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
  const maya = everyone.find((p) => p.email === OWNER.email)!
  const garden = await project(o, 'Guest garden', 'GGAR', 'private')
  const shed = await project(o, 'Guest shed', 'GSHD', 'private')
  // Open to every member, but not to guests unless they are added.
  const opened = await project(o, 'Guest open', 'GOPN')
  const ln = await lanes(o, garden)
  const item = await task(o, garden, { title: 'Water the tomatoes', lane_id: ln.todo })
  // Someone else's work there, which never counts as theirs.
  await task(o, garden, { title: 'Mend the fence', lane_id: ln.todo, assignee_id: maya.id })
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)

  // The owner invites a guest to the garden, as editor, with a link that works once.
  await side(mine).getByRole('link', { name: /^Invites/ }).click()
  await mine.getByRole('button', { name: 'Invite people' }).click()
  const dialog = mine.getByRole('dialog', { name: 'Invite people' })
  await dialog.getByLabel('Role', { exact: true }).selectOption('guest')
  await dialog.getByRole('checkbox', { name: 'Guest garden' }).check()
  await expect(dialog.getByRole('combobox', { name: 'Role in Guest garden' })).toHaveValue('editor')
  await dialog.getByRole('button', { name: 'Create link' }).click()
  const ready = mine.getByRole('dialog', { name: 'Invite link ready' })
  const link = (await ready.locator('.box').textContent())!
  expect(link).toMatch(new RegExp(`^${baseURL!}/join#[A-Za-z0-9_-]{20,}$`))
  await ready.getByRole('button', { name: 'Done' }).click()

  // The guest joins from the link, in a browser of their own, and sees only the garden.
  const gus = await (await browser.newContext()).newPage()
  const theirs = await watch(gus, [401, 403])
  await gus.goto(link)
  await expect(gus.getByRole('heading', { name: 'Join as a guest' })).toBeVisible()
  await expect(gus.getByRole('list', { name: 'Projects' }).getByRole('listitem')).toHaveText(['Guest garden editor'])
  await gus.getByLabel('Your name').fill('Gus Garden')
  await gus.getByLabel('Email').fill('gus.garden@example.com')
  await gus.getByLabel('Password (at least 10 characters)').fill(PASSWORD)
  await gus.getByRole('button', { name: `Join ${WORKSPACE}` }).click()
  await expect(greeting(gus)).toContainText('Gus')
  await expect(connection(gus)).toContainText('Connected · guest')
  await expect(shown(gus)).toHaveText(['Guest garden'])
  await expect(side(gus).getByText('Workspace', { exact: true })).toHaveCount(0)
  await expect(side(gus).getByRole('button', { name: 'New project' })).toHaveCount(0)
  await expect(assignedLink(gus)).toHaveText(assigned(0))
  // Nor does the server show them more: not the open project, nor its work.
  const seen = (await (await gus.request.get(`/api/v1/workspaces/${o.ws}/projects`)).json()) as ProjectRecord[]
  expect(seen.map((p) => p.name)).toEqual(['Guest garden'])
  expect((await gus.request.get(`/api/v1/projects/${opened.id}/snapshot`)).status()).toBe(404)
  const members = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
  const gusId = members.find((p) => p.email === 'gus.garden@example.com')!.id

  // The owner gives them the work item: it is theirs at once, and they can change it.
  await projectList(mine).getByText('Guest garden', { exact: true }).click()
  await mine
    .locator('.board .card')
    .filter({ has: mine.getByText('Water the tomatoes', { exact: true }) })
    .getByRole('link')
    .click()
  const assignee = mine.getByRole('dialog').getByRole('combobox', { name: 'Assignee', exact: true })
  await assignee.selectOption({ label: 'Gus Garden' })
  await mine.keyboard.press('Escape')
  await expect(assignedLink(gus)).toHaveText(assigned(1))
  await assignedLink(gus).click()
  await gus.getByRole('main').getByRole('link').filter({ hasText: 'Water the tomatoes' }).click()
  const title = gus.getByRole('dialog').getByRole('textbox', { name: 'Title', exact: true })
  await expect(title).toBeEditable()
  await title.fill('Water the tomatoes twice')
  await title.press('Enter')
  await expect.poll(async () => (await call<TaskRecord>(o, 'GET', `/tasks/${item.id}`)).title).toBe(
    'Water the tomatoes twice',
  )
  await gus.keyboard.press('Escape')

  // Added to the shed as viewer, they see it at once and can only look; removed, it goes at once.
  await projectList(mine).getByText('Guest shed', { exact: true }).click()
  await mine.getByRole('navigation', { name: 'Project' }).getByRole('link', { name: 'Members & access' }).click()
  const people = mine.getByLabel('Person to add')
  await expect(people.locator('option', { hasText: 'Gus Garden' })).toHaveText('\u2068Gus Garden\u2069 (guest)')
  await people.selectOption(gusId)
  await mine.getByLabel('Role to add as').selectOption('viewer')
  await mine.getByRole('button', { name: 'Add to project' }).click()
  await expect(shown(gus)).toHaveText(['Guest garden', 'Guest shed'])
  await projectList(gus).getByText('Guest shed', { exact: true }).click()
  await expect(head(gus).getByText('You can view')).toBeVisible()
  await expect(gus.getByRole('button', { name: 'New work item' })).toBeDisabled()
  await mine.getByRole('button', { name: 'Remove Gus Garden from Guest shed' }).click()
  await expect(shown(gus)).toHaveText(['Guest garden'])
  await expect(gus.getByRole('heading', { name: '404 · Not found' })).toBeVisible()
  const left = await call<{ user_id: string }[]>(o, 'GET', `/projects/${shed.id}/members`)
  expect(left.map((m) => m.user_id)).not.toContain(gusId)

  // Deactivated, they are signed out at once, their open work goes back, and they can't sign in.
  await side(mine).getByRole('link', { name: /^Members/ }).click()
  const g = member(mine, 'Gus Garden')
  await g.deactivate.click()
  await expect(g.status).toHaveText('deactivated')
  await expect(gus.getByText(SIGNED_OUT)).toBeVisible()
  await expect.poll(async () => (await call<TaskRecord>(o, 'GET', `/tasks/${item.id}`)).assignee_id).toBeNull()
  await gus.getByLabel('Email').fill('gus.garden@example.com')
  await gus.getByLabel('Password').fill(PASSWORD)
  await gus.getByRole('button', { name: 'Sign in' }).click()
  await expect(gus.getByText('This account is deactivated. Ask an admin.')).toBeVisible()

  // Reactivated, they come back with a reset link and a new password, to the garden alone.
  await g.reactivate.click()
  await expect(g.status).toHaveText('active')
  // Their sessions ended for good: reactivating brings none back.
  await gus.reload()
  await expect(gus.getByRole('button', { name: 'Sign in' })).toBeVisible()
  await expect(greeting(gus)).toHaveCount(0)
  await g.reset.click()
  const reset = mine.getByRole('dialog', { name: 'Reset link for Gus Garden' })
  const resetLink = (await reset.locator('.box').textContent())!
  await reset.getByRole('button', { name: 'Done' }).click()
  await gus.goto(resetLink)
  await expect(gus.getByRole('heading', { name: 'Choose a new password' })).toBeVisible()
  await gus.getByLabel('New password (at least 10 characters)').fill(NEW_PASSWORD)
  await gus.getByRole('button', { name: 'Save and sign in' }).click()
  await expect(greeting(gus)).toContainText('Gus')
  await expect(connection(gus)).toContainText('Connected · guest')
  await expect(shown(gus)).toHaveText(['Guest garden'])
  await expect(assignedLink(gus)).toHaveText(assigned(0))
  // Still an editor there, where their change stayed.
  await projectList(gus).getByText('Guest garden', { exact: true }).click()
  await expect(head(gus).getByText('You can edit')).toBeVisible()
  await expect(gus.locator('.board .card').getByText('Water the tomatoes twice', { exact: true })).toBeVisible()
  // The new password is theirs from now on.
  await side(gus).getByRole('button', { name: 'Sign out' }).click()
  await signIn(gus, 'gus.garden@example.com', NEW_PASSWORD)
  await expect(shown(gus)).toHaveText(['Guest garden'])
  expect(problems).toEqual([])
  expect(theirs).toEqual([])
})
