// M6's settings on the web: Settings, a page of this browser's own, and the board's Display menu,
// which changes the same settings from the board; the List layout. Each choice is checked where it
// shows: the page's look, the board, where a new work item lands, where the app opens, and the
// browser's other tabs.
import { expect, test, type Locator, type Page } from './fixtures.ts'
import type { Me } from '../../src/lib/me.ts'
import { shortDate } from '../../src/lib/shell.ts'
import { call, owner } from './owner.ts'
import { OWNER } from './people.ts'
import { lanes, order, project, task } from './projects.ts'
import { connection, greeting, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1600, height: 900 } })

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const settingsLink = (page: Page) => sidebar(page).getByRole('link', { name: 'Settings', exact: true })
/** A choice among a setting's radio buttons, on Settings or in the Display menu. */
const choice = (where: Page | Locator, group: string, name: string) =>
  where.getByRole('radiogroup', { name: group, exact: true }).getByRole('radio', { name, exact: true })
/** What cards show, as check boxes. */
const field = (where: Page | Locator, name: string) =>
  where.getByRole('group', { name: 'Show on cards' }).getByRole('checkbox', { name, exact: true })
/** A lane of the board, or a section of the List: the same name either way. */
const lane = (page: Page, name: string) => page.getByRole('region', { name, exact: true })
const card = (l: Locator, title: string) => l.locator('.card').filter({ hasText: title })
const row = (l: Locator, title: string) => l.locator('.rows > li').filter({ hasText: title })
const displayButton = (page: Page) => page.getByRole('button', { name: 'Display', exact: true })
const display = (page: Page) => page.getByRole('dialog', { name: 'Display' })
const background = (page: Page) => page.evaluate(() => getComputedStyle(document.body).backgroundColor)
/** The theme color the browser takes now (an installed app's title bar): the one for the system's
 * light or dark. */
const themeColor = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')]
      .filter((meta) => meta.media === '' || matchMedia(meta.media).matches)
      .map((meta) => meta.content),
  )

async function openDisplay(page: Page): Promise<Locator> {
  await displayButton(page).click()
  await expect(display(page)).toBeVisible()
  return display(page)
}

