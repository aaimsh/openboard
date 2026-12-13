// The work item's sheet, the prototype's task sheet. It opens over whatever screen is open, at an
// address of its own, and closes back to it. Its fields save when they are left and when it closes,
// its choices change the item at once, and it shows what others change without writing over what
// the person is typing. Viewers and an offline page see it read-only, and a notes save that crosses
// someone else's keeps both texts until the person picks.
import { expect, test, type Page } from './fixtures.ts'
import type { TaskRecord } from '../../src/lib/types/TaskRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { connection, join, signedIn } from './team.ts'
import { holds, write } from './rich.ts'
import { watch } from './watch.ts'

// Wide enough for a new project's four lanes side by side.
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

/** A card's link on the board, by the card's title. */
function cardLink(page: Page, title: string) {
  return page
    .locator('.board .card')
    .filter({ has: page.getByText(title, { exact: true }) })
    .getByRole('link')
}

/** A work item as the server has it now. */
function stored(o: Owner, id: string): Promise<TaskRecord> {
  return call<TaskRecord>(o, 'GET', `/tasks/${id}`)
}

/** The fields of the sheet that is open. */
function fields(page: Page) {
  const sheet = page.getByRole('dialog')
  return {
    title: sheet.getByRole('textbox', { name: 'Title', exact: true }),
    notes: sheet.getByRole('textbox', { name: 'Notes', exact: true }),
    due: sheet.getByLabel('Due', { exact: true }),
    choice: (name: string) => sheet.getByRole('combobox', { name, exact: true }),
    label: (name: string) => sheet.getByRole('group', { name: 'Labels' }).getByRole('checkbox', { name, exact: true }),
    formatted: sheet.locator('.notes .md').first(),
    history: sheet.getByRole('list', { name: 'History' }).getByRole('listitem'),
  }
}

