// A project's Members & access tab (M3): open or private, everyone with what they can do and why,
// adding, changing and removing people (their pages follow at once), archiving and unarchiving.
// People who don't manage the project read it; offline, nothing changes.
import { expect, test, type Page } from '@playwright/test'
import type { ProjectMemberRecord } from '../../src/lib/types/ProjectMemberRecord.ts'
import type { ProjectRecord } from '../../src/lib/types/ProjectRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { project, type Made } from './projects.ts'
import { onOneLine } from './layout.ts'
import { connection, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1400, height: 900 } })

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'
const READ_ONLY = 'Only people who manage this project can change access.'
const GUEST_NOT_MANAGER = 'A guest can’t be a project manager. Added as editor.'
const VISIBILITY_NOTE =
  "Guests never see a project unless they're added here, open or not. Owner and admins always manage every project."
const ADD_NOTE =
  'Adding a guest here is how you restrict someone to this project. A guest can be editor or viewer, never manager.'

const projectList = (page: Page) => page.getByRole('list', { name: 'Projects' })
const toast = (page: Page, text: string) => page.locator('#toasts').getByRole('button', { name: text })
const head = (page: Page) => page.getByRole('main').locator('.head')

/** The tab's controls. */
function tab(page: Page) {
  return {
    open: page.getByRole('radio', { name: 'Open: every member can see and edit' }),
    private: page.getByRole('radio', { name: 'Private: only the people below' }),
    person: page.getByLabel('Person to add'),
    role: page.getByLabel('Role to add as'),
    add: page.getByRole('button', { name: 'Add to project' }),
    archive: page.getByRole('button', { name: /^(Archive project|Unarchive project)$/ }),
    readOnly: page.getByText(READ_ONLY),
  }
}

/** A person's row in the tab of the project named `projectName`, and its cells. */
function row(page: Page, name: string, projectName: string) {
  const tr = page.getByRole('row').filter({ has: page.getByText(name, { exact: true }) })
  const cells = tr.getByRole('cell')
  return {
    tr,
    workspaceRole: cells.nth(1),
    why: cells.nth(2),
    role: tr.getByRole('combobox', { name: `Project role of ${name}` }),
    result: cells.nth(4),
    remove: tr.getByRole('button', { name: `Remove ${name} from ${projectName}` }),
  }
}

async function openAccess(page: Page, name: string) {
  await projectList(page).getByText(name, { exact: true }).click()
  await page.getByRole('navigation', { name: 'Project' }).getByRole('link', { name: 'Members & access' }).click()
  await expect(page.getByRole('heading', { name: 'People and what they can do' })).toBeVisible()
  await expect(page).toHaveTitle(`Members & access · ${name} · Acme`)
}

async function roleIn(o: Owner, p: Made, user: string) {
  return (await call<ProjectMemberRecord[]>(o, 'GET', `/projects/${p.id}/members`)).find((m) => m.user_id === user)
    ?.role
}