test('Settings: each choice shows at once, in the browser’s other tabs too, and stays', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Tuning fork', 'TUNE')
  const ln = await lanes(o, p)
  // The API puts new work items on top unless told otherwise.
  await task(o, p, { title: 'Tune the strings', lane_id: ln.todo, on_top: false })
  await task(o, p, { title: 'Polish the bell', lane_id: ln.todo, on_top: false })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)

  // Beside the workspace's name; the page says whose settings these are.
  await settingsLink(page).click()
  await expect(page).toHaveURL(/\/w\/acme\/settings$/)
  await expect(settingsLink(page)).toHaveAttribute('aria-current', 'page')
  await expect(page.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible()
  await expect(page.getByText('In this browser only.', { exact: true })).toBeVisible()
  await expect(page).toHaveTitle('Settings · Acme')
  // Data (Import…) is the owner's and admins' (import.spec.ts).
  await expect(page.getByRole('heading', { level: 2 })).toHaveText(['General', 'Appearance', 'Board', 'Data'])

  // The defaults (M6's).
  await expect(choice(page, 'Open at launch', 'Home')).toBeChecked()
  await expect(choice(page, 'Add new work items to the', 'Bottom of the lane')).toBeChecked()
  await expect(choice(page, 'Theme', 'System')).toBeChecked()
  await expect(choice(page, 'Accent color', 'Indigo')).toBeChecked()
  await expect(choice(page, 'Card density', 'Comfortable')).toBeChecked()
  await expect(choice(page, 'Layout', 'Kanban')).toBeChecked()
  for (const name of ['Type and ID', 'Priority', 'Labels', 'Due date', 'Module']) {
    await expect(field(page, name)).toBeChecked()
  }
  await expect(page.getByRole('checkbox', { name: 'Show the Backlog as the first Kanban column' })).toBeChecked()
  await expect(choice(page, 'Done lanes show', 'All work items')).toBeChecked()

  // Another tab of this browser, on the board, follows each change without loading again.
  const other = await page.context().newPage()
  const otherProblems = await watch(other)
  await other.goto('/w/acme/p/TUNE')
  await expect(connection(other)).toContainText('Connected')
  await expect(card(lane(other, 'To Do'), 'Tune the strings')).toBeVisible()

  // System follows the device's light or dark mode; Light and Dark don't. The theme color (an
  // installed app's title bar) is the page's background each time.
  await expect.poll(() => themeColor(page)).toEqual(['#ffffff'])
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect.poll(() => background(page)).toBe('rgb(28, 28, 31)')
  await expect.poll(() => themeColor(page)).toEqual(['#1c1c1f'])
  await choice(page, 'Theme', 'Light').check()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light')
  await expect.poll(() => background(page)).toBe('rgb(255, 255, 255)')
  await expect.poll(() => themeColor(page)).toEqual(['#ffffff'])
  await page.emulateMedia({ colorScheme: 'light' })
  await choice(page, 'Theme', 'Dark').check()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await expect.poll(() => background(page)).toBe('rgb(28, 28, 31)')
  await expect.poll(() => themeColor(page)).toEqual(['#1c1c1f'])
  await expect(other.locator('html')).toHaveAttribute('data-theme', 'dark')
  await expect.poll(() => background(other)).toBe('rgb(28, 28, 31)')
  await expect.poll(() => themeColor(other)).toEqual(['#1c1c1f'])
  await choice(page, 'Theme', 'System').check()
  await expect(page.locator('html')).not.toHaveAttribute('data-theme')
  await expect.poll(() => background(page)).toBe('rgb(255, 255, 255)')
  await expect.poll(() => themeColor(page)).toEqual(['#ffffff'])
  await expect(other.locator('html')).not.toHaveAttribute('data-theme')
  await expect.poll(() => themeColor(other)).toEqual(['#ffffff'])

  // The accent: the open row's colors, made from it as the Mac app made them.
  await expect(settingsLink(page)).toHaveCSS('background-color', 'rgb(226, 225, 251)')
  await choice(page, 'Accent color', 'Green').check()
  await expect(settingsLink(page)).toHaveCSS('background-color', 'rgb(218, 238, 221)')
  await expect(settingsLink(page)).toHaveCSS('color', 'rgb(40, 134, 58)')
  const newItem = other.getByRole('button', { name: 'New work item' })
  await expect(newItem).toHaveCSS('background-color', 'rgb(47, 158, 68)')

  // Compact cards, on the other tab's board.
  const face = card(lane(other, 'To Do'), 'Tune the strings').locator('.open')
  await expect(face).toHaveCSS('padding-top', '8px')
  await choice(page, 'Card density', 'Compact').check()
  await expect(face).toHaveCSS('padding-top', '5px')
  await expect(face).toHaveCSS('padding-left', '8px')

  // The board's choices, on the other tab's board.
  await choice(page, 'Layout', 'List').check()
  await expect(other.locator('.list')).toBeVisible()
  await expect(other.locator('.board')).toHaveCount(0)
  await choice(page, 'Layout', 'Kanban').check()
  await expect(other.locator('.board')).toBeVisible()
  const id = card(lane(other, 'To Do'), 'Tune the strings').getByText('TUNE-1', { exact: true })
  await expect(id).toBeVisible()
  await field(page, 'Type and ID').uncheck()
  await expect(id).toHaveCount(0)
  await field(page, 'Type and ID').check()
  await expect(id).toBeVisible()
  const backlog = page.getByRole('checkbox', { name: 'Show the Backlog as the first Kanban column' })
  await expect(lane(other, 'Backlog')).toBeVisible()
  await backlog.uncheck()
  await expect(lane(other, 'Backlog')).toHaveCount(0)
  await backlog.check()
  await expect(lane(other, 'Backlog')).toBeVisible()
  await choice(page, 'Done lanes show', 'Last 30 days').check()

  // Each choice stays after the page loads again.
  await page.reload()
  await expect(connection(page)).toContainText('Connected')
  await expect(choice(page, 'Accent color', 'Green')).toBeChecked()
  await expect(choice(page, 'Card density', 'Compact')).toBeChecked()
  await expect(choice(page, 'Done lanes show', 'Last 30 days')).toBeChecked()
  await expect(choice(page, 'Theme', 'System')).toBeChecked()
  await expect(settingsLink(page)).toHaveCSS('background-color', 'rgb(218, 238, 221)')

  // New work items at the top of their lane, then at the bottom again: on the page and the server.
  await choice(page, 'Add new work items to the', 'Top of the lane').check()
  await other.bringToFront()
  await newItem.click()
  let dialog = other.getByRole('dialog', { name: 'New work item in Tuning fork' })
  await dialog.getByRole('textbox', { name: 'Title' }).fill('Tighten the pegs')
  await other.keyboard.press('Enter')
  await expect(dialog).toHaveCount(0)
  const todo = lane(other, 'To Do').locator('.card .ttl')
  await expect(todo).toHaveText(['Tighten the pegs', 'Tune the strings', 'Polish the bell'])
  await expect
    .poll(async () => (await order(o, p))['To Do'])
    .toEqual(['Tighten the pegs', 'Tune the strings', 'Polish the bell'])
  await choice(page, 'Add new work items to the', 'Bottom of the lane').check()
  await newItem.click()
  dialog = other.getByRole('dialog', { name: 'New work item in Tuning fork' })
  await dialog.getByRole('textbox', { name: 'Title' }).fill('Oil the hinges')
  await other.keyboard.press('Enter')
  await expect(todo).toHaveText(['Tighten the pegs', 'Tune the strings', 'Polish the bell', 'Oil the hinges'])
  await expect
    .poll(async () => (await order(o, p))['To Do'])
    .toEqual(['Tighten the pegs', 'Tune the strings', 'Polish the bell', 'Oil the hinges'])
  await other.close()

  // Open at launch: the project viewed last, when the app opens at Home.
  await choice(page, 'Open at launch', 'Last viewed project').check()
  await page.goto('/w/acme/p/TUNE/docs')
  await expect(page.getByRole('heading', { level: 1, name: 'Tuning fork' })).toBeVisible()
  await sidebar(page).getByRole('link', { name: 'Home', exact: true }).click()
  await expect(greeting(page)).toBeVisible()
  await page.reload()
  await expect(page).toHaveURL(/\/w\/acme\/p\/TUNE$/)
  await expect(card(lane(page, 'To Do'), 'Tune the strings')).toBeVisible()
  // In place of Home: Back goes where the person was before, not to Home.
  await page.goBack()
  await expect(page).toHaveURL(/\/w\/acme\/p\/TUNE\/docs$/)
  await expect(connection(page)).toContainText('Connected')
  // Home chosen once the app is open stays Home, and shows what changes on it.
  await sidebar(page).getByRole('link', { name: 'Home', exact: true }).click()
  await expect(greeting(page)).toBeVisible()
  const me = await call<Me>(o, 'GET', '/me')
  await task(o, p, { title: 'Wax the case', lane_id: ln.todo, assignee_id: me.user.id })
  await expect(page.getByRole('region', { name: 'Assigned to me' }).getByText('Wax the case')).toBeVisible()
  await expect(page).toHaveURL(/\/w\/acme$/)
  // An address that names a screen, or a work item, opens it, whatever the setting says.
  await page.goto('/w/acme/assigned')
  await expect(page.getByRole('heading', { level: 1, name: 'Assigned to me' })).toBeVisible()
  await page.goto('/w/acme?item=TUNE-1')
  await expect(page.getByRole('dialog', { name: /^TUNE-1 / })).toBeVisible()
  await expect(page).toHaveURL(/\/w\/acme\?item=TUNE-1$/)
  // Home, chosen again: the app opens at Home.
  await page.goto('/w/acme/settings')
  await choice(page, 'Open at launch', 'Home').check()
  await page.goto('/w/acme')
  await expect(greeting(page)).toBeVisible()
  await expect(page).toHaveURL(/\/w\/acme$/)

  expect(problems).toEqual([])
  expect(otherProblems).toEqual([])
})

