// The board: its lanes and cards, the filters, dragging cards with a mouse and with a finger, and
// adding work items. A drag is checked where it ends up: what the page asked the server, what the
// server keeps, and what someone else's page shows.
import { expect, test, type Locator, type Page } from '@playwright/test'
import type { Me } from '../../src/lib/me.ts'
import { shortDate } from '../../src/lib/shell.ts'
import { addDays, localDate } from '../../src/lib/state/time.ts'
import { call, owner } from './owner.ts'
import { OWNER } from './people.ts'
import { lanes, order, project, task } from './projects.ts'
import { connection, join, signIn, signedIn } from './team.ts'
import { watch } from './watch.ts'

// Wide enough for a new project's four lanes side by side.
test.use({ viewport: { width: 1600, height: 900 } })

type Point = { x: number; y: number }
type Move = { id: string; body: unknown }

const board = (page: Page) => page.locator('.board')
/** A lane, by its name. */
const lane = (page: Page, name: string) => page.getByRole('region', { name, exact: true })
/** The titles of the cards a lane shows, in order. */
const titles = (l: Locator) => l.locator('.card .ttl')
/** A card on the board (not the lifted one), by its title. */
const card = (page: Page, title: string) =>
  board(page)
    .locator('.card')
    .filter({ has: page.getByText(title, { exact: true }) })

/** The moves the page asks the server for, as it sends them. */
function moves(page: Page): Move[] {
  const sent: Move[] = []
  page.on('request', (r) => {
    const move = /^\/api\/v1\/tasks\/([^/]+)\/move$/.exec(new URL(r.url()).pathname)
    if (r.method() === 'POST' && move !== null) sent.push({ id: move[1]!, body: r.postDataJSON() })
  })
  return sent
}

/** Two frames: what the page does on the next frame has been done. */
async function frames(page: Page) {
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
}

/** Where to let go of `dragged` for it to land at `index` among the cards `l` shows without it:
 * just inside the top of the card there now, or the bottom of the last one. Measured before the
 * drag starts, so the cards after the dragged one in its own lane are moved up into its place. */
async function spot(l: Locator, index: number, dragged: Locator): Promise<Point> {
  const id = await dragged.getAttribute('data-task')
  const lb = (await l.boundingBox())!
  const { gap, top, cards } = await l.locator('.cards').evaluate((list) => {
    const box = list.getBoundingClientRect()
    return {
      gap: parseFloat(getComputedStyle(list).rowGap) || 0,
      top: box.top,
      cards: [...list.querySelectorAll<HTMLElement>('[data-task]')].map((c) => {
        const r = c.getBoundingClientRect()
        return { id: c.dataset.task, top: r.top, height: r.height }
      }),
    }
  })
  const tops: { top: number; height: number }[] = []
  let shift = 0
  for (const c of cards) {
    if (c.id === id) shift = c.height + gap
    else tops.push({ top: c.top - shift, height: c.height })
  }
  const x = lb.x + lb.width / 2
  if (tops.length === 0) return { x, y: top + 20 }
  if (index < tops.length) return { x, y: tops[index]!.top + 4 }
  const last = tops[tops.length - 1]!
  return { x, y: last.top + last.height - 4 }
}

/** Where the slot is among what a lane shows, or -1. */
function slotAt(l: Locator): Promise<number> {
  return l
    .locator('.cards > li')
    .evaluateAll((items) =>
      items.filter((i) => !i.classList.contains('away')).findIndex((i) => i.classList.contains('slot')),
    )
}

/** Presses on a card with the mouse and moves it far enough to lift it. */
async function lift(page: Page, c: Locator) {
  const box = (await c.boundingBox())!
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width / 2 + 8, box.y + box.height / 2 + 8, { steps: 2 })
  await expect(page.locator('.lifted')).toBeVisible()
}

/** The lifted card has glided into place and gone, and every card shows. */
async function landed(page: Page) {
  await expect(page.locator('.lifted')).toHaveCount(0)
  await expect(board(page).locator('.away, .landing, .slot')).toHaveCount(0)
}

/** Drags a card with the mouse to `index` in lane `to`, sees the slot open there, and lets go. */
async function drag(page: Page, title: string, to: string, index: number) {
  const target = await spot(lane(page, to), index, card(page, title))
  await lift(page, card(page, title))
  await page.mouse.move(target.x, target.y, { steps: 8 })
  await expect.poll(() => slotAt(lane(page, to))).toBe(index)
  await page.mouse.up()
  await landed(page)
}