test('a manager adds, changes and removes people, and their pages follow at once', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Access private', 'ACCP', 'private')
  const elsewhere = await project(o, 'Access elsewhere', 'ACCE', 'private')
  const ana = await join(o, playwright, baseURL!, { name: 'Ana Access', email: 'ana.access@example.com' })
  const gil = await join(o, playwright, baseURL!, {
    name: 'Gil Access',
    email: 'gil.access@example.com',
    role: 'guest',
    projects: [{ project_id: elsewhere.id, role: 'viewer' }],
  })
  const ivy = await join(o, playwright, baseURL!, { name: 'Ivy Access', email: 'ivy.access@example.com' })
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)
  const anas = await signedIn(browser, ana.email)
  const gils = await signedIn(browser, gil.email)
  await openAccess(mine, 'Access private')
  const t = tab(mine)
  await expect(mine.getByText(VISIBILITY_NOTE)).toBeVisible()
  await expect(mine.getByText(ADD_NOTE)).toBeVisible()

  // Everyone, with what they can do and why: nobody but the owner and admins is in a new private
  // project.
  await expect(t.private).toBeChecked()
  await expect(t.open).not.toBeChecked()
  const maya = row(mine, OWNER.name, 'Access private')
  await expect(maya.workspaceRole).toHaveText('owner')
  await expect(maya.why).toHaveText('Workspace owner')
  await expect(maya.result).toHaveText('manage')
  await expect(maya.tr.getByRole('combobox')).toHaveCount(0)
  await expect(maya.tr.getByRole('button')).toHaveCount(0)
  const a = row(mine, 'Ana Access', 'Access private')
  await expect(a.workspaceRole).toHaveText('member')
  await expect(a.why).toHaveText('Member, not added')
  await expect(a.result).toHaveText('none')
  await expect(a.tr).toHaveCSS('opacity', '0.6')
  const g = row(mine, 'Gil Access', 'Access private')
  await expect(g.why).toHaveText('Guest, not added')
  await expect(g.result).toHaveText('none')
  await expect(maya.tr).toHaveCSS('opacity', '1')

  // The owner and admins manage every project already, so they aren't offered.
  await expect(t.person.locator('option', { hasText: OWNER.name })).toHaveCount(0)
  await expect(t.person.locator(`option[value="${ana.id}"]`)).toHaveText(`\u2068Ana Access\u2069 (member)`)
  await expect(t.role).toHaveValue('editor')
  await expect(t.role.locator('option')).toHaveText(['editor', 'viewer', 'manager'])

  // Added as viewer, Ana sees the project at once, and can only view it.
  await t.person.selectOption(ana.id)
  await t.role.selectOption('viewer')
  await t.add.click()
  await expect(a.role).toHaveValue('viewer')
  await expect(a.why).toHaveText('Project role')
  await expect(a.result).toHaveText('view')
  await expect(a.tr).toHaveCSS('opacity', '1')
  await expect(t.person.locator(`option[value="${ana.id}"]`), 'no longer offered').toHaveCount(0)
  await expect(t.role, 'the role stays for the next person').toHaveValue('viewer')
  await expect(t.add).toBeFocused()
  await expect(projectList(anas).getByText('Access private', { exact: true })).toBeVisible()
  expect(await roleIn(o, p, ana.id)).toBe('viewer')
  await projectList(anas).getByText('Access private', { exact: true }).click()
  await expect(head(anas).getByText('You can view')).toBeVisible()
  await expect(anas.getByRole('button', { name: 'New work item' })).toBeDisabled()

  // Made an editor, Ana can add work at once.
  await expect(a.role.locator('option')).toHaveText(['manager', 'editor', 'viewer'])
  await a.role.selectOption('editor')
  await expect(a.result).toHaveText('edit')
  await expect(head(anas).getByText('You can edit')).toBeVisible()
  await expect(anas.getByRole('button', { name: 'New work item' })).toBeEnabled()
  await expect.poll(() => roleIn(o, p, ana.id)).toBe('editor')

  // A guest is never a manager: picked as one, Gil is added as editor, and told so.
  await t.person.selectOption(gil.id)
  await t.role.selectOption('manager')
  await t.add.click()
  await expect(toast(mine, GUEST_NOT_MANAGER)).toBeVisible()
  await expect(g.role).toHaveValue('editor')
  await expect(g.role.locator('option[value="manager"]')).toBeDisabled()
  await expect(a.role.locator('option[value="manager"]')).toBeEnabled()
  await expect(projectList(gils).getByText('Access private', { exact: true })).toBeVisible()
  await expect.poll(() => roleIn(o, p, gil.id)).toBe('editor')

  // The role picked stays, and only guests are kept from managing: Ivy, a member, is a manager.
  await expect(t.role).toHaveValue('manager')
  await t.person.selectOption(ivy.id)
  await t.add.click()
  const i = row(mine, 'Ivy Access', 'Access private')
  await expect(i.role).toHaveValue('manager')
  await expect.poll(() => roleIn(o, p, ivy.id)).toBe('manager')

  // Removed, they stay listed without a role, and the project leaves their page at once. The
  // keyboard goes to the next Remove, else the one before, else to the add row.
  await a.remove.click()
  await expect(a.role).toHaveCount(0)
  await expect(a.why).toHaveText('Member, not added')
  await expect(a.result).toHaveText('none')
  await expect(g.remove).toBeFocused()
  await expect(anas.getByRole('heading', { name: '404 · Not found' })).toBeVisible()
  await expect(projectList(anas).getByText('Access private', { exact: true })).toHaveCount(0)
  await i.remove.click()
  await expect(g.remove).toBeFocused()
  await g.remove.click()
  await expect(g.why).toHaveText('Guest, not added')
  await expect(t.person).toBeFocused()
  await expect(projectList(gils).getByText('Access private', { exact: true })).toHaveCount(0)
  await expect.poll(() => roleIn(o, p, ana.id)).toBeUndefined()
  // Whoever was added last isn't kept: the first person who can be added shows.
  await expect(t.person).toHaveValue((await t.person.locator('option').first().getAttribute('value'))!)
  await expect(t.person).not.toHaveValue(gil.id)
  expect(problems).toEqual([])
})

