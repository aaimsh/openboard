// M6's Overview tab on the web: a project's numbers, progress by status, what is due soon and what
// was finished last, each lane, open work per person, and each label's and module's done of all,
// as they change; a label or module opening the board filtered by it; modules pinned from here.
import { expect, test, type Locator, type Page } from '@playwright/test'
import type { Me } from '../../src/lib/me.ts'
import { addDays, localDate } from '../../src/lib/state/time.ts'
import { call, owner } from './owner.ts'
import { OWNER } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { connection, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1400, height: 1000 } })

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'

const card = (page: Page, name: string) => page.getByRole('region', { name, exact: true })
const tabs = (page: Page) => page.getByRole('navigation', { name: 'Project' })
/** The rows of a card that lists names with a number (Per lane, Labels, Modules). */
const names = (where: Locator) => where.locator('li .t')
const numbers = (where: Locator) => where.locator('li .n')
const bar = (where: Locator, name: string) => where.locator('li').filter({ hasText: name }).locator('.bar i')
const person = (page: Page, name: string) => card(page, 'Open work per person').locator('li').filter({ hasText: name })

test('the Overview: numbers, progress, what is due and done, each lane, each person, labels and modules, as they change', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Signal tower', 'SIGT', 'private')
  await call(o, 'PATCH', `/projects/${p.id}`, { notes: 'Keeps the coast lit.\nOpen from dusk to dawn.' })
  const ln = await lanes(o, p)
  const label = (name: string, color: string) => call(o, 'POST', `/projects/${p.id}/labels`, { name, color })
  const lamp = await label('Lamp', 'red')
  const lens = await label('Lens', 'blue')
  await label('Unused', 'green')
  const night = await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'Night watch' })
  await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'Day shift' })
  const lior = await join(o, playwright, baseURL!, {
    name: 'Lior Lamplighter',
    email: 'lior.lamplighter@example.com',
    projects: [{ project_id: p.id, role: 'editor' }],
  })
  await join(o, playwright, baseURL!, {
    name: 'Gale Gazer',
    email: 'gale.gazer@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const me = await call<Me>(o, 'GET', '/me')
  const today = localDate()
  const make = (title: string, lane_id: string, more: object = {}) =>
    task(o, p, { title, lane_id, on_top: false, ...more })
  await make('Order new wicks', ln.backlog)
  await make('Wind the clock', ln.todo, { due_date: addDays(today, 3), assignee_id: me.user.id, label_ids: [lamp.id] })
  const rail = await make('Paint the rail', ln.todo, {
    due_date: addDays(today, -1),
    assignee_id: lior.id,
    label_ids: [lamp.id, lens.id],
    module_id: night.id,
  })
  await make('Polish the lens', ln.doing, { assignee_id: me.user.id, label_ids: [lens.id], module_id: night.id })
  await make('Refill the oil', ln.done, { label_ids: [lamp.id], module_id: night.id })
  await make('Log the ships', ln.done)
  await make('Far away', ln.todo, { due_date: addDays(today, 30) })
  const old = await make('Old logbook', ln.todo)
  await call(o, 'POST', `/tasks/${old.id}/archive`)

  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto('/w/acme/p/SIGT')
  // The second tab, after the board; 2 opens it.
  await expect(tabs(page).getByRole('link')).toHaveText([
    'Board',
    'Overview',
    'Docs',
    'Archive',
    'Labels and modules',
    'Members & access',
  ])
  await page.keyboard.press('2')
  await expect(page).toHaveURL(/\/w\/acme\/p\/SIGT\/overview$/)
  await expect(tabs(page).getByRole('link', { name: 'Overview' })).toHaveAttribute('aria-current', 'page')
  await expect(page).toHaveTitle('Overview · Signal tower · Acme')

  // The description, as written; then the numbers of the work items that are not archived.
  const about = page.locator('.about')
  await expect(about).toBeVisible()
  expect(await about.innerText()).toBe('Keeps the coast lit.\nOpen from dusk to dawn.')
  await expect(page.locator('.stats dt')).toHaveText(['Open', 'In progress', 'Overdue', 'Done'])
  await expect(page.locator('.stats dd')).toHaveText(['5', '1', '1', '2'])

  // Progress by status: done, in progress, to do and backlog, each its share of the bar.
  const progress = card(page, 'Progress')
  await expect(progress.locator('.parts i')).toHaveClass([
    /\bst-done\b/,
    /\bst-doing\b/,
    /\bst-todo\b/,
    /\bst-backlog\b/,
  ])
  const widths = await progress.locator('.parts i').evaluateAll((parts) => parts.map((i) => i.style.width))
  expect(widths.map((w) => parseFloat(w).toFixed(1))).toEqual(['28.6', '14.3', '42.9', '14.3'])
  await expect(progress.locator('.legend span')).toHaveText(['Done 2', 'In progress 1', 'To do 3', 'Backlog 1'])
  await expect(progress.locator('.pct')).toHaveText('29% done')

  // Due within 7 days, overdue too, soonest first; finished, last finished first.
  await expect(card(page, 'Due soon').locator('.li .t')).toHaveText(['Paint the rail', 'Wind the clock'])
  await expect(card(page, 'Recently completed').locator('.li .t')).toHaveText(['Log the ships', 'Refill the oil'])

  // Each lane; open work per person, of the people who can be assigned.
  const perLane = card(page, 'Per lane')
  await expect(names(perLane)).toHaveText(['Backlog', 'To Do', 'In Progress', 'Done'])
  await expect(numbers(perLane)).toHaveText(['1', '3', '1', '2'])
  await expect(bar(perLane, 'To Do')).toHaveAttribute('style', /width: 42\.857/)
  await expect(person(page, 'Maya Chen').locator('.cnt')).toHaveText('2')
  await expect(person(page, 'Lior Lamplighter').locator('.cnt')).toHaveText('1')
  await expect(person(page, 'Gale Gazer'), 'a viewer can’t be assigned').toHaveCount(0)
  await expect(card(page, 'Open work per person')).toContainText(
    'Only people who can edit this project can be assigned.',
  )

  // Each label's and module's done of all.
  const labels = card(page, 'Labels')
  await expect(names(labels)).toHaveText(['Lamp', 'Lens', 'Unused'])
  await expect(numbers(labels)).toHaveText(['1/3', '0/2', '0/0'])
  await expect(bar(labels, 'Lamp')).toHaveAttribute('style', /width: 33\.33/)
  await expect(bar(labels, 'Unused')).toHaveAttribute('style', /width: 0%/)
  const modules = card(page, 'Modules')
  await expect(names(modules)).toHaveText(['Night watch', 'Day shift'])
  await expect(numbers(modules)).toHaveText(['1/3', '0/0'])

  // What changes shows at once: finished, the rail is no longer due, overdue or Lior's.
  await call(o, 'POST', `/tasks/${rail.id}/move`, { lane_id: ln.done })
  await expect(page.locator('.stats dd')).toHaveText(['4', '1', '0', '3'])
  await expect(progress.locator('.pct')).toHaveText('43% done')
  await expect(card(page, 'Due soon').locator('.li .t')).toHaveText(['Wind the clock'])
  await expect(card(page, 'Recently completed').locator('.li .t').first()).toHaveText('Paint the rail')
  await expect(person(page, 'Lior Lamplighter').locator('.cnt')).toHaveText('0')
  await expect(numbers(labels)).toHaveText(['2/3', '1/2', '0/0'])
  await expect(numbers(modules)).toHaveText(['2/3', '0/0'])

  // A label opens the board filtered by it; a module, by it alone. Opened in a new tab, the board
  // here stays as it was.
  const [other] = await Promise.all([
    page.context().waitForEvent('page'),
    labels.getByRole('link', { name: /^Lamp/ }).click({ modifiers: ['ControlOrMeta'] }),
  ])
  await other.close()
  await expect(page).toHaveURL(/\/w\/acme\/p\/SIGT\/overview$/)
  await page.keyboard.press('1')
  await expect(page.getByRole('combobox', { name: 'Label' })).toHaveValue('')
  await page.keyboard.press('2')
  await labels.getByRole('link', { name: /^Lamp/ }).click()
  await expect(page).toHaveURL(/\/w\/acme\/p\/SIGT$/)
  await expect(page.getByRole('combobox', { name: 'Label' })).toHaveValue(lamp.id)
  await expect(page.getByRole('region', { name: 'To Do', exact: true }).locator('.card .ttl')).toHaveText([
    'Wind the clock',
  ])
  await page.goBack()
  await modules.getByRole('link', { name: /^Night watch/ }).click()
  await expect(page.getByRole('combobox', { name: 'Module' })).toHaveValue(night.id)
  await expect(page.getByRole('combobox', { name: 'Label' })).toHaveValue('')
  await expect(page.getByRole('region', { name: 'In Progress', exact: true }).locator('.card .ttl')).toHaveText([
    'Polish the lens',
  ])
  await page.getByRole('button', { name: 'Clear filters' }).click()

  // A module pinned here is pinned on Labels and modules and on Pinned, and stays; Unpin.
  await page.keyboard.press('2')
  await expect(modules.getByRole('button', { name: 'Pin Night watch' })).toHaveText('Pin')
  await modules.getByRole('button', { name: 'Pin Night watch' }).click()
  await expect(modules.getByRole('button', { name: 'Unpin Night watch' })).toBeEnabled()
  await expect(modules.getByRole('button', { name: 'Unpin Night watch' })).toHaveText('Unpin')
  await page.keyboard.press('5')
  await expect(page.getByRole('button', { name: 'Unpin Night watch' })).toBeVisible()
  await page.goto('/w/acme/pinned')
  await expect(page.getByText('Module: Night watch')).toBeVisible()
  await page.goto('/w/acme/p/SIGT/overview')
  await expect(modules.getByRole('button', { name: 'Unpin Night watch' })).toBeEnabled()
  await modules.getByRole('button', { name: 'Unpin Night watch' }).click()
  await expect(modules.getByRole('button', { name: 'Pin Night watch' })).toBeEnabled()
  await page.reload()
  await expect(modules.getByRole('button', { name: 'Pin Night watch' })).toBeEnabled()

  // Offline, pins wait for the connection, and the button says why.
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  const pinDay = modules.getByRole('button', { name: 'Pin Day shift' })
  await expect(pinDay).toBeDisabled()
  await expect(pinDay).toHaveAttribute('title', OFFLINE)
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(pinDay).toBeEnabled()
  expect(problems).toEqual([])

  // Someone who can only view the project sees it all, and pins modules for themselves.
  const gale = await signedIn(browser, 'gale.gazer@example.com')
  const galeProblems = await watch(gale)
  await gale.goto('/w/acme/p/SIGT/overview')
  await expect(gale.locator('.stats dd')).toHaveText(['4', '1', '0', '3'])
  await card(gale, 'Modules').getByRole('button', { name: 'Pin Day shift' }).click()
  await expect(card(gale, 'Modules').getByRole('button', { name: 'Unpin Day shift' })).toBeEnabled()
  await expect(pinDay, 'pins are each person’s own').toBeVisible()
  expect(galeProblems).toEqual([])
})