test('the board shows its lanes with their counts, and on each card what the prototype shows', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const hana = await join(o, playwright, baseURL!, { name: 'Hana Board', email: 'hana.board@example.com' })
  const p = await project(o, 'Board look', 'LOOKS')
  const ln = await lanes(o, p)
  await call(o, 'PATCH', `/lanes/${ln.doing}`, { name: 'Ordered' })
  const design = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Design', color: 'pink' })
  const content = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Content', color: 'teal' })
  const kit = await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'Launch kit' })
  const today = localDate()
  const plain = await task(o, p, { title: 'Plain card', lane_id: ln.todo, on_top: false })
  await task(o, p, {
    title: 'Busy card',
    lane_id: ln.todo,
    on_top: false,
    kind: 'bug',
    priority: 'urgent',
    label_ids: [content.id, design.id],
    due_date: addDays(today, -1),
    module_id: kit.id,
    notes: 'Two coats',
    assignee_id: hana.id,
  })
  await task(o, p, { title: 'Finished late', lane_id: ln.done, due_date: addDays(today, -3) })

  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto('/w/acme/p/LOOKS')
  await expect(page.locator('.lane h3')).toHaveText(['Backlog 0', 'To Do 2', 'Ordered In Progress 0', 'Done 1'])
  await expect(page.locator('.lane .st'), 'a lane named for its status doesn’t say it twice').toHaveCount(1)
  await expect(page.getByText('Drag cards between lanes.')).toBeVisible()
  await expect(titles(lane(page, 'To Do'))).toHaveText(['Plain card', 'Busy card'])

  const bare = card(page, 'Plain card')
  await expect(bare.getByRole('img', { name: 'Task' })).toBeVisible()
  await expect(bare.locator('.top')).toHaveText('LOOKS-1')
  await expect(bare.locator('.props')).toHaveCount(0)

  const busy = card(page, 'Busy card')
  await expect(busy.getByRole('img', { name: 'Bug' })).toBeVisible()
  await expect(busy.getByRole('img', { name: 'Hana Board' })).toHaveText('HB')
  // Priority, the labels in their project's order, the due date, the module, and that it has notes.
  const late = shortDate(addDays(today, -1))
  await expect(busy.locator('.props .chip')).toHaveText(['!!', 'Design', 'Content', late, 'Launch kit', ''])
  await expect(busy.getByRole('img', { name: 'Urgent priority' })).toHaveText('!!')
  await expect(busy.locator('.chip', { hasText: late })).toHaveClass(/\blate\b/)
  await expect(busy.locator('.chip', { hasText: late })).toHaveAttribute('title', 'Overdue')
  await expect(busy.getByTitle('Module')).toHaveText('Launch kit')
  await expect(busy.getByRole('img', { name: 'Has notes' })).toBeVisible()
  // Finished work is never late.
  const finished = card(page, 'Finished late').locator('.chip')
  await expect(finished).not.toHaveClass(/\blate\b/)
  await expect(finished).toHaveAttribute('title', 'Due')

  // What others change shows at once: a label on a card, a label's name, a lane's name.
  await call(o, 'PATCH', `/tasks/${plain.id}`, { label_ids: [design.id] })
  await expect(bare.locator('.props .chip')).toHaveText(['Design'])
  await call(o, 'PATCH', `/labels/${design.id}`, { name: 'Visual' })
  await expect(bare.locator('.props .chip')).toHaveText(['Visual'])
  await expect(busy.locator('.props .chip').nth(1)).toHaveText('Visual')
  // A label moved in the project's order moves on the cards, which keep their labels as they were.
  await call(o, 'POST', `/labels/${content.id}/move`, { before: design.id })
  await expect(busy.locator('.props .chip')).toHaveText(['!!', 'Content', 'Visual', late, 'Launch kit', ''])
  await call(o, 'PATCH', `/lanes/${ln.todo}`, { name: 'Next up' })
  await expect(lane(page, 'Next up').locator('h3')).toHaveText('Next up To Do 2')
  expect(problems).toEqual([])
})