test('a private project shows only to the people in it, an open one to every member', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Access open', 'ACCO')
  await project(o, 'Access next door', 'ACCN')
  const mo = await join(o, playwright, baseURL!, { name: 'Mo Visible', email: 'mo.visible@example.com' })
  // Offered before Mo, so a tab that starts over doesn't show Mo first.
  await join(o, playwright, baseURL!, { name: 'Abe Visible', email: 'abe.visible@example.com' })
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)
  const mos = await signedIn(browser, mo.email)
  await openAccess(mine, 'Access open')
  const t = tab(mine)
  const m = row(mine, 'Mo Visible', 'Access open')
  await expect(t.open).toBeChecked()
  await expect(head(mine).getByText('Open to all members')).toBeVisible()
  await expect(m.why).toHaveText('Member, open project')
  await expect(m.result).toHaveText('edit')
  await expect(projectList(mos).getByText('Access open', { exact: true })).toBeVisible()

  await t.private.check()
  await expect(head(mine).locator('.chip', { hasText: 'Private' })).toBeVisible()
  await expect(m.why).toHaveText('Member, not added')
  await expect(m.result).toHaveText('none')
  await expect(projectList(mos).getByText('Access open', { exact: true })).toHaveCount(0)
  await expect.poll(async () => (await call<ProjectRecord>(o, 'GET', `/projects/${p.id}`)).visibility).toBe('private')

  await t.open.check()
  await expect(head(mine).getByText('Open to all members')).toBeVisible()
  await expect(m.result).toHaveText('edit')
  await expect(projectList(mos).getByText('Access open', { exact: true })).toBeVisible()
  await expect.poll(async () => (await call<ProjectRecord>(o, 'GET', `/projects/${p.id}`)).visibility).toBe('open')

  // Someone picked in the add row stays with this project: another one's starts over, also when
  // the page goes straight from one tab to the other (two steps back in the history menu).
  await openAccess(mine, 'Access next door')
  await openAccess(mine, 'Access open')
  await t.person.selectOption(mo.id)
  await t.role.selectOption('viewer')
  await mine.evaluate(() => history.go(-2))
  await expect(mine).toHaveTitle('Members & access · Access next door · Acme')
  await expect(t.person).toHaveValue((await t.person.locator('option').first().getAttribute('value'))!)
  await expect(t.person).not.toHaveValue(mo.id)
  await expect(t.role).toHaveValue('editor')
  expect(problems).toEqual([])
})

test('archived, a project is read-only for its editors until a manager unarchives it', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Access archive', 'ACCA')
  const ed = await join(o, playwright, baseURL!, { name: 'Ed Archive', email: 'ed.archive@example.com' })
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)
  const eds = await signedIn(browser, ed.email)
  await openAccess(mine, 'Access archive')
  await projectList(eds).getByText('Access archive', { exact: true }).click()
  await expect(eds.getByRole('button', { name: 'New work item' })).toBeEnabled()
  const t = tab(mine)
  const e = row(mine, 'Ed Archive', 'Access archive')
  await expect(e.result).toHaveText('edit')

  await t.archive.click()
  await expect(t.archive).toHaveText('Unarchive project')
  await expect(t.archive).toBeFocused()
  await expect(head(mine).getByText('Archived: read-only')).toBeVisible()
  await expect(e.result).toHaveText('view')
  // It moves to the end of the sidebar, marked archived.
  await expect(projectList(mine).getByRole('link', { name: /Access archive\s*archived/ })).toBeVisible()
  await expect(head(eds).getByText('You can view')).toBeVisible()
  await expect(eds.getByRole('button', { name: 'New work item' })).toBeDisabled()
  await expect.poll(async () => (await call<ProjectRecord>(o, 'GET', `/projects/${p.id}`)).archived_at).not.toBeNull()

  await t.archive.click()
  await expect(t.archive).toHaveText('Archive project')
  await expect(head(mine).getByText('Archived: read-only')).toHaveCount(0)
  await expect(e.result).toHaveText('edit')
  await expect(eds.getByRole('button', { name: 'New work item' })).toBeEnabled()
  await expect.poll(async () => (await call<ProjectRecord>(o, 'GET', `/projects/${p.id}`)).archived_at).toBeNull()
  expect(problems).toEqual([])
})