/** A project as an OpenBoard export file: lanes of each status, labels, a module, and finished
 * work of a day, two weeks and three months ago. */
function doneWindows(now: number) {
  const day = 86_400_000
  const p = 'dwin-project'
  const lane = (id: string, name: string, status: string, sort_order: number) => ({
    id,
    project_id: p,
    name,
    status,
    sort_order,
  })
  const label = (id: string, name: string, color: string, sort_order: number) => ({
    id,
    project_id: p,
    name,
    color,
    sort_order,
  })
  const item = (number: number, lane_id: string, status: string, title: string, more: object = {}) => ({
    id: `dwin-task-${number}`,
    project_id: p,
    lane_id,
    number,
    title,
    status,
    sort_order: number,
    created_at: now - 100 * day,
    ...more,
  })
  return {
    format: 'openboard',
    version: 8,
    exported_at: now,
    projects: [{ id: p, name: 'Done windows', key: 'DWIN' }],
    lanes: [
      lane('dwin-backlog', 'Backlog', 'backlog', 0),
      lane('dwin-todo', 'To Do', 'todo', 1),
      lane('dwin-doing', 'In Progress', 'doing', 2),
      lane('dwin-done', 'Done', 'done', 3),
    ],
    labels: [
      label('dwin-brass', 'Brass', 'orange', 1),
      label('dwin-wood', 'Wood', 'green', 2),
      label('dwin-steel', 'Steel', 'blue', 3),
    ],
    modules: [{ id: 'dwin-tour', project_id: p, name: 'Spring tour', sort_order: 1 }],
    tasks: [
      item(1, 'dwin-backlog', 'backlog', 'Someday: a choir'),
      item(2, 'dwin-todo', 'todo', 'Ring the bell', {
        kind: 'bug',
        priority: 'urgent',
        due_date: '2026-12-24',
        label_ids: ['dwin-steel', 'dwin-brass', 'dwin-wood'],
        module_id: 'dwin-tour',
      }),
      item(3, 'dwin-done', 'done', 'Rang yesterday', { completed_at: now - day }),
      item(4, 'dwin-done', 'done', 'Rang last fortnight', { completed_at: now - 14 * day, priority: 'low' }),
      item(5, 'dwin-done', 'done', 'Rang last season', { completed_at: now - 90 * day, priority: 'low' }),
    ],
  }
}