test('the filters narrow the cards, and each project keeps its own while the person goes elsewhere', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const me = await call<Me>(o, 'GET', '/me')
  const hana = await join(o, playwright, baseURL!, { name: 'Hana Filter', email: 'hana.filter@example.com' })
  const p = await project(o, 'Filter run', 'FILT')
  const other = await project(o, 'Other run', 'OTHR')
  const ln = await lanes(o, p)
  const red = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Red', color: 'red' })
  const blue = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Blue', color: 'blue' })
  const alpha = await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'Alpha' })
  const beta = await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'Beta' })
  const todo = { lane_id: ln.todo, on_top: false }
  const mine = await task(o, p, {
    ...todo,
    title: 'Mine urgent',
    assignee_id: me.user.id,
    priority: 'urgent',
    label_ids: [red.id],
    module_id: alpha.id,
  })
  const theirs = await task(o, p, {
    ...todo,
    title: 'Theirs high',
    assignee_id: hana.id,
    priority: 'high',
    label_ids: [blue.id],
    module_id: beta.id,
  })
  await task(o, p, { ...todo, title: 'Nobody low', priority: 'low' })
  const done = await task(o, p, { title: 'Mine done', lane_id: ln.done, assignee_id: me.user.id })
  await task(o, other, { title: 'Elsewhere' })

  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = moves(page)
  await page.goto('/w/acme/p/FILT')
  const shown = board(page).locator('.card .ttl')
  const all = ['Mine urgent', 'Theirs high', 'Nobody low', 'Mine done']
  await expect(shown).toHaveText(all)
  const clear = page.getByRole('button', { name: 'Clear filters' })
  await expect(clear).toHaveCount(0)
  const [assignee, label, module, priority] = ['Assignee', 'Label', 'Module', 'Priority'].map((name) =>
    page.getByRole('combobox', { name }),
  ) as [Locator, Locator, Locator, Locator]
  await expect(assignee.locator('option').first()).toHaveText('Anyone')
  await expect(assignee.locator('option').nth(1)).toHaveText('Me')
  await expect(assignee.locator('option').nth(2)).toHaveText('Unassigned')
  await expect(label.locator('option')).toHaveText(['Any label', 'Red', 'Blue'])
  await expect(module.locator('option')).toHaveText(['Any module', 'Alpha', 'Beta'])
  await expect(priority.locator('option')).toHaveText([
    'Any priority',
    'Urgent',
    'High',
    'Medium',
    'Low',
    'No priority',
  ])

  await assignee.selectOption({ label: 'Me' })
  await expect(shown).toHaveText(['Mine urgent', 'Mine done'])
  await expect(lane(page, 'To Do').locator('h3'), 'a lane counts all its cards').toHaveText('To Do 3')
  await expect(clear).toBeVisible()
  await assignee.selectOption({ label: 'Unassigned' })
  await expect(shown).toHaveText(['Nobody low'])
  await assignee.selectOption({ label: 'Hana Filter' })
  await expect(shown).toHaveText(['Theirs high'])
  await assignee.selectOption({ label: 'Anyone' })
  await label.selectOption({ label: 'Blue' })
  await expect(shown).toHaveText(['Theirs high'])
  await label.selectOption({ label: 'Any label' })
  await module.selectOption({ label: 'Alpha' })
  await expect(shown).toHaveText(['Mine urgent'])
  await module.selectOption({ label: 'Any module' })
  await priority.selectOption({ label: 'Low' })
  await expect(shown).toHaveText(['Nobody low'])
  // Together, each one must hold.
  await assignee.selectOption({ label: 'Me' })
  await expect(shown).toHaveCount(0)
  await priority.selectOption({ label: 'Urgent' })
  await expect(shown).toHaveText(['Mine urgent'])

  // Another project has filters of its own, and coming back finds these as they were.
  const sidebar = page.getByRole('navigation', { name: 'Workspace' })
  await sidebar.getByRole('link', { name: 'Other run' }).click()
  await expect(shown).toHaveText(['Elsewhere'])
  await expect(assignee).toHaveValue('anyone')
  await expect(priority).toHaveValue('')
  await expect(clear).toHaveCount(0)
  await sidebar.getByRole('link', { name: 'Filter run' }).click()
  await expect(assignee).toHaveValue('me')
  await expect(shown).toHaveText(['Mine urgent'])

  // What someone else changes shows through the filter.
  await call(o, 'PATCH', `/tasks/${theirs.id}`, { assignee_id: me.user.id, priority: 'urgent' })
  await expect(shown).toHaveText(['Mine urgent', 'Theirs high'])

  // A card dragged while some are hidden goes next to the ones shown: here before Mine urgent.
  await priority.selectOption({ label: 'Any priority' })
  await expect(shown).toHaveText(['Mine urgent', 'Theirs high', 'Mine done'])
  await drag(page, 'Mine done', 'To Do', 0)
  await expect.poll(() => sent.length).toBe(1)
  expect(sent[0]).toEqual({ id: done.id, body: { lane_id: ln.todo, after: null, before: mine.id } })
  await expect
    .poll(() => order(o, p))
    .toMatchObject({ 'To Do': ['Mine done', 'Mine urgent', 'Theirs high', 'Nobody low'], Done: [] })

  // Clear filters shows them all; a label that goes away stops filtering.
  await clear.click()
  await expect(shown).toHaveText(['Mine done', 'Mine urgent', 'Theirs high', 'Nobody low'])
  await expect(clear).toHaveCount(0)
  await label.selectOption({ label: 'Red' })
  await expect(shown).toHaveText(['Mine urgent'])
  await call(o, 'DELETE', `/labels/${red.id}`)
  await expect(shown).toHaveCount(4)
  await expect(label).toHaveValue('')
  await expect(clear).toHaveCount(0)
  expect(problems).toEqual([])
})