test('people who don’t manage the project read the tab; a project manager changes it', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Access readers', 'ACCR', 'private')
  const lead = await join(o, playwright, baseURL!, { name: 'Lea Lead', email: 'lea.lead@example.com' })
  const reader = await join(o, playwright, baseURL!, { name: 'Rob Reader', email: 'rob.reader@example.com' })
  const outsider = await join(o, playwright, baseURL!, { name: 'Oli Outside', email: 'oli.outside@example.com' })
  const guest = await join(o, playwright, baseURL!, {
    name: 'Gwen Reader',
    email: 'gwen.reader@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  await call(o, 'PUT', `/projects/${p.id}/members/${lead.id}`, { role: 'manager' })
  await call(o, 'PUT', `/projects/${p.id}/members/${reader.id}`, { role: 'editor' })

  // An editor reads: nothing can be changed, and the tab says who can.
  const robs = await signedIn(browser, reader.email)
  const problems = await watch(robs)
  await openAccess(robs, 'Access readers')
  const t = tab(robs)
  await expect(t.private).toBeDisabled()
  await expect(t.open).toBeDisabled()
  await expect(row(robs, 'Lea Lead', 'Access readers').role).toBeDisabled()
  await expect(row(robs, 'Lea Lead', 'Access readers').role).toHaveValue('manager')
  await expect(robs.getByRole('button', { name: /^Remove / })).toHaveCount(0)
  await expect(t.person).toHaveCount(0)
  await expect(t.archive).toHaveCount(0)
  await expect(t.readOnly).toBeVisible()
  await expect(row(robs, 'Rob Reader', 'Access readers').result).toHaveText('edit')

  // A guest sees only the owner, admins and the people who share a project with them.
  const gwens = await signedIn(browser, guest.email)
  await openAccess(gwens, 'Access readers')
  await expect(row(gwens, 'Lea Lead', 'Access readers').tr).toBeVisible()
  await expect(row(gwens, OWNER.name, 'Access readers').tr).toBeVisible()
  await expect(row(gwens, 'Gwen Reader', 'Access readers').result).toHaveText('view')
  await expect(row(gwens, 'Oli Outside', 'Access readers').tr).toHaveCount(0)
  await expect(tab(gwens).readOnly).toBeVisible()

  // A member who manages the project changes it like the owner.
  const leas = await signedIn(browser, lead.email)
  await openAccess(leas, 'Access readers')
  const l = tab(leas)
  await expect(l.private).toBeEnabled()
  await expect(l.readOnly).toHaveCount(0)
  await l.person.selectOption(outsider.id)
  await l.add.click()
  await expect(row(leas, 'Oli Outside', 'Access readers').role).toHaveValue('editor')
  await expect(row(robs, 'Oli Outside', 'Access readers').why).toHaveText('Project role')
  await expect(l.archive).toHaveText('Archive project')
  await expect.poll(() => roleIn(o, p, outsider.id)).toBe('editor')
  expect(problems).toEqual([])
})

test('offline, the tab changes nothing and says why', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Access offline', 'ACCF')
  const off = await join(o, playwright, baseURL!, { name: 'Ola Offline', email: 'ola.offline@example.com' })
  await call(o, 'PUT', `/projects/${p.id}/members/${off.id}`, { role: 'viewer' })
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)
  await openAccess(mine, 'Access offline')
  const t = tab(mine)
  const ola = row(mine, 'Ola Offline', 'Access offline')
  const controls = [t.open, t.private, ola.role, ola.remove, t.person, t.role, t.add, t.archive]

  await mine.context().setOffline(true)
  await expect(connection(mine)).not.toContainText('Connected')
  for (const control of controls) await expect(control).toBeDisabled()
  for (const control of [ola.role, ola.remove, t.person, t.role, t.add, t.archive]) {
    await expect(control).toHaveAttribute('title', OFFLINE)
  }
  for (const radio of [t.open, t.private]) {
    await expect(mine.locator('label', { has: radio })).toHaveAttribute('title', OFFLINE)
  }
  // Were a choice made anyway, nothing is sent, the page says why, and the radios go back.
  await t.private.evaluate((radio: HTMLInputElement) => (radio.disabled = false))
  await t.private.click()
  await expect(toast(mine, OFFLINE)).toBeVisible()
  await expect(t.open).toBeChecked()
  await expect(t.private).not.toBeChecked()
  await ola.role.evaluate((select: HTMLSelectElement) => (select.disabled = false))
  await ola.role.selectOption('editor')
  await expect(ola.role).toHaveValue('viewer')

  await mine.context().setOffline(false)
  await expect(connection(mine)).toContainText('Connected')
  for (const control of controls) await expect(control).toBeEnabled()
  await expect(t.add).not.toHaveAttribute('title')
  expect((await call<ProjectRecord>(o, 'GET', `/projects/${p.id}`)).visibility).toBe('open')
  expect(await roleIn(o, p, off.id)).toBe('viewer')
  expect(problems).toEqual([])
})

test('each person shows on one line, their initials then their whole name, however little room the table has', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Access narrow', 'ACCW', 'private')
  const wendell = await join(o, playwright, baseURL!, {
    name: 'Wendell Widecolumn',
    email: 'wendell.widecolumn@example.com',
  })
  await call(o, 'PUT', `/projects/${p.id}/members/${wendell.id}`, { role: 'editor' })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await openAccess(page, 'Access narrow')
  const people = page.getByRole('main').locator('tbody tr > td:first-child')
  await expect(people.getByText('Wendell Widecolumn', { exact: true })).toBeVisible()
  await onOneLine(people)
  // A narrow window leaves the table less room than its columns want: the reasons wrap, not the names.
  await page.setViewportSize({ width: 800, height: 900 })
  await onOneLine(people)
  expect(problems).toEqual([])
})