test('a card opens its work item over the board, at an address of its own, and Escape, Close, a click beside it and Back close it', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Sheet open', 'SHOPN')
  const ln = await lanes(o, p)
  await task(o, p, { title: 'Open me', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto('/w/acme/p/SHOPN')
  const link = cardLink(page, 'Open me')
  const sheet = page.getByRole('dialog', { name: 'SHOPN-1 Open me' })

  await link.click()
  await expect(page).toHaveURL('/w/acme/p/SHOPN?item=SHOPN-1')
  await expect(sheet).toBeFocused()
  await expect(page).toHaveTitle('SHOPN-1 Open me · Acme')
  await expect(fields(page).title).toHaveValue('Open me')
  await expect(page.getByRole('main')).toHaveAttribute('inert', '')
  await expect(page.getByRole('navigation', { name: 'Workspace' })).toHaveAttribute('inert', '')
  await page.keyboard.press('Escape')
  await expect(sheet).toHaveCount(0)
  await expect(page).toHaveURL('/w/acme/p/SHOPN')
  await expect(page).toHaveTitle('Sheet open · Acme')
  await expect(link).toBeFocused()

  // From the keyboard, closed by its Close button.
  await page.keyboard.press('Enter')
  await expect(sheet).toBeFocused()
  await sheet.getByRole('button', { name: 'Close' }).click()
  await expect(sheet).toHaveCount(0)
  await expect(link).toBeFocused()

  // A click beside the sheet closes it; Back closes it too, and Forward opens it again.
  await link.click()
  await expect(sheet).toBeVisible()
  await page.mouse.click(60, 450)
  await expect(sheet).toHaveCount(0)
  await expect(page).toHaveURL('/w/acme/p/SHOPN')
  await link.click()
  await expect(sheet).toBeVisible()
  await page.goBack()
  await expect(sheet).toHaveCount(0)
  await expect(page).toHaveURL('/w/acme/p/SHOPN')
  await page.goForward()
  await expect(sheet).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL('/w/acme/p/SHOPN')
  // Closing went back to the board's own entry: Back from it is where the board was opened from.
  await page.goBack()
  await expect(page).toHaveURL('/w/acme')

  // A link to the item opens it over the screen it names, its key in any case; closed, that screen
  // stays (not the page before it).
  await page.goto('/w/acme/assigned?item=shopn-1')
  await expect(sheet).toBeVisible()
  await expect(page.getByRole('heading', { level: 1, name: 'Assigned to me' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL('/w/acme/assigned')
  await expect(sheet).toHaveCount(0)

  // An item that isn't there is Not found.
  await page.goto('/w/acme?item=SHOPN-9')
  await expect(page.getByRole('heading', { level: 1, name: 'Not found' })).toBeVisible()
  await expect(page).toHaveTitle('Not found · Acme')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  expect(problems).toEqual([])
})

test('the title, notes and due date save when their field is left or Enter is pressed, and only when they changed', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Sheet edits', 'SHED')
  const ln = await lanes(o, p)
  const item = await task(o, p, { title: 'Edit me', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = changes(page)
  await page.goto('/w/acme/p/SHED?item=SHED-1')
  const { title, notes, due, formatted } = fields(page)
  const patch = (body: object): Sent => ({ method: 'PATCH', path: `/tasks/${item.id}`, body })

  // The title, trimmed, on the card, the sheet and the tab at once.
  await title.fill('  Edited title  ')
  await title.press('Tab')
  await expect(title).toHaveValue('Edited title')
  await expect(cardLink(page, 'Edited title')).toBeVisible()
  await expect(page.getByRole('dialog')).toHaveAccessibleName('SHED-1 Edited title')
  await expect(page).toHaveTitle('SHED-1 Edited title · Acme')
  // Enter saves too. The same title again saves nothing, and an empty one shows the title again.
  await title.fill('Entered title')
  await title.press('Enter')
  await expect(cardLink(page, 'Entered title')).toBeVisible()
  await expect(title).toBeFocused()
  await title.press('Enter')
  await title.fill('')
  await title.press('Tab')
  await expect(title).toHaveValue('Entered title')

  // The notes show formatted. Saved again before the server has answered the first save, the
  // edit starts from the version that save makes, so it doesn't conflict with itself.
  let answer!: () => void
  const answered = new Promise<void>((done) => (answer = done))
  await page.route(`**/api/v1/tasks/${item.id}`, async (route) => {
    if (route.request().method() === 'PATCH') await answered
    await route.fallback()
  })
  await write(notes, '# Plan\n\n- [x] Sketch\n- [ ] Build')
  await title.focus() // leaves the notes (Tab in a list nests its item)
  await expect(formatted.getByRole('heading', { name: 'Plan' })).toBeVisible()
  // In the editor, a checklist's boxes are boxes to tick.
  await expect(formatted.getByRole('checkbox', { checked: false })).toHaveCount(1)
  await write(notes, '# Plan\n\n- [x] Sketch\n- [x] Build')
  await title.focus() // leaves the notes (Tab in a list nests its item)
  await expect(formatted.getByRole('checkbox', { checked: true })).toHaveCount(2)
  answer()
  await expect.poll(async () => (await stored(o, item.id)).notes_version).toBe(2)
  await page.unroute(`**/api/v1/tasks/${item.id}`)

  // The due date: Enter saves it, and emptied it is cleared.
  await due.fill('2026-12-24')
  await due.press('Enter')
  await expect(cardLink(page, 'Entered title')).toContainText('Dec 24')
  await due.fill('')
  await due.press('Enter')
  await expect(cardLink(page, 'Entered title')).not.toContainText('Dec 24')
  // Filled in only in part, it says what is missing and saves nothing until it is finished.
  await due.focus()
  await page.keyboard.type('12')
  await title.focus()
  await expect(page.getByRole('alert')).toHaveText('Finish the due date, or clear it.')
  await expect(due).toHaveAccessibleDescription('Finish the due date, or clear it.')
  await due.fill('2026-12-25')
  await title.focus()
  await expect(page.getByRole('alert')).toHaveCount(0)
  await expect(cardLink(page, 'Entered title')).toContainText('Dec 25')

  await expect.poll(() => sent.length).toBe(7)
  expect(sent).toEqual([
    patch({ title: 'Edited title' }),
    patch({ title: 'Entered title' }),
    patch({ notes: '# Plan\n\n- [x] Sketch\n- [ ] Build', notes_version: 0 }),
    patch({ notes: '# Plan\n\n- [x] Sketch\n- [x] Build', notes_version: 1 }),
    patch({ due_date: '2026-12-24' }),
    patch({ due_date: null }),
    patch({ due_date: '2026-12-25' }),
  ])
  await expect.poll(() => stored(o, item.id)).toMatchObject({
    title: 'Entered title',
    notes: '# Plan\n\n- [x] Sketch\n- [x] Build',
    due_date: '2026-12-25',
  })
  await expect(page.getByRole('dialog', { name: 'Your save conflicted' })).toHaveCount(0)
  expect(problems).toEqual([])
})

test('closing the sheet, however it closes, saves what its fields hold', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Sheet closes', 'SHCLO')
  const ln = await lanes(o, p)
  const item = await task(o, p, { title: 'Close me', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = changes(page)
  await page.goto('/w/acme/p/SHCLO')
  const { title, notes, due } = fields(page)
  const sheet = page.getByRole('dialog')

  await cardLink(page, 'Close me').click()
  await title.fill('Closed by Escape')
  await page.keyboard.press('Escape')
  await expect(sheet).toHaveCount(0)
  await expect(cardLink(page, 'Closed by Escape')).toBeVisible()

  await cardLink(page, 'Closed by Escape').click()
  await write(notes, 'Closed by its button')
  await sheet.getByRole('button', { name: 'Close' }).click()
  await expect(sheet).toHaveCount(0)

  await cardLink(page, 'Closed by Escape').click()
  await due.fill('2027-01-15')
  await page.goBack()
  await expect(sheet).toHaveCount(0)
  await expect(cardLink(page, 'Closed by Escape')).toContainText('Jan 15')

  // A date filled in only in part can't be saved, and closing says so.
  await cardLink(page, 'Closed by Escape').click()
  await due.fill('')
  await due.focus()
  await page.keyboard.type('03')
  await page.keyboard.press('Escape')
  await expect(sheet).toHaveCount(0)
  await expect(
    page.getByRole('button', { name: "The due date wasn't saved: it was only partly filled in." }),
  ).toBeVisible()

  const patch = (body: object): Sent => ({ method: 'PATCH', path: `/tasks/${item.id}`, body })
  await expect.poll(() => sent.length).toBe(3)
  expect(sent).toEqual([
    patch({ title: 'Closed by Escape' }),
    patch({ notes: 'Closed by its button', notes_version: 0 }),
    patch({ due_date: '2027-01-15' }),
  ])
  await expect.poll(() => stored(o, item.id)).toMatchObject({
    title: 'Closed by Escape',
    notes: 'Closed by its button',
    due_date: '2027-01-15',
  })
  expect(problems).toEqual([])
})

test('the side panel changes the status, assignee, priority, type, module and labels at once', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const hana = await join(o, playwright, baseURL!, { name: 'Hana Picker', email: 'hana.picker@example.com' })
  const vic = await join(o, playwright, baseURL!, { name: 'Vic Looker', email: 'vic.looker@example.com' })
  const p = await project(o, 'Sheet picks', 'SHPK', 'private')
  await call(o, 'PUT', `/projects/${p.id}/members/${hana.id}`, { role: 'editor' })
  await call(o, 'PUT', `/projects/${p.id}/members/${vic.id}`, { role: 'viewer' })
  const ln = await lanes(o, p)
  const design = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Design', color: 'blue' })
  const bug = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Bug', color: 'red' })
  const launch = await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'Launch' })
  await task(o, p, { title: 'Already done', lane_id: ln.done })
  const item = await task(o, p, { title: 'Pick me', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = changes(page)
  await page.goto('/w/acme/p/SHPK?item=SHPK-2')
  const { choice, label } = fields(page)
  const patch = (body: object): Sent => ({ method: 'PATCH', path: `/tasks/${item.id}`, body })

  // A status puts the item on top of that lane.
  await expect(choice('Status').locator('option')).toHaveText(['Backlog', 'To Do', 'In Progress', 'Done'])
  await choice('Status').selectOption({ label: 'Done' })
  await expect(page.getByRole('region', { name: 'Done', exact: true }).locator('.card .ttl')).toHaveText([
    'Pick me',
    'Already done',
  ])
  // Only people who can edit the project can be assigned.
  const people = choice('Assignee').locator('option')
  await expect(people.first()).toHaveText('None')
  await expect(people.filter({ hasText: 'Maya Chen' })).toHaveCount(1)
  await expect(people.filter({ hasText: 'Hana Picker' })).toHaveCount(1)
  await expect(people.filter({ hasText: 'Vic Looker' })).toHaveCount(0)
  await choice('Assignee').selectOption({ label: 'Hana Picker' })
  await choice('Priority').selectOption({ label: 'High' })
  await choice('Type').selectOption({ label: 'Bug' })
  await choice('Module').selectOption({ label: 'Launch' })
  // Labels keep the project's order, whatever order they are ticked in.
  await label('Bug').check()
  await label('Design').check()
  await label('Bug').uncheck()

  const card = cardLink(page, 'Pick me')
  await expect(card.getByRole('img', { name: 'Hana Picker' })).toBeVisible()
  await expect(card.getByRole('img', { name: 'High priority' })).toBeVisible()
  await expect(card).toContainText('Design')
  await expect(card).not.toContainText('Bug')
  await expect(card).toContainText('Launch')
  await expect.poll(() => sent.length).toBe(8)
  expect(sent).toEqual([
    { method: 'POST', path: `/tasks/${item.id}/move`, body: { lane_id: ln.done, after: null, before: null } },
    patch({ assignee_id: hana.id }),
    patch({ priority: 'high' }),
    patch({ kind: 'bug' }),
    patch({ module_id: launch.id }),
    patch({ label_ids: [bug.id] }),
    patch({ label_ids: [design.id, bug.id] }),
    patch({ label_ids: [design.id] }),
  ])
  await expect.poll(() => stored(o, item.id)).toMatchObject({
    lane_id: ln.done,
    assignee_id: hana.id,
    priority: 'high',
    kind: 'bug',
    module_id: launch.id,
    label_ids: [design.id],
  })

  // Someone who can no longer edit stays listed while assigned; None unassigns them.
  await call(o, 'PUT', `/projects/${p.id}/members/${vic.id}`, { role: 'editor' })
  await expect(people.filter({ hasText: 'Vic Looker' })).toHaveCount(1)
  await choice('Assignee').selectOption({ label: 'Vic Looker' })
  await call(o, 'PUT', `/projects/${p.id}/members/${vic.id}`, { role: 'viewer' })
  await expect(people.filter({ hasText: 'Hana Picker' })).toHaveCount(1)
  await expect.poll(async () => (await stored(o, item.id)).assignee_id).toBe(vic.id)
  await expect(people.filter({ hasText: 'Vic Looker' })).toHaveCount(1)
  await expect(choice('Assignee')).toHaveValue(vic.id)
  await choice('Assignee').selectOption({ label: 'None' })
  await expect(people.filter({ hasText: 'Vic Looker' })).toHaveCount(0)
  await expect.poll(async () => (await stored(o, item.id)).assignee_id).toBeNull()
  expect(problems).toEqual([])
})

test('a change the server refuses goes back in the sheet, and the person is told why', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Sheet refusals', 'SHREF')
  const ln = await lanes(o, p)
  await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Bug', color: 'red' })
  const item = await task(o, p, { title: 'Refuse me', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page, [401, 403, 500])
  const { title, choice, label, history } = fields(page)

  // The history comes from the server, and says when it can't.
  await page.route('**/api/v1/tasks/*/history', (route) =>
    route.fulfill({ status: 500, json: { error: { code: 'internal', message: 'Something went wrong.' } } }),
  )
  await page.goto('/w/acme/p/SHREF?item=SHREF-1')
  await expect(page.getByRole('dialog').getByText("Couldn't load the history.")).toBeVisible()

  const refused = 'You can no longer edit this project.'
  await page.route(`**/api/v1/tasks/${item.id}`, (route) =>
    route.request().method() === 'PATCH'
      ? route.fulfill({ status: 403, json: { error: { code: 'forbidden', message: refused } } })
      : route.fallback(),
  )
  await choice('Priority').selectOption({ label: 'Urgent' })
  await expect(page.getByRole('button', { name: refused })).toBeVisible()
  await expect(choice('Priority')).toHaveValue('none')
  await label('Bug').click()
  await expect(label('Bug')).not.toBeChecked()
  await title.fill('Not allowed')
  await title.press('Enter')
  await expect(title).toHaveValue('Refuse me')
  await expect(page.getByRole('dialog')).toHaveAccessibleName('SHREF-1 Refuse me')

  // Allowed again, the change is made, and the history shows it.
  await page.unroute(`**/api/v1/tasks/${item.id}`)
  await page.unroute('**/api/v1/tasks/*/history')
  await choice('Priority').selectOption({ label: 'Low' })
  await expect(history).toHaveText([/Priority by Maya Chen/, /Created by Maya Chen/])
  await expect.poll(() => stored(o, item.id)).toMatchObject({ title: 'Refuse me', priority: 'low', label_ids: [] })
  expect(problems).toEqual([])
})

test('Pin keeps the item in Pinned; archived, it stays open and loses its pin, and Restore brings it back', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const hana = await join(o, playwright, baseURL!, { name: 'Hana Pinner', email: 'hana.pinner@example.com' })
  const p = await project(o, 'Sheet pins', 'SHPIN')
  const ln = await lanes(o, p)
  const item = await task(o, p, { title: 'Keep me', lane_id: ln.todo })
  const page = await signedIn(browser, hana.email)
  const problems = await watch(page)
  const sent = changes(page)
  const sheet = page.getByRole('dialog', { name: 'SHPIN-1 Keep me' })
  const pin = sheet.getByRole('button', { name: 'Pin', exact: true })
  const unpin = sheet.getByRole('button', { name: 'Unpin', exact: true })
  const archivedChip = sheet.locator('.sh').getByText('Archived', { exact: true })
  const pinnedLink = page.getByRole('navigation', { name: 'Workspace' }).getByRole('link', { name: /^Pinned/ })
  const row = page.getByRole('main').getByRole('link', { name: /Keep me/ })
  await page.goto('/w/acme/p/SHPIN')

  await cardLink(page, 'Keep me').click()
  // The pin shows at once, but can be taken away only once the server has made it.
  let answer!: () => void
  const answered = new Promise<void>((done) => (answer = done))
  await page.route('**/api/v1/workspaces/*/pins', async (route) => {
    await answered
    await route.fallback()
  })
  await pin.click()
  await expect(unpin).toBeDisabled()
  answer()
  await expect(unpin).toBeEnabled()
  await page.unroute('**/api/v1/workspaces/*/pins')
  await expect(pinnedLink).toHaveText(/1$/)
  await page.keyboard.press('Escape')
  await pinnedLink.click()
  await row.click()
  await expect(page).toHaveURL('/w/acme/pinned?item=SHPIN-1')
  await unpin.click()
  await expect(row).toHaveCount(0)
  await expect(pinnedLink).toHaveText(/0$/)
  await pin.click()
  await expect(row).toBeVisible()
  await expect(unpin).toBeEnabled()

  // Archived, the sheet stays open and says so; an archived item can't be pinned, so its pin goes.
  await sheet.getByRole('button', { name: 'Archive' }).click()
  await expect(archivedChip).toBeVisible()
  await expect(sheet.getByRole('button', { name: 'Restore' })).toBeVisible()
  await expect(pin).toHaveCount(0)
  await expect(unpin).toHaveCount(0)
  await expect(row).toHaveCount(0)
  await expect(pinnedLink).toHaveText(/0$/)
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL('/w/acme/pinned')
  await page.goto('/w/acme/p/SHPIN')
  await expect(cardLink(page, 'Keep me')).toHaveCount(0)

  // Its address still opens it, and Restore puts it back on the board.
  await page.goto('/w/acme/p/SHPIN?item=SHPIN-1')
  await expect(archivedChip).toBeVisible()
  await sheet.getByRole('button', { name: 'Restore' }).click()
  await expect(archivedChip).toHaveCount(0)
  await expect(cardLink(page, 'Keep me')).toBeVisible()
  await expect(pin).toBeVisible()
  await expect(sheet.getByRole('button', { name: 'Archive' })).toBeVisible()
  await expect(fields(page).history).toHaveText([
    /Restored by Hana Pinner\s*just now\s*$/,
    /Archived by Hana Pinner\s*just now\s*$/,
    /Created by Maya Chen\s*just now\s*In To Do$/,
  ])

  const pins = { method: 'POST', path: `/workspaces/${o.ws}/pins`, body: { kind: 'task', item_id: item.id } }
  expect(sent).toEqual([
    pins,
    { method: 'DELETE', path: expect.stringMatching(/^\/pins\/[0-9a-f-]{36}$/), body: null },
    pins,
    { method: 'POST', path: `/tasks/${item.id}/archive`, body: null },
    { method: 'POST', path: `/tasks/${item.id}/restore`, body: null },
  ])
  await expect.poll(() => stored(o, item.id)).toMatchObject({ archived_at: null })
  expect(problems).toEqual([])
})

test('someone who can only view a project sees its items read-only, and items they can’t see are Not found', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Sheet views', 'SHVW', 'private')
  const hidden = await project(o, 'Sheet hidden', 'SHHID', 'private')
  const ln = await lanes(o, p)
  await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Bug', color: 'red' })
  const look = await task(o, p, { title: 'Look at me', notes: 'Read **this** first.', lane_id: ln.todo })
  await task(o, p, { title: 'Nothing written', lane_id: ln.todo })
  await task(o, hidden, { title: 'Secret', lane_id: (await lanes(o, hidden)).todo })
  const vera = await join(o, playwright, baseURL!, {
    name: 'Vera Sheet',
    email: 'vera.sheet@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const page = await signedIn(browser, vera.email)
  const problems = await watch(page)
  const sent = changes(page)
  const { title, notes, due, choice, label, formatted } = fields(page)
  await page.goto('/w/acme/p/SHVW?item=SHVW-1')
  const sheet = page.getByRole('dialog', { name: 'SHVW-1 Look at me' })

  await expect(sheet.getByText('You can view this project. Ask a project manager for edit access.')).toBeVisible()
  await expect(title).toHaveValue('Look at me')
  await expect(title).toBeDisabled()
  await expect(notes).toHaveCount(0)
  await expect(formatted.locator('strong')).toHaveText('this')
  for (const name of ['Status', 'Assignee', 'Priority', 'Type', 'Module']) await expect(choice(name)).toBeDisabled()
  await expect(due).toBeDisabled()
  await expect(label('Bug')).toBeDisabled()
  await expect(sheet.getByRole('button', { name: 'Archive' })).toHaveCount(0)
  // Pins are each person's own.
  await sheet.getByRole('button', { name: 'Pin', exact: true }).click()
  await expect(sheet.getByRole('button', { name: 'Unpin', exact: true })).toBeEnabled()

  await page.goto('/w/acme/p/SHVW?item=SHVW-2')
  await expect(page.getByRole('dialog', { name: 'SHVW-2 Nothing written' }).getByText('No notes.')).toBeVisible()

  // An item in a project they can't see is Not found, as one that doesn't exist.
  await page.goto('/w/acme?item=SHHID-1')
  await expect(page.getByRole('heading', { level: 1, name: 'Not found' })).toBeVisible()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  expect(sent).toEqual([{ method: 'POST', path: `/workspaces/${o.ws}/pins`, body: { kind: 'task', item_id: look.id } }])
  expect(problems).toEqual([])
})

test('offline, the sheet is read-only until the connection is back, and keeps what was typed', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Sheet offline', 'SHOFF')
  const ln = await lanes(o, p)
  const item = await task(o, p, { title: 'Wait for me', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page, [401, 500])
  const { title, notes, choice, history } = fields(page)
  await page.route('**/api/v1/tasks/*/history', (route) =>
    route.fulfill({ status: 500, json: { error: { code: 'internal', message: 'Something went wrong.' } } }),
  )
  await page.goto('/w/acme/p/SHOFF?item=SHOFF-1')
  const sheet = page.getByRole('dialog', { name: 'SHOFF-1 Wait for me' })
  const offline = 'Offline: nothing can be changed until the connection is back.'
  await expect(sheet.getByText("Couldn't load the history.")).toBeVisible()
  await page.unroute('**/api/v1/tasks/*/history')
  await expect(title).toBeEnabled()

  // Typed as the connection goes, the title stays in the field.
  await title.fill('Typed as it went')
  await page.context().setOffline(true)
  await expect(sheet.getByText('Offline: read-only.')).toBeVisible()
  await expect(title).toBeDisabled()
  await expect(title).toHaveValue('Typed as it went')
  // Left while offline, it can't be saved: the field keeps it, and the person is told.
  await sheet.getByRole('heading', { name: 'History' }).click()
  await expect(page.getByRole('button', { name: offline })).toBeVisible()
  await expect(title).toHaveValue('Typed as it went')
  await expect(notes).toBeDisabled()
  await expect(choice('Status')).toBeDisabled()
  for (const name of ['Pin', 'Archive']) {
    await expect(sheet.getByRole('button', { name, exact: true })).toBeDisabled()
    await expect(sheet.getByRole('button', { name, exact: true })).toHaveAttribute('title', offline)
  }

  // Back online, the history loads again, and closing the sheet saves what the field kept.
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(sheet.getByText('Offline: read-only.')).toHaveCount(0)
  await expect(history).toHaveText([/Created by Maya Chen/])
  await expect(title).toHaveValue('Typed as it went')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect.poll(async () => (await stored(o, item.id)).title).toBe('Typed as it went')
  expect(problems).toEqual([])
})

test('the sheet shows what others change at once, but not over what the person is typing', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const hana = await join(o, playwright, baseURL!, { name: 'Hana Follow', email: 'hana.follow@example.com' })
  const p = await project(o, 'Sheet follows', 'SHFOL')
  const ln = await lanes(o, p)
  const item = await task(o, p, { title: 'Follow me', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const { title, notes, due, choice, formatted, history } = fields(page)
  const edit = (body: object) => call(hana, 'PATCH', `/tasks/${item.id}`, body)
  await page.goto('/w/acme/p/SHFOL?item=SHFOL-1')
  await expect(history).toHaveText([/Created by Maya Chen\s*just now\s*In To Do$/])

  // The field the person is in follows too while it holds nothing of theirs.
  await title.focus()
  await edit({ title: 'From Hana' })
  await expect(title).toHaveValue('From Hana')
  await expect(page.getByRole('dialog')).toHaveAccessibleName('SHFOL-1 From Hana')
  await notes.focus()
  await edit({ notes: 'Hana’s **notes**', notes_version: 0 })
  await holds(notes, 'Hana’s notes')
  await expect(formatted.locator('strong')).toHaveText('notes')
  await edit({ priority: 'urgent' })
  await expect(choice('Priority')).toHaveValue('urgent')
  await edit({ due_date: '2026-12-31' })
  await expect(due).toHaveValue('2026-12-31')
  await expect(history).toHaveText([
    /Due date by Hana Follow\s*just now\s*None\s*↳ 2026-12-31$/,
    /Priority by Hana Follow/,
    /Notes by Hana Follow/,
    /Title by Hana Follow\s*just now\s*Follow me\s*↳ From Hana$/,
    /Created by Maya Chen/,
  ])
  // Typed into after it followed, the notes are saved over Hana's, which the edit began from.
  await write(notes, 'Mine, after Hana’s')
  await title.focus() // leaves the notes (Tab in a list nests its item)
  await expect.poll(async () => (await stored(o, item.id)).notes).toBe('Mine, after Hana’s')
  await expect(page.getByRole('dialog', { name: 'Your save conflicted' })).toHaveCount(0)

  // What the person is typing stays, and is what their save sends.
  await title.fill('Mine now')
  await edit({ title: 'Hana again' })
  await expect(cardLink(page, 'Hana again')).toBeVisible()
  await expect(title).toHaveValue('Mine now')
  await title.press('Enter')
  await expect(cardLink(page, 'Mine now')).toBeVisible()
  await due.fill('2027-02-01')
  await edit({ due_date: '2027-03-01' })
  await expect(cardLink(page, 'Mine now')).toContainText('Mar 1')
  await expect(due).toHaveValue('2027-02-01')
  await due.press('Enter')
  await expect(cardLink(page, 'Mine now')).toContainText('Feb 1')
  await expect.poll(() => stored(o, item.id)).toMatchObject({ title: 'Mine now', due_date: '2027-02-01' })
  expect(problems).toEqual([])
})

test('notes link to other work items and to web pages, and an id opens its item', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Sheet links', 'SHLNK')
  const ln = await lanes(o, p)
  const notes = 'See SHLNK-2, SHLNK-9 and https://example.com/a.\n\nراجع SHLNK-2 الآن'
  await task(o, p, { title: 'Read the links', notes, lane_id: ln.todo })
  const linked = await task(o, p, { title: 'Linked item', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const { title } = fields(page)
  await page.goto('/w/acme/p/SHLNK')
  await cardLink(page, 'Read the links').click()

  // The notes are edited in place, as a page is: an id of an item this person can see is drawn as
  // a link, a web address is a link to edit, and each paragraph reads its own way.
  const notesBox = fields(page).notes
  await expect(notesBox).toBeVisible()
  const ids = notesBox.locator('.ref-link', { hasText: 'SHLNK-2' })
  await expect(ids).toHaveCount(2)
  await expect(notesBox.locator('.ref-link', { hasText: 'SHLNK-9' }), 'there is no SHLNK-9').toHaveCount(0)
  await expect(notesBox).toContainText('SHLNK-9')
  await expect(notesBox.getByRole('link', { name: 'https://example.com/a' })).toHaveAttribute('href', 'https://example.com/a')
  await expect(notesBox.locator('p')).toHaveCount(2)
  await expect(notesBox.locator('p').first()).toHaveAttribute('dir', 'ltr')
  await expect(notesBox.locator('p').last()).toHaveAttribute('dir', 'rtl')

  // A click puts the caret in it; Cmd-click (Ctrl here) opens the item, as a link in Notion opens.
  await ids.first().click()
  await expect(page).toHaveURL('/w/acme/p/SHLNK?item=SHLNK-1')
  await ids.first().click({ modifiers: ['ControlOrMeta'] })
  await expect(page).toHaveURL('/w/acme/p/SHLNK?item=SHLNK-2')
  await expect(page.getByRole('dialog', { name: 'SHLNK-2 Linked item' })).toBeVisible()
  // Back while typing: what was typed is saved to the item it was typed in, and the item shown
  // again shows its own title.
  await title.fill('Linked and renamed')
  await page.goBack()
  await expect(page.getByRole('dialog', { name: 'SHLNK-1 Read the links' })).toBeVisible()
  await expect(title).toHaveValue('Read the links')
  await expect.poll(async () => (await stored(o, linked.id)).title).toBe('Linked and renamed')
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL('/w/acme/p/SHLNK')
  await expect(cardLink(page, 'Read the links')).toBeFocused()
  expect(problems).toEqual([])
})

test('a notes save that crosses someone else’s keeps both texts until the person picks', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const hana = await join(o, playwright, baseURL!, { name: 'Hana Crossing', email: 'hana.crossing@example.com' })
  const p = await project(o, 'Sheet conflicts', 'SHCON')
  const ln = await lanes(o, p)
  const item = await task(o, p, { title: 'Merge me', notes: 'Start', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page, [401, 409])
  const sent = changes(page)
  const { title, notes } = fields(page)
  const conflict = page.getByRole('dialog', { name: 'Your save conflicted' })
  await page.goto('/w/acme/p/SHCON?item=SHCON-1')

  /** Hana saves the notes while this page's edit is typed but not saved yet. */
  async function crossed(mine: string, theirs: string) {
    await write(notes, mine)
    const { notes_version } = await stored(o, item.id)
    await call(hana, 'PATCH', `/tasks/${item.id}`, { notes: theirs, notes_version })
    await holds(notes, mine)
  }
  /** The page's save conflicted: the dialog shows both texts. */
  async function conflicted(mine: string, theirs: string) {
    await expect(conflict).toBeVisible()
    await expect(conflict.locator('.box').first()).toHaveText(theirs)
    await expect(conflict.locator('.box').last()).toHaveText(mine)
  }

  await crossed('Mine', 'Theirs')
  await title.focus() // leaves the notes (Tab in a list nests its item)
  await conflicted('Mine', 'Theirs')
  await conflict.getByRole('button', { name: 'Keep both, mine below theirs' }).click()
  await expect(conflict).toHaveCount(0)
  await expect(page.getByRole('dialog', { name: 'SHCON-1 Merge me' })).toBeVisible()
  await holds(notes, 'Theirs\n\nMine')
  await expect.poll(async () => (await stored(o, item.id)).notes).toBe('Theirs\n\nMine')

  await crossed('Mine again', 'Theirs again')
  await title.focus() // leaves the notes (Tab in a list nests its item)
  await conflicted('Mine again', 'Theirs again')
  await conflict.getByRole('button', { name: 'Keep theirs' }).click()
  await expect(conflict).toHaveCount(0)
  await holds(notes, 'Theirs again')

  // Closed without a pick, nothing typed is dropped.
  await crossed('Mine at last', 'Theirs at last')
  await title.focus() // leaves the notes (Tab in a list nests its item)
  await conflicted('Mine at last', 'Theirs at last')
  await page.keyboard.press('Escape')
  await expect(conflict).toHaveCount(0)
  await holds(notes, 'Theirs at last\n\nMine at last')
  await expect.poll(async () => (await stored(o, item.id)).notes).toBe('Theirs at last\n\nMine at last')

  // A save made as the sheet closed conflicts over the board; the pick opens the item again.
  await crossed('Mine when closing', 'Theirs when closing')
  await page.keyboard.press('Escape')
  await conflicted('Mine when closing', 'Theirs when closing')
  await expect(page).toHaveURL('/w/acme/p/SHCON')
  await conflict.getByRole('button', { name: 'Keep both, mine below theirs' }).click()
  await expect(page).toHaveURL('/w/acme/p/SHCON?item=SHCON-1')
  await holds(notes, 'Theirs when closing\n\nMine when closing')

  expect(sent.map((s) => s.body)).toEqual([
    { notes: 'Mine', notes_version: 0 },
    { notes: 'Theirs\n\nMine', notes_version: 1 },
    { notes: 'Mine again', notes_version: 2 },
    { notes: 'Mine at last', notes_version: 3 },
    { notes: 'Theirs at last\n\nMine at last', notes_version: 4 },
    { notes: 'Mine when closing', notes_version: 5 },
    { notes: 'Theirs when closing\n\nMine when closing', notes_version: 6 },
  ])
  expect(problems).toEqual([])
})