test('a card dragged with the mouse moves at once, between lanes, in a lane or to an empty one; others see it', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const dana = await join(o, playwright, baseURL!, { name: 'Dana Drag', email: 'dana.drag@example.com' })
  const p = await project(o, 'Drag run', 'DRAG')
  const ln = await lanes(o, p)
  const id: Record<string, string> = {}
  for (const [title, l] of [
    ['One', ln.todo],
    ['Two', ln.todo],
    ['Three', ln.todo],
    ['Four', ln.doing],
  ] as const) {
    id[title] = (await task(o, p, { title, lane_id: l, on_top: false })).id
  }
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = moves(page)
  await page.goto('/w/acme/p/DRAG')
  const theirs = await signedIn(browser, dana.email)
  await theirs.goto('/w/acme/p/DRAG')
  await expect(titles(lane(theirs, 'To Do'))).toHaveText(['One', 'Two', 'Three'])

  // Lifted, the card leaves its lane, follows the pointer, and the lane under it opens a slot.
  const one = card(page, 'One')
  const target = await spot(lane(page, 'In Progress'), 1, one)
  await lift(page, one)
  await expect(page.locator('.lifted')).toContainText('One')
  await expect(page.locator('.lifted')).toContainText('DRAG-1')
  await expect(one).toBeHidden()
  await page.mouse.move(target.x, target.y, { steps: 8 })
  await expect.poll(() => slotAt(lane(page, 'In Progress'))).toBe(1)
  await expect(lane(page, 'To Do').locator('.slot')).toHaveCount(0)
  const lifted = (await page.locator('.lifted').boundingBox())!
  expect(Math.abs(lifted.x + lifted.width / 2 - target.x), 'the card stays under the pointer').toBeLessThan(40)
  await page.mouse.up()
  await landed(page)
  await expect(titles(lane(page, 'In Progress'))).toHaveText(['Four', 'One'])
  await expect(titles(lane(page, 'To Do'))).toHaveText(['Two', 'Three'])
  await expect(lane(page, 'To Do').locator('h3')).toHaveText('To Do 2')
  await expect.poll(() => sent.length).toBe(1)
  expect(sent[0]).toEqual({ id: id.One, body: { lane_id: ln.doing, after: id.Four, before: null } })
  await expect(titles(lane(theirs, 'In Progress'))).toHaveText(['Four', 'One'])

  // Up its own lane, to the top.
  await drag(page, 'Three', 'To Do', 0)
  await expect(titles(lane(page, 'To Do'))).toHaveText(['Three', 'Two'])
  // To an empty lane.
  await drag(page, 'Two', 'Done', 0)
  await expect(titles(lane(page, 'Done'))).toHaveText(['Two'])
  // Down its own lane, past the next card.
  await drag(page, 'Four', 'In Progress', 1)
  await expect(titles(lane(page, 'In Progress'))).toHaveText(['One', 'Four'])
  await expect.poll(() => sent.length).toBe(4)
  expect(sent.slice(1)).toEqual([
    { id: id.Three, body: { lane_id: ln.todo, after: null, before: id.Two } },
    { id: id.Two, body: { lane_id: ln.done, after: null, before: null } },
    { id: id.Four, body: { lane_id: ln.doing, after: id.One, before: null } },
  ])
  const now = { Backlog: [], 'To Do': ['Three'], 'In Progress': ['One', 'Four'], Done: ['Two'] }
  await expect.poll(() => order(o, p)).toEqual(now)
  for (const [name, list] of Object.entries(now)) await expect(titles(lane(theirs, name))).toHaveText(list)

  // Let go where it was, and nothing is asked: the next move is the next thing sent.
  await drag(page, 'One', 'In Progress', 0)
  await drag(page, 'Three', 'Backlog', 0)
  await expect.poll(() => sent.length).toBe(5)
  expect(sent[4]).toEqual({ id: id.Three, body: { lane_id: ln.backlog, after: null, before: null } })
  expect(problems).toEqual([])
})

test('a drag can be called off: Escape, letting go away from the lanes, or the card going meanwhile', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Call off', 'CALL')
  const ln = await lanes(o, p)
  const stay = await task(o, p, { title: 'Stay put', lane_id: ln.todo, on_top: false })
  await task(o, p, { title: 'Neighbour', lane_id: ln.todo, on_top: false })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = moves(page)
  await page.goto('/w/acme/p/CALL')
  const todo = lane(page, 'To Do')
  const done = await spot(lane(page, 'Done'), 0, card(page, 'Stay put'))

  // Escape: the card goes home, and letting go after does nothing.
  await lift(page, card(page, 'Stay put'))
  await page.mouse.move(done.x, done.y, { steps: 5 })
  await expect(lane(page, 'Done').locator('.slot')).toHaveCount(1)
  await page.keyboard.press('Escape')
  await landed(page)
  await page.mouse.up()
  await expect(titles(todo)).toHaveText(['Stay put', 'Neighbour'])

  // Let go over the project's name, away from every lane.
  await lift(page, card(page, 'Stay put'))
  const away = (await page.getByRole('heading', { level: 1, name: 'Call off' }).boundingBox())!
  await page.mouse.move(away.x + away.width / 2, away.y + away.height / 2, { steps: 5 })
  await frames(page)
  await expect(board(page).locator('.slot')).toHaveCount(0)
  await page.mouse.up()
  await landed(page)
  await expect(titles(todo)).toHaveText(['Stay put', 'Neighbour'])

  // Someone archives the card while it is lifted: the drag ends, and letting go does nothing.
  await lift(page, card(page, 'Stay put'))
  await page.mouse.move(done.x, done.y, { steps: 5 })
  await call(o, 'POST', `/tasks/${stay.id}/archive`)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await page.mouse.up()
  await expect(titles(todo)).toHaveText(['Neighbour'])
  await expect(titles(lane(page, 'Done'))).toHaveCount(0)

  // A right-click, or a press with Shift held, doesn't lift a card.
  const box = (await card(page, 'Neighbour').boundingBox())!
  for (const shift of [false, true]) {
    await page.mouse.move(box.x + 20, box.y + 20)
    if (shift) await page.keyboard.down('Shift')
    await page.mouse.down({ button: shift ? 'left' : 'right' })
    await page.mouse.move(done.x, done.y, { steps: 5 })
    await frames(page)
    await expect(page.locator('.lifted')).toHaveCount(0)
    await page.mouse.up({ button: shift ? 'left' : 'right' })
    if (shift) await page.keyboard.up('Shift')
  }
  await expect.poll(() => order(o, p)).toEqual({ Backlog: [], 'To Do': ['Neighbour'], 'In Progress': [], Done: [] })
  expect(sent).toEqual([])
  expect(problems).toEqual([])
})