test('the board’s Display menu: the layout, what cards show, the Backlog, density and how much of Done shows', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  await call(o, 'POST', `/workspaces/${o.ws}/import?mode=merge&visibility=open`, doneWindows(Date.now()))
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto('/w/acme/p/DWIN')
  const done = lane(page, 'Done')
  await expect(done.locator('.card .ttl')).toHaveText(['Rang yesterday', 'Rang last fortnight', 'Rang last season'])
  await expect(done.locator('.hid')).toHaveCount(0)

  // It opens with the keyboard on the layout chosen; Esc gives the keyboard back to its button.
  let menu = await openDisplay(page)
  await expect(displayButton(page)).toHaveAttribute('aria-expanded', 'true')
  await expect(choice(menu, 'Layout', 'Kanban')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(display(page)).toHaveCount(0)
  await expect(displayButton(page)).toBeFocused()
  await expect(displayButton(page)).toHaveAttribute('aria-expanded', 'false')

  // How much of Done shows: what the window hides is counted under the lane; the lane's count is
  // all its work.
  menu = await openDisplay(page)
  await choice(menu, 'Done lanes show', 'Last 30 days').check()
  await expect(done.locator('.card .ttl')).toHaveText(['Rang yesterday', 'Rang last fortnight'])
  await expect(done.locator('.hid')).toHaveText('1 older hidden · last 30 days shown')
  await expect(done.locator('h3 .cnt')).toHaveText('3')
  await choice(menu, 'Done lanes show', 'Last 7 days').check()
  await expect(done.locator('.card .ttl')).toHaveText(['Rang yesterday'])
  await expect(done.locator('.hid')).toHaveText('2 older hidden · last 7 days shown')

  // The Backlog column.
  await expect(lane(page, 'Backlog')).toBeVisible()
  await menu.getByRole('checkbox', { name: 'Backlog column' }).uncheck()
  await expect(lane(page, 'Backlog')).toHaveCount(0)
  await expect(page.locator('.board .lane h3 > span:first-child')).toHaveText(['To Do', 'In Progress', 'Done'])

  // What cards show: each field goes, and comes back.
  const bell = card(lane(page, 'To Do'), 'Ring the bell')
  const chips = {
    'Type and ID': bell.getByText('DWIN-2', { exact: true }),
    Priority: bell.getByRole('img', { name: 'Urgent priority' }),
    Labels: bell.locator('.chip').filter({ hasText: /^(Brass|Wood|Steel)$/ }),
    'Due date': bell.locator('.chip').filter({ hasText: shortDate('2026-12-24') }),
    Module: bell.locator('.chip').filter({ hasText: 'Spring tour' }),
  }
  await expect(chips.Labels).toHaveText(['Brass', 'Wood', 'Steel'])
  for (const [name, chip] of Object.entries(chips)) {
    await expect(chip, name).not.toHaveCount(0)
    await field(menu, name).uncheck()
    await expect(chip, name).toHaveCount(0)
  }
  await expect(bell.getByRole('img', { name: 'Bug' }), 'the type goes with the id').toHaveCount(0)
  await expect(bell.locator('.props')).toHaveCount(0)
  await expect(bell.locator('.top'), 'no row for the type, id and assignee').toHaveCount(0)
  await expect(bell.locator('.ttl')).toHaveText('Ring the bell')
  for (const [name, chip] of Object.entries(chips)) {
    await field(menu, name).check()
    await expect(chip, name).not.toHaveCount(0)
  }

  // Density.
  await expect(bell.locator('.open')).toHaveCSS('padding-top', '8px')
  await choice(menu, 'Density', 'Compact').check()
  await expect(bell.locator('.open')).toHaveCSS('padding-top', '5px')

  // A press elsewhere closes it, and so does the keyboard going on past it.
  await page.getByRole('heading', { level: 1, name: 'Done windows' }).click()
  await expect(display(page)).toHaveCount(0)
  menu = await openDisplay(page)
  await choice(menu, 'Done lanes show', 'Last 7 days').focus()
  await page.keyboard.press('Tab')
  await expect(display(page)).toHaveCount(0)
  // So does the window changing size, which would leave it beside nothing.
  menu = await openDisplay(page)
  await page.setViewportSize({ width: 1500, height: 900 })
  await expect(display(page)).toHaveCount(0)
  await page.setViewportSize({ width: 1600, height: 900 })

  // Settings shows the same settings.
  await settingsLink(page).click()
  await expect(choice(page, 'Done lanes show', 'Last 7 days')).toBeChecked()
  await expect(choice(page, 'Card density', 'Compact')).toBeChecked()
  await expect(page.getByRole('checkbox', { name: 'Show the Backlog as the first Kanban column' })).not.toBeChecked()
  await page.goBack()

  // The List: a section per lane, the Backlog too; no dragging.
  await expect(page.getByText('Drag cards between lanes.', { exact: true })).toBeVisible()
  menu = await openDisplay(page)
  await choice(menu, 'Layout', 'List').check()
  await expect(page.locator('.board')).toHaveCount(0)
  await expect(page.locator('.list section h3 > span:first-child')).toHaveText([
    'Backlog',
    'To Do',
    'In Progress',
    'Done',
  ])
  await expect(page.getByText('Drag cards between lanes.', { exact: true })).toHaveCount(0)
  // Rows as dense as cards, and as Settings show them.
  await expect(done.locator('.rows a').first()).toHaveCSS('min-height', '24px')
  const ring = row(lane(page, 'To Do'), 'Ring the bell')
  await expect(ring.getByText('DWIN-2', { exact: true })).toBeVisible()
  await field(menu, 'Type and ID').uncheck()
  await expect(ring.getByText('DWIN-2', { exact: true })).toHaveCount(0)
  await expect(ring.getByRole('img', { name: 'Bug' })).toHaveCount(0)
  await field(menu, 'Type and ID').check()
  await expect(ring.getByText('DWIN-2', { exact: true })).toBeVisible()
  await page.keyboard.press('Escape')
  // Done shows as much there, and counts what shows.
  await expect(done.locator('.rows .t')).toHaveText(['Rang yesterday'])
  await expect(done.locator('h3 .cnt')).toHaveText('1')
  await expect(done.locator('.hid')).toHaveText('2 older hidden · last 7 days shown')
  // What the window hides of what the filters let through is counted; a lane that only hides
  // work isn't empty.
  await page.getByRole('combobox', { name: 'Priority' }).selectOption({ label: 'Low' })
  await expect(done.locator('.rows > li')).toHaveCount(0)
  await expect(done.locator('.hid')).toHaveText('2 older hidden · last 7 days shown')
  await expect(done.getByText('No work items.', { exact: true })).toHaveCount(0)
  await expect(lane(page, 'To Do').getByText('No work items.', { exact: true })).toBeVisible()
  expect(problems).toEqual([])
})