test('an empty project’s Overview, and what it offers whoever can make labels and modules', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Empty shed', 'ESHD')
  await join(o, playwright, baseURL!, {
    name: 'Sable Seeonly',
    email: 'sable.seeonly@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto('/w/acme/p/ESHD/overview')

  await expect(page.locator('.about')).toHaveText('No description.')
  await expect(page.locator('.stats dd')).toHaveText(['0', '0', '0', '0'])
  const progress = card(page, 'Progress')
  await expect(progress.locator('.parts i')).toHaveCount(0)
  await expect(progress.locator('.legend span')).toHaveText(['Done 0', 'In progress 0', 'To do 0', 'Backlog 0'])
  await expect(progress.locator('.pct')).toHaveText('0% done')
  await expect(card(page, 'Due soon')).toContainText('Nothing due in the next 7 days.')
  await expect(card(page, 'Recently completed')).toContainText('Nothing finished yet.')
  await expect(numbers(card(page, 'Per lane'))).toHaveText(['0', '0', '0', '0'])
  await expect(bar(card(page, 'Per lane'), 'Done')).toHaveAttribute('style', /width: 0%/)

  // No labels or modules yet: who can edit the project is offered to make some.
  await expect(card(page, 'Labels')).toContainText('No labels yet.')
  await expect(card(page, 'Modules')).toContainText('No modules yet.')
  await expect(card(page, 'Modules').getByRole('link', { name: 'New Module…' })).toBeVisible()
  // Links drawn as buttons look like buttons: not underlined, in the text's color.
  const ink = await page.getByRole('main').evaluate((e) => getComputedStyle(e).color)
  for (const name of ['New Module…', 'Add Labels…']) {
    await expect(page.getByRole('link', { name }), name).toHaveCSS('text-decoration-line', 'none')
    await expect(page.getByRole('link', { name }), name).toHaveCSS('color', ink)
  }
  await card(page, 'Labels').getByRole('link', { name: 'Add Labels…' }).click()
  await expect(page).toHaveURL(/\/w\/acme\/p\/ESHD\/labels$/)
  expect(problems).toEqual([])

  // Someone who can only view it isn't.
  const sable = await signedIn(browser, 'sable.seeonly@example.com')
  const sableProblems = await watch(sable)
  await sable.goto('/w/acme/p/ESHD/overview')
  await expect(card(sable, 'Labels')).toContainText('No labels yet.')
  await expect(sable.getByRole('link', { name: 'Add Labels…' })).toHaveCount(0)
  await expect(sable.getByRole('link', { name: 'New Module…' })).toHaveCount(0)
  expect(sableProblems).toEqual([])
})