test('someone who can only view a project sees its board, but can’t drag or add', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Look only', 'LOOK', 'private')
  const ln = await lanes(o, p)
  await task(o, p, { title: 'Read me', lane_id: ln.todo })
  const vera = await join(o, playwright, baseURL!, {
    name: 'Vera Viewer',
    email: 'vera.viewer@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const page = await signedIn(browser, vera.email)
  const problems = await watch(page)
  const sent = moves(page)
  await page.goto('/w/acme/p/LOOK')
  await expect(page.getByText("View only: cards can't be dragged.")).toBeVisible()
  await expect(page.getByText('Drag cards between lanes.')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Add work item' })).toHaveCount(0)
  const add = page.getByRole('button', { name: 'New work item' })
  await expect(add).toBeDisabled()
  await expect(add).toHaveAttribute('title', 'You can view this project, not edit it')

  const read = card(page, 'Read me')
  await expect(read).not.toHaveAttribute('data-drag')
  const box = (await read.boundingBox())!
  await page.mouse.move(box.x + 20, box.y + 20)
  await page.mouse.down()
  await page.mouse.move(box.x + 400, box.y + 40, { steps: 6 })
  await frames(page)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await page.mouse.up()
  await expect(titles(lane(page, 'To Do'))).toHaveText(['Read me'])

  // The filters are theirs to use.
  await page.getByRole('combobox', { name: 'Priority' }).selectOption({ label: 'Urgent' })
  await expect(board(page).locator('.card')).toHaveCount(0)
  expect(sent).toEqual([])
  expect(problems).toEqual([])
})

test('a move the server refuses goes back, and the person is told why', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Refused', 'REFU')
  const ln = await lanes(o, p)
  await task(o, p, { title: 'Contested', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page, [401, 409])
  await page.goto('/w/acme/p/REFU')
  // The server's answer waits until the card has been seen in its new lane.
  let answer!: () => void
  const answered = new Promise<void>((done) => (answer = done))
  await page.route('**/api/v1/tasks/*/move', async (route) => {
    await answered
    await route.fulfill({
      status: 409,
      json: { error: { code: 'conflict', message: 'Someone moved it first. Try again.' } },
    })
  })

  await drag(page, 'Contested', 'Done', 0)
  await expect(titles(lane(page, 'Done'))).toHaveText(['Contested'])
  answer()
  await expect(page.getByRole('button', { name: 'Someone moved it first. Try again.' })).toBeVisible()
  await expect(titles(lane(page, 'To Do'))).toHaveText(['Contested'])
  await expect(titles(lane(page, 'Done'))).toHaveCount(0)
  expect(await order(o, p)).toEqual({ Backlog: [], 'To Do': ['Contested'], 'In Progress': [], Done: [] })
  expect(problems).toEqual([])
})

test('Add work item makes an item at the bottom of its lane, and the dialog keeps the keyboard', async ({
  browser,
  browserName,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const hana = await join(o, playwright, baseURL!, { name: 'Hana Adder', email: 'hana.adder@example.com' })
  const p = await project(o, 'Adder', 'ADDER')
  const ln = await lanes(o, p)
  await task(o, p, { title: 'Already here', lane_id: ln.doing })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto('/w/acme/p/ADDER')

  const doing = lane(page, 'In Progress')
  const addHere = doing.getByRole('button', { name: 'Add work item' })
  await addHere.click()
  const dialog = page.getByRole('dialog', { name: 'New work item in Adder' })
  const title = dialog.getByRole('textbox', { name: 'Title' })
  const choice = (name: string) => dialog.getByRole('combobox', { name })
  const notes = dialog.getByLabel('Notes')
  const due = dialog.getByLabel('Due')
  await expect(title).toBeFocused()
  await expect(choice('Lane')).toHaveValue(ln.doing)
  await expect(choice('Type')).toHaveValue('task')
  await expect(choice('Priority')).toHaveValue('none')
  await expect(choice('Assignee')).toHaveValue('')
  await expect(page.getByRole('main'), 'the page under it is out of reach').toHaveAttribute('inert', '')

  // Return without a title says what is missing; the dialog stays.
  await title.fill('   ')
  await title.press('Enter')
  await expect(dialog.getByRole('alert')).toHaveText('A work item needs a title.')

  const tomorrow = addDays(localDate(), 1)
  const created = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith(`/projects/${p.id}/tasks`))
  await title.fill('  Fresh paint ')
  await notes.fill('Two coats')
  await choice('Type').selectOption({ label: 'Bug' })
  await choice('Priority').selectOption({ label: 'High' })
  await choice('Assignee').selectOption({ label: 'Hana Adder' })
  await due.fill(tomorrow)
  await title.press('Enter')
  const body = (await created).postDataJSON() as { id: string }
  expect(body).toEqual({
    id: expect.stringMatching(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/),
    lane_id: ln.doing,
    title: 'Fresh paint',
    notes: 'Two coats',
    kind: 'bug',
    priority: 'high',
    due_date: tomorrow,
    module_id: null,
    label_ids: [],
    assignee_id: hana.id,
    on_top: false,
  })
  await expect(dialog).toHaveCount(0)
  await expect(addHere, 'the keyboard goes back where it was').toBeFocused()
  await expect(titles(doing)).toHaveText(['Already here', 'Fresh paint'])
  const fresh = card(page, 'Fresh paint')
  await expect(fresh, 'it shows where it went').toHaveClass(/\bflash\b/)
  await expect(fresh.locator('.top .mono')).toHaveText('ADDER-2')
  await expect(fresh.getByRole('img', { name: 'Hana Adder' })).toBeVisible()
  await expect(fresh).not.toHaveClass(/\bflash\b/)
  await expect.poll(() => call(o, 'GET', `/tasks/${body.id}`)).toMatchObject({ number: 2, lane_id: ln.doing })

  // The head's button starts in the first To Do lane. Escape, Cancel, the close button and a click
  // beside the sheet each close it, and the keyboard goes back to the button.
  const head = page.getByRole('button', { name: 'New work item' })
  for (const close of [
    () => page.keyboard.press('Escape'),
    () => dialog.getByRole('button', { name: 'Cancel' }).click(),
    () => dialog.getByRole('button', { name: 'Close' }).click(),
    () => page.mouse.click(8, 8),
  ]) {
    await head.click()
    await expect(choice('Lane')).toHaveValue(ln.todo)
    await title.fill('Not this one')
    await close()
    await expect(dialog).toHaveCount(0)
    await expect(head).toBeFocused()
  }

  // A due date only partly typed is pointed out (Chromium's date field takes the keys).
  await head.click()
  await title.fill('Half a date')
  if (browserName === 'chromium') {
    await due.pressSequentially('12')
    await title.press('Enter')
    await expect(dialog.getByRole('alert')).toHaveText('Finish the due date, or clear it.')
    await due.fill('')
  }
  // In the notes, Return is a new line and Ctrl-Return (Cmd-Return on a Mac) creates.
  await notes.press('Enter')
  await expect(dialog).toBeVisible()
  await notes.press('ControlOrMeta+Enter')
  await expect(dialog).toHaveCount(0)
  await expect(titles(lane(page, 'To Do'))).toHaveText(['Half a date'])
  await expect
    .poll(() => order(o, p))
    .toEqual({ Backlog: [], 'To Do': ['Half a date'], 'In Progress': ['Already here', 'Fresh paint'], Done: [] })
  expect(problems).toEqual([])
})

test('offline, cards can’t be dragged or added, and the dialog keeps what was typed', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Off grid', 'OFFG')
  const ln = await lanes(o, p)
  const grounded = await task(o, p, { title: 'Grounded', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = moves(page)
  await page.goto('/w/acme/p/OFFG')
  await expect(connection(page)).toContainText('Connected')
  const offline = 'Offline: nothing can be changed until the connection is back.'

  // The connection goes in the middle of a drag: the card goes home.
  await lift(page, card(page, 'Grounded'))
  const done = await lane(page, 'Done').boundingBox()
  await page.mouse.move(done!.x + 100, done!.y + 60, { steps: 5 })
  await page.context().setOffline(true)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await page.mouse.up()
  await expect(titles(lane(page, 'To Do'))).toHaveText(['Grounded'])

  const head = page.getByRole('button', { name: 'New work item' })
  await expect(head).toBeDisabled()
  await expect(head).toHaveAttribute('title', offline)
  await expect(page.getByRole('button', { name: 'Add work item' })).toHaveCount(4)
  for (const add of await page.getByRole('button', { name: 'Add work item' }).all()) await expect(add).toBeDisabled()
  await expect(page.getByText('Drag cards between lanes.')).toHaveCount(0)
  await expect(card(page, 'Grounded')).not.toHaveAttribute('data-drag')

  // Back online, a dialog open when the connection goes again keeps what was typed.
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(card(page, 'Grounded')).toHaveAttribute('data-drag', '')
  await head.click()
  const dialog = page.getByRole('dialog', { name: 'New work item in Off grid' })
  const title = dialog.getByRole('textbox', { name: 'Title' })
  await title.fill('Typed while away')
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await title.press('Enter')
  await expect(page.getByRole('button', { name: offline })).toBeVisible()
  await expect(dialog).toBeVisible()
  await expect(title).toHaveValue('Typed while away')
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await title.press('Enter')
  await expect(dialog).toHaveCount(0)
  await expect(titles(lane(page, 'To Do'))).toHaveText(['Grounded', 'Typed while away'])

  await drag(page, 'Grounded', 'Done', 0)
  await expect.poll(() => sent.length).toBe(1)
  expect(sent[0]).toEqual({ id: grounded.id, body: { lane_id: ln.done, after: null, before: null } })
  expect(problems).toEqual([])
})

test('a finger holds a card a moment to drag it; a quick swipe doesn’t', async ({
  browser,
  browserName,
  playwright,
  baseURL,
}) => {
  test.skip(browserName !== 'chromium', 'touches the screen through Chromium')
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Touch run', 'TOUCH')
  const ln = await lanes(o, p)
  const held = await task(o, p, { title: 'Hold me', lane_id: ln.todo })
  const page = await (await browser.newContext({ hasTouch: true })).newPage()
  await page.goto('/')
  await signIn(page, OWNER.email)
  const problems = await watch(page)
  const sent = moves(page)
  await page.goto('/w/acme/p/TOUCH')
  const cdp = await page.context().newCDPSession(page)
  const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', at?: Point) =>
    cdp.send('Input.dispatchTouchEvent', { type, touchPoints: at === undefined ? [] : [at] })
  const box = (await card(page, 'Hold me').boundingBox())!
  const at = { x: box.x + box.width / 2, y: box.y + box.height / 2 }
  const target = await spot(lane(page, 'Done'), 0, card(page, 'Hold me'))

  // A finger that slides before the moment is up is the page's, not a drag, however long it stays;
  // nor a tap that opens the card.
  await touch('touchStart', at)
  for (let i = 1; i <= 4; i++) await touch('touchMove', { x: at.x + 6 * i, y: at.y })
  await page.waitForTimeout(600)
  await frames(page)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await touch('touchEnd')
  await frames(page)
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // Held still a moment, the card lifts, and then follows the finger.
  await touch('touchStart', at)
  await expect(page.locator('.lifted')).toBeVisible()
  for (let i = 1; i <= 8; i++) {
    await touch('touchMove', { x: at.x + ((target.x - at.x) * i) / 8, y: at.y + ((target.y - at.y) * i) / 8 })
  }
  await expect.poll(() => slotAt(lane(page, 'Done'))).toBe(0)
  await touch('touchEnd')
  await landed(page)
  await expect(titles(lane(page, 'Done'))).toHaveText(['Hold me'])
  await expect.poll(() => sent.length).toBe(1)
  expect(sent[0]).toEqual({ id: held.id, body: { lane_id: ln.done, after: null, before: null } })
  expect(problems).toEqual([])
})

test('a card dragged to the side of the board scrolls it to the lanes out of sight', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Far lanes', 'FAR')
  const ln = await lanes(o, p)
  const far = await task(o, p, { title: 'Go far', lane_id: ln.backlog })
  const page = await (await browser.newContext({ viewport: { width: 900, height: 700 } })).newPage()
  await page.goto('/')
  await signIn(page, OWNER.email)
  const problems = await watch(page)
  const sent = moves(page)
  await page.goto('/w/acme/p/FAR')
  await expect(lane(page, 'Done')).not.toBeInViewport()

  const edge = (await board(page).boundingBox())!
  await lift(page, card(page, 'Go far'))
  await page.mouse.move(edge.x + edge.width - 10, edge.y + 120, { steps: 10 })
  // It goes on scrolling while the pointer stays there, to the end.
  await expect(lane(page, 'Done')).toBeInViewport({ ratio: 1 })
  const there = (await lane(page, 'Done').boundingBox())!
  await page.mouse.move(there.x + there.width / 2, there.y + 60, { steps: 4 })
  await expect.poll(() => slotAt(lane(page, 'Done'))).toBe(0)
  await page.mouse.up()
  await landed(page)
  await expect(titles(lane(page, 'Done'))).toHaveText(['Go far'])
  await expect.poll(() => sent.length).toBe(1)
  expect(sent[0]).toEqual({ id: far.id, body: { lane_id: ln.done, after: null, before: null } })
  expect(problems).toEqual([])
})

test('while a card is dragged, the wheel scrolls the lane under it and the board sideways, and the slot follows', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Wheel lanes', 'WHL')
  const ln = await lanes(o, p)
  for (let n = 1; n <= 24; n++) await task(o, p, { title: `Waiting ${n}`, lane_id: ln.backlog })
  const carried = await task(o, p, { title: 'Carry me', lane_id: ln.todo })
  const page = await (await browser.newContext({ viewport: { width: 900, height: 600 } })).newPage()
  await page.goto('/')
  await signIn(page, OWNER.email)
  const problems = await watch(page)
  const sent = moves(page)
  await page.goto('/w/acme/p/WHL')
  await expect(titles(lane(page, 'Backlog'))).toHaveCount(24)
  const list = lane(page, 'Backlog').locator('.cards')
  const scrolled = () => list.evaluate((l) => l.scrollTop)

  // Pressing on a card to drag it selects none of its text, before it lifts or after.
  const title = (await card(page, 'Carry me').locator('.ttl').boundingBox())!
  await page.mouse.move(title.x + 4, title.y + title.height / 2)
  await page.mouse.down()
  await page.mouse.move(title.x + 4 + 3, title.y + title.height / 2, { steps: 3 })
  expect(await page.evaluate(() => String(getSelection()))).toBe('')
  await page.mouse.move(title.x + 4 + 12, title.y + title.height / 2 + 4, { steps: 2 })
  await expect(page.locator('.lifted')).toBeVisible()
  const box = (await lane(page, 'Backlog').boundingBox())!
  await page.mouse.move(box.x + box.width / 2, box.y + 200, { steps: 6 })
  await expect.poll(() => slotAt(lane(page, 'Backlog'))).toBeGreaterThan(0)
  // The pointer is over the lifted card, which shows a closed hand, wherever it goes.
  for (const [x, y] of [
    [box.x + box.width / 2, box.y + 200],
    [box.x + box.width / 2, box.y + 12],
  ] as const) {
    await page.mouse.move(x, y, { steps: 2 })
    const under = await page.evaluate(([x, y]) => {
      const el = document.elementFromPoint(x, y)
      return { lifted: el?.closest('.lifted') != null, cursor: el === null ? '' : getComputedStyle(el).cursor }
    }, [x, y] as const)
    expect(under).toEqual({ lifted: true, cursor: 'grabbing' })
  }
  await page.mouse.move(box.x + box.width / 2, box.y + 200, { steps: 2 })
  await expect.poll(() => slotAt(lane(page, 'Backlog'))).toBeGreaterThan(0)
  const before = await slotAt(lane(page, 'Backlog'))
  await page.mouse.wheel(0, 300)
  await expect.poll(scrolled).toBeGreaterThanOrEqual(250)
  // Without the pointer moving, the slot is where the pointer now is among the cards.
  await expect.poll(() => slotAt(lane(page, 'Backlog'))).toBeGreaterThan(before + 3)
  const at = await slotAt(lane(page, 'Backlog'))
  await expect(page.locator('.lifted')).toBeVisible()

  // Sideways, the board shows the lanes out of sight; the card stays under the pointer.
  await expect(lane(page, 'Done')).not.toBeInViewport({ ratio: 1 })
  await page.mouse.wheel(600, 0)
  await expect(lane(page, 'Done')).toBeInViewport({ ratio: 1 })
  await page.mouse.wheel(-600, 0)
  await expect(lane(page, 'Backlog')).toBeInViewport({ ratio: 1 })
  await expect.poll(() => slotAt(lane(page, 'Backlog'))).toBe(at)

  // Carrying the card over text selects none of it.
  expect(await page.evaluate(() => String(getSelection()))).toBe('')
  await page.mouse.up()
  await landed(page)
  await expect(titles(lane(page, 'Backlog')).nth(at)).toHaveText('Carry me')
  await expect.poll(() => sent.length).toBe(1)
  expect(sent[0]).toMatchObject({ id: carried.id, body: { lane_id: ln.backlog } })
  expect(problems).toEqual([])
})

test('cards a change moves slide to their new places, only those in sight, and none for less motion', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Sliding cards', 'SLID')
  const ln = await lanes(o, p)
  for (let n = 1; n <= 30; n++) await task(o, p, { title: `Row ${n}`, lane_id: ln.todo, on_top: false })
  for (const motion of ['no-preference', 'reduce'] as const) {
    const page = await (await browser.newContext({ viewport: { width: 900, height: 600 }, reducedMotion: motion })).newPage()
    await page.goto('/')
    await signIn(page, OWNER.email)
    const problems = await watch(page)
    await page.goto('/w/acme/p/SLID')
    await expect(titles(lane(page, 'To Do'))).toHaveCount(30)
    await expect(connection(page)).toContainText('Connected')
    const shown = () =>
      lane(page, 'To Do')
        .locator('.cards > li')
        .evaluateAll((items) => items.map((i) => (i as HTMLElement).dataset.task!))
    // What slides, from where, as the page asks it to.
    await page.evaluate(() => {
      const w = window as unknown as { slid: { id: string; from: string }[] }
      w.slid = []
      const animate = Element.prototype.animate
      Element.prototype.animate = function (this: Element, frames, options) {
        const id = (this as HTMLElement).dataset.task
        const from = Array.isArray(frames) ? String(frames[0]?.transform) : ''
        if (id !== undefined) w.slid.push({ id, from })
        return animate.call(this, frames, options)
      }
    })

    const list = lane(page, 'To Do').locator('.cards')
    const slidNow = async () => {
      const slid = await page.evaluate(() => (window as unknown as { slid: { id: string; from: string }[] }).slid)
      await page.evaluate(() => ((window as unknown as { slid: unknown[] }).slid = []))
      return slid
    }

    // Someone else moves the top card to the bottom: the others move up a place.
    const before = await shown()
    const moved = before[0]!
    // The first card below the lane's box comes into sight on the way.
    const below = await list.evaluate((l) => {
      const bottom = l.getBoundingClientRect().bottom
      return [...l.children].find((c) => c.getBoundingClientRect().top >= bottom)!.getAttribute('data-task')!
    })
    await call(o, 'POST', `/tasks/${moved}/move`, { lane_id: ln.todo, after: before.at(-1), before: null })
    await expect.poll(shown).toEqual([...before.slice(1), moved])
    const slid = await slidNow()
    if (motion === 'reduce') {
      expect(slid, 'less motion: everything takes its place at once').toEqual([])
    } else {
      const ids = slid.map((s) => s.id)
      expect(ids, 'the card leaves its place in sight').toContain(moved)
      expect(ids, 'the cards in sight move up into its place').toEqual(expect.arrayContaining(before.slice(1, 6)))
      expect(ids, 'the card just below slides into sight').toContain(below)
      for (const id of before.slice(16)) expect(ids, 'cards out of sight just take their place').not.toContain(id)
      const up = slid.find((s) => s.id === before[1])!.from
      expect(up, 'from a place lower down').toMatch(/^translate\(0px, (\d+(\.\d+)?)px\)$/)
      expect(parseFloat(up.split(', ')[1]!)).toBeGreaterThan(30)

      // Scrolled down the lane, what is in sight there slides.
      const order = await shown()
      await list.evaluate((l, id) => {
        l.scrollTop = (l.querySelector(`[data-task="${id}"]`) as HTMLElement).offsetTop - 4
      }, order[12]!)
      await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
      await call(o, 'POST', `/tasks/${order[13]}/move`, { lane_id: ln.todo, after: order[15], before: order[16] })
      await expect.poll(shown).toEqual([...order.slice(0, 13), order[14], order[15], order[13], ...order.slice(16)])
      const scrolled = (await slidNow()).map((s) => s.id)
      expect(scrolled, 'the cards in sight that moved').toEqual(expect.arrayContaining(order.slice(13, 16)))
    }
    expect(problems).toEqual([])
    await page.context().close()
  }
})