test('the List: a row per work item as Settings show it, the lane’s count, and its + button', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Row house', 'ROWS')
  const ln = await lanes(o, p)
  const label = (name: string) => call(o, 'POST', `/projects/${p.id}/labels`, { name })
  const labels = [await label('Attic'), await label('Basement'), await label('Cellar')]
  await task(o, p, {
    title: 'Sweep the stairs',
    lane_id: ln.todo,
    kind: 'feature',
    priority: 'high',
    label_ids: labels.map((l) => l.id),
    notes: 'Bring a broom.',
  })
  const me = await call<Me>(o, 'GET', '/me')
  await task(o, p, { title: 'Paint the door', lane_id: ln.todo, on_top: false, assignee_id: me.user.id })
  await task(o, p, { title: 'Hang the bell', lane_id: ln.done })
  for (let i = 1; i <= 40; i++) await task(o, p, { title: `Swept room ${i}`, lane_id: ln.done, on_top: false })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto('/w/acme/p/ROWS')
  await expect(card(lane(page, 'To Do'), 'Sweep the stairs').getByRole('img', { name: 'Has notes' })).toBeVisible()

  // shift+L shows the board as a list, and again as Kanban. A card being dragged, which looks as
  // the cards do, is let go where it was.
  let menu = await openDisplay(page)
  // Without the type and id, a card's top row keeps its assignee.
  const paint = card(lane(page, 'To Do'), 'Paint the door')
  await expect(paint.getByText('ROWS-2', { exact: true })).toBeVisible()
  await field(menu, 'Type and ID').uncheck()
  await expect(paint.getByRole('img', { name: 'Maya Chen' })).toBeVisible()
  await expect(paint.getByText('ROWS-2', { exact: true })).toHaveCount(0)
  await expect(paint.getByRole('img', { name: 'Task' })).toHaveCount(0)
  await field(menu, 'Type and ID').check()
  await field(menu, 'Labels').uncheck()
  await page.keyboard.press('Escape')
  const stairs = card(lane(page, 'To Do'), 'Sweep the stairs').locator('.open')
  const box = (await stairs.boundingBox())!
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width / 2 + 8, box.y + box.height / 2 + 8, { steps: 2 })
  const lifted = page.locator('.lifted')
  await expect(lifted).toContainText('Sweep the stairs')
  await expect(lifted.locator('.chip.pri')).toHaveCount(1)
  await expect(lifted.locator('.chip').filter({ hasText: /^(Attic|Basement|Cellar)$/ })).toHaveCount(0)
  await page.mouse.move(box.x + box.width / 2 + 300, box.y + box.height / 2 + 8, { steps: 4 })
  await page.keyboard.press('Shift+L')
  await expect(lifted).toHaveCount(0)
  await page.mouse.up()
  menu = await openDisplay(page)
  await field(menu, 'Labels').check()
  await page.keyboard.press('Escape')
  const todo = lane(page, 'To Do')
  await expect(todo.locator('.rows .t')).toHaveText(['Sweep the stairs', 'Paint the door'])
  await expect(todo.locator('h3 .cnt')).toHaveText('2')

  // A row: type, id, title, then priority and two labels at most, as on a card.
  const sweep = row(todo, 'Sweep the stairs')
  await expect(sweep.getByRole('img', { name: 'Feature' })).toBeVisible()
  await expect(sweep.getByText('ROWS-1', { exact: true })).toBeVisible()
  await expect(sweep.getByRole('img', { name: 'High priority' })).toBeVisible()
  await expect(sweep.getByRole('img', { name: 'Has notes' }), 'a row leaves notes out').toHaveCount(0)
  const door = row(todo, 'Paint the door')
  await expect(door.getByRole('img', { name: 'Maya Chen' })).toBeVisible()
  await expect(door.locator('.props'), 'nothing to show').toHaveCount(0)
  await expect(sweep.locator('.chip').filter({ hasText: /^(Attic|Basement|Cellar)$/ })).toHaveText([
    'Attic',
    'Basement',
  ])
  // Finished work's titles are muted; an empty lane says so.
  await expect(row(lane(page, 'Done'), 'Hang the bell').locator('.t')).toHaveClass(/\bmuted\b/)
  await expect(sweep.locator('.t')).not.toHaveClass(/\bmuted\b/)
  await expect(lane(page, 'In Progress').getByText('No work items.', { exact: true })).toBeVisible()
  await expect(todo.getByText('No work items.', { exact: true })).toHaveCount(0)

  // Filters count what shows.
  await page.getByRole('combobox', { name: 'Priority' }).selectOption({ label: 'High' })
  await expect(todo.locator('.rows .t')).toHaveText(['Sweep the stairs'])
  await expect(todo.locator('h3 .cnt')).toHaveText('1')
  await expect(lane(page, 'Done').getByText('No work items.', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Clear filters' }).click()

  // A row opens its work item.
  await sweep.getByRole('link').click()
  await expect(page).toHaveURL(/\?item=ROWS-1$/)
  await expect(page.getByRole('dialog', { name: /^ROWS-1 / })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog', { name: /^ROWS-1 / })).toHaveCount(0)

  // + makes a work item in its lane, which shows where it went.
  await lane(page, 'In Progress').getByRole('button', { name: 'Add work item' }).click()
  const dialog = page.getByRole('dialog', { name: 'New work item in Row house' })
  await expect(dialog.getByRole('combobox', { name: 'Lane' })).toHaveValue(ln.doing)
  await dialog.getByRole('textbox', { name: 'Title' }).fill('Fix the latch')
  await page.keyboard.press('Enter')
  await expect(row(lane(page, 'In Progress'), 'Fix the latch')).toHaveClass(/\bflash\b/)
  await expect(lane(page, 'In Progress').getByText('No work items.', { exact: true })).toHaveCount(0)
  // At the bottom of a long section too.
  await lane(page, 'Done').getByRole('button', { name: 'Add work item' }).click()
  await dialog.getByRole('textbox', { name: 'Title' }).fill('Sweep the porch')
  await page.keyboard.press('Enter')
  await expect(row(lane(page, 'Done'), 'Sweep the porch')).toHaveClass(/\bflash\b/)
  await expect(row(lane(page, 'Done'), 'Sweep the porch')).toBeInViewport()
  // Offline, + says why it can't.
  const adds = page.getByRole('button', { name: 'Add work item' })
  await expect(adds).toHaveCount(4)
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  for (const add of await adds.all()) {
    await expect(add).toBeDisabled()
    await expect(add).toHaveAttribute('title', 'Offline: nothing can be changed until the connection is back.')
  }
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  for (const add of await adds.all()) await expect(add).toBeEnabled()
  // The drag let go moved nothing.
  expect((await order(o, p))['To Do']).toEqual(['Sweep the stairs', 'Paint the door'])

  // Kanban again, and the List stays chosen after the page loads again.
  await page.keyboard.press('Shift+L')
  await expect(card(lane(page, 'In Progress'), 'Fix the latch')).toBeVisible()
  await page.keyboard.press('Shift+L')
  await page.reload()
  await expect(row(lane(page, 'In Progress'), 'Fix the latch')).toBeVisible()
  expect(problems).toEqual([])

  // Someone who can only view the project has no + and nothing to drag, in either layout.
  await join(o, playwright, baseURL!, {
    name: 'Rowan Rowreader',
    email: 'rowan.rowreader@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const viewer = await signedIn(browser, 'rowan.rowreader@example.com')
  const viewerProblems = await watch(viewer)
  await viewer.goto('/w/acme/p/ROWS')
  await expect(card(lane(viewer, 'To Do'), 'Sweep the stairs')).toBeVisible()
  await expect(viewer.getByText("View only: cards can't be dragged.", { exact: true })).toBeVisible()
  await viewer.keyboard.press('Shift+L')
  await expect(row(lane(viewer, 'To Do'), 'Sweep the stairs')).toBeVisible()
  await expect(viewer.getByRole('button', { name: 'Add work item' })).toHaveCount(0)
  await expect(viewer.getByText("View only: cards can't be dragged.", { exact: true })).toHaveCount(0)
  expect(viewerProblems).toEqual([])
})
