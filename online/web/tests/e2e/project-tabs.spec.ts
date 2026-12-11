// A project's other tabs, as M2 had them. Labels and modules: editors add labels in the colors in
// turn, change a color with its dot, rename and delete; deleting what work items use asks first.
// Anyone who sees the project pins its modules. Archive: the archived work items, last archived
// first, each opening over the tab; editors restore them.
import { expect, test, type Page } from '@playwright/test'
import type { TaskChange } from '../../src/lib/types/TaskChange.ts'
import type { TaskRecord } from '../../src/lib/types/TaskRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { lanes, project, task } from './projects.ts'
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

function stored(o: Owner, id: string): Promise<TaskRecord> {
  return call<TaskRecord>(o, 'GET', `/tasks/${id}`)
}

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'

/** The Labels card and the Modules card. */
function cards(page: Page) {
  const labels = page.getByRole('region', { name: 'Labels' })
  const modules = page.getByRole('region', { name: 'Modules' })
  return {
    labels,
    modules,
    labelNames: labels.locator('li .t'),
    moduleNames: modules.locator('li .t'),
    newLabel: labels.getByRole('textbox', { name: 'New label' }),
    newModule: modules.getByRole('textbox', { name: 'New module' }),
  }
}

test('editors add labels in the colors in turn, change a color by its dot, rename them, and delete them', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Labelled', 'LBLS')
  const ln = await lanes(o, p)
  const item = await task(o, p, { title: 'Tagged', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = changes(page)
  await page.goto('/w/acme/p/LBLS/labels')
  await expect(page).toHaveTitle('Labels and modules · Labelled · Acme')
  const c = cards(page)
  await expect(c.labels.getByText('None yet.')).toBeVisible()
  await expect(c.labels.getByText("Click a label's dot to change its color.")).toBeVisible()
  const add = c.labels.getByRole('button', { name: 'Add' })
  await expect(add).toBeDisabled()
  await c.newLabel.fill('   ')
  await expect(add).toBeDisabled()

  // Return adds; the field empties and keeps the keyboard for the next one.
  await c.newLabel.fill(' Bug ')
  await c.newLabel.press('Enter')
  await expect(c.labelNames).toHaveText(['Bug'])
  await expect(c.newLabel).toHaveValue('')
  await expect(c.newLabel).toBeFocused()
  await c.newLabel.fill('Design')
  await add.click()
  await expect(c.labelNames).toHaveText(['Bug', 'Design'])
  const bugDot = c.labels.getByRole('button', { name: 'Color of Bug: indigo' })
  await expect(bugDot).toHaveCSS('background-color', 'rgb(95, 61, 196)')
  await expect(c.labels.getByRole('button', { name: 'Color of Design: blue' })).toBeVisible()
  await expect.poll(() => sent.length).toBe(2)
  const [bug, design] = sent.map((s) => s.body as { id: string })
  expect(sent).toEqual([
    { method: 'POST', path: `/projects/${p.id}/labels`, body: { id: bug!.id, name: 'Bug', color: 'indigo' } },
    { method: 'POST', path: `/projects/${p.id}/labels`, body: { id: design!.id, name: 'Design', color: 'blue' } },
  ])

  // The dot goes to the next color.
  await bugDot.click()
  await expect(c.labels.getByRole('button', { name: 'Color of Bug: blue' })).toHaveCSS(
    'background-color',
    'rgb(28, 126, 214)',
  )
  await expect
    .poll(() => sent[2])
    .toEqual({ method: 'PATCH', path: `/labels/${bug!.id}`, body: { name: 'Bug', color: 'blue' } })

  // Rename: a field in place of the name. Escape stops; the same name sends nothing; an empty one
  // can't be saved; Return saves. The keyboard goes back to Rename each time.
  const field = c.labels.getByRole('textbox', { name: 'New name for the label Bug' })
  await c.labels.getByRole('button', { name: 'Rename Bug' }).click()
  await expect(field).toBeFocused()
  await expect(field).toHaveValue('Bug')
  expect(await field.evaluate((f: HTMLInputElement) => [f.selectionStart, f.selectionEnd])).toEqual([0, 3])
  await field.fill('Nope')
  await field.press('Escape')
  await expect(field).toHaveCount(0)
  await expect(c.labelNames).toHaveText(['Bug', 'Design'])
  await expect(c.labels.getByRole('button', { name: 'Rename Bug' })).toBeFocused()
  await page.keyboard.press('Enter')
  await field.fill(' Bug ')
  await c.labels.getByRole('button', { name: 'Save' }).click()
  await expect(field).toHaveCount(0)
  await expect(c.labels.getByRole('button', { name: 'Rename Bug' })).toBeFocused()
  await page.keyboard.press('Enter')
  await field.fill('  ')
  await expect(c.labels.getByRole('button', { name: 'Save' })).toBeDisabled()
  await field.press('Enter')
  await expect(field).toBeVisible()
  await field.fill('Defect')
  await field.press('Enter')
  await expect(c.labelNames).toHaveText(['Defect', 'Design'])
  await expect(c.labels.getByRole('button', { name: 'Rename Defect' })).toBeFocused()
  await expect
    .poll(() => sent.slice(3))
    .toEqual([{ method: 'PATCH', path: `/labels/${bug!.id}`, body: { name: 'Defect', color: 'blue' } }])

  // Nothing uses Design: it goes at once, and the keyboard goes to the row before.
  await c.labels.getByRole('button', { name: 'Delete Design' }).click()
  await expect(c.labelNames).toHaveText(['Defect'])
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(c.labels.getByRole('button', { name: 'Rename Defect' })).toBeFocused()
  await expect.poll(() => sent[4]).toEqual({ method: 'DELETE', path: `/labels/${design!.id}`, body: null })

  // A work item has Defect: deleting asks first. Cancel keeps it, and the keyboard is back.
  await call(o, 'PATCH', `/tasks/${item.id}`, { label_ids: [bug!.id] })
  const del = c.labels.getByRole('button', { name: 'Delete Defect' })
  await page.getByRole('link', { name: 'Board', exact: true }).click()
  await expect(page.locator('.card .chip', { hasText: 'Defect' })).toBeVisible()
  await page.getByRole('link', { name: 'Labels and modules' }).click()
  await del.click()
  const ask = page.getByRole('dialog', { name: 'Delete the label Defect?' })
  await expect(ask).toContainText(
    "1 work item has this label. Deleting it takes it off that item, and this can't be undone.",
  )
  await expect(ask).toBeFocused()
  await ask.getByRole('button', { name: 'Cancel' }).click()
  await expect(ask).toHaveCount(0)
  await expect(del).toBeFocused()
  expect(sent).toHaveLength(5)
  await del.click()
  await ask.getByRole('button', { name: 'Delete label' }).click()
  await expect(ask).toHaveCount(0)
  await expect(c.labels.getByText('None yet.')).toBeVisible()
  await expect(c.newLabel).toBeFocused()
  await expect.poll(() => sent[5]).toEqual({ method: 'DELETE', path: `/labels/${bug!.id}`, body: null })
  await expect.poll(async () => (await stored(o, item.id)).label_ids).toEqual([])

  // Someone else deletes the label being asked about: the question goes.
  const temp = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Temp', color: 'red' })
  await call(o, 'PATCH', `/tasks/${item.id}`, { label_ids: [temp.id] })
  await c.labels.getByRole('button', { name: 'Delete Temp' }).click()
  await expect(page.getByRole('dialog', { name: 'Delete the label Temp?' })).toBeVisible()
  await call(o, 'DELETE', `/labels/${temp.id}`)
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(c.labels.getByText('None yet.')).toBeVisible()
  await expect(page.getByRole('main')).not.toHaveAttribute('inert')
  await expect(c.newLabel).toBeFocused()
  expect(sent).toHaveLength(6)
  expect(problems).toEqual([])
})

test('modules: their open work items, pins, a rename that keeps the description, and deleting one in use', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Modular', 'MODS')
  const ln = await lanes(o, p)
  const open = await task(o, p, { title: 'Still open', lane_id: ln.todo })
  const done = await task(o, p, { title: 'Finished', lane_id: ln.done })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = changes(page)
  await page.goto('/w/acme/p/MODS/labels')
  const c = cards(page)
  await expect(c.modules.getByText('Group work items into modules; each item has at most one.')).toBeVisible()
  await expect(c.modules.getByText('None yet.')).toBeVisible()

  await c.newModule.fill('Launch')
  await c.newModule.press('Enter')
  await expect(c.moduleNames).toHaveText(['Launch'])
  await expect.poll(() => sent.length).toBe(1)
  const launch = (sent[0]!.body as { id: string }).id
  expect(sent).toEqual([
    { method: 'POST', path: `/projects/${p.id}/modules`, body: { id: launch, name: 'Launch', description: '' } },
  ])
  const row = c.modules.getByRole('listitem').first()
  await expect(row).toContainText('0 open')
  // Done and archived work items aren't open.
  for (const t of [open, done]) await call(o, 'PATCH', `/tasks/${t.id}`, { module_id: launch })
  await expect(row).toContainText('1 open')
  await call(o, 'POST', `/tasks/${open.id}/archive`)
  await expect(row).toContainText('0 open')
  await call(o, 'POST', `/tasks/${open.id}/restore`)
  await expect(row).toContainText('1 open')

  // Pins are the person's own: Pinned lists the module, and opens the board filtered by it.
  const pinned = page.getByRole('navigation', { name: 'Workspace' }).getByRole('link', { name: /^Pinned/ })
  const before = Number((await pinned.textContent())!.replace(/\D/g, '') || 0)
  // A pin the server hasn't made yet can't be taken away: it has no id there.
  let answer!: () => void
  const answered = new Promise<void>((done) => (answer = done))
  await page.route('**/api/v1/workspaces/*/pins', async (route) => {
    await answered
    await route.continue()
  })
  await row.getByRole('button', { name: 'Pin Launch' }).click()
  await expect(row.getByRole('button', { name: 'Unpin Launch' })).toBeDisabled()
  answer()
  await expect(row.getByRole('button', { name: 'Unpin Launch' })).toBeEnabled()
  await expect(pinned).toHaveText(new RegExp(`${before + 1}$`))
  await expect
    .poll(() => sent[1])
    .toEqual({ method: 'POST', path: `/workspaces/${o.ws}/pins`, body: { kind: 'module', item_id: launch } })
  await pinned.click()
  await page.getByRole('link', { name: 'Module: Launch' }).click()
  await expect(page).toHaveURL('/w/acme/p/MODS')
  await expect(page.getByRole('combobox', { name: 'Module' })).toHaveValue(launch)
  await page.goBack()
  await page.goBack()
  await expect(page).toHaveURL('/w/acme/p/MODS/labels')
  await row.getByRole('button', { name: 'Unpin Launch' }).click()
  await expect(row.getByRole('button', { name: 'Pin Launch' })).toBeVisible()
  await expect(pinned).toHaveText(new RegExp(`${before}$`))
  await expect.poll(() => sent[2]).toMatchObject({ method: 'DELETE', path: expect.stringMatching(/^\/pins\//) })

  // Renaming keeps the description.
  await call(o, 'PATCH', `/modules/${launch}`, { description: 'The first release' })
  await row.getByRole('button', { name: 'Rename Launch' }).click()
  const field = c.modules.getByRole('textbox', { name: 'New name for the module Launch' })
  await expect(row.getByText('1 open')).toBeVisible()
  await field.fill('Release')
  await field.press('Enter')
  await expect(c.moduleNames).toHaveText(['Release'])
  await expect.poll(() => sent[3]).toEqual({
    method: 'PATCH',
    path: `/modules/${launch}`,
    body: { name: 'Release', description: 'The first release' },
  })

  // Two work items are in it: deleting asks, and they stay, without a module.
  await c.modules.getByRole('button', { name: 'Delete Release' }).click()
  const ask = page.getByRole('dialog', { name: 'Delete the module Release?' })
  await expect(ask).toContainText(
    "2 work items are in this module. Deleting it leaves them without a module (their history keeps its name), and this can't be undone.",
  )
  await ask.getByRole('button', { name: 'Delete module' }).click()
  await expect(c.modules.getByText('None yet.')).toBeVisible()
  await expect.poll(() => sent[4]).toEqual({ method: 'DELETE', path: `/modules/${launch}`, body: null })
  await expect.poll(async () => (await stored(o, open.id)).module_id).toBeNull()
  const history = await call<TaskChange[]>(o, 'GET', `/tasks/${open.id}/history`)
  expect(history[0]).toMatchObject({ field: 'module', old_value: 'Release', new_value: '' })
  expect(problems).toEqual([])
})

test("viewers see labels and modules and pin modules, but change nothing; offline, nothing can be changed", async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Looked at', 'LOOKD', 'private')
  await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Visual', color: 'pink' })
  const m = await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'Phase one' })
  const viewer = await join(o, playwright, baseURL!, {
    name: 'Vik Viewer',
    email: 'vik.viewer@example.com',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const page = await signedIn(browser, viewer.email)
  const problems = await watch(page)
  const sent = changes(page)
  await page.goto('/w/acme/p/LOOKD/labels')
  const c = cards(page)
  await expect(c.labelNames).toHaveText(['Visual'])
  await expect(c.moduleNames).toHaveText(['Phase one'])
  await expect(c.labels.getByText("Click a label's dot to change its color.")).toHaveCount(0)
  await expect(page.getByRole('main').getByRole('button', { name: /^(Color of|Rename|Delete|Add)/ })).toHaveCount(0)
  await expect(page.getByRole('main').getByRole('textbox')).toHaveCount(0)
  await c.modules.getByRole('button', { name: 'Pin Phase one' }).click()
  await expect(c.modules.getByRole('button', { name: 'Unpin Phase one' })).toBeEnabled()
  await expect
    .poll(() => sent)
    .toEqual([{ method: 'POST', path: `/workspaces/${o.ws}/pins`, body: { kind: 'module', item_id: m.id } }])

  // An editor, offline: every change waits for the connection, a rename being typed too.
  const editor = await signedIn(browser, OWNER.email)
  const watched = await watch(editor)
  await editor.goto('/w/acme/p/LOOKD/labels')
  const e = cards(editor)
  await e.labels.getByRole('button', { name: 'Rename Visual' }).click()
  const field = e.labels.getByRole('textbox', { name: 'New name for the label Visual' })
  await field.fill('Look')
  await editor.context().setOffline(true)
  await expect(connection(editor)).not.toContainText('Connected')
  await expect(e.labels.getByRole('button', { name: 'Save' })).toBeDisabled()
  await field.press('Enter')
  await expect(field).toHaveValue('Look')
  await field.press('Escape')
  for (const button of [
    e.labels.getByRole('button', { name: 'Color of Visual: pink' }),
    e.labels.getByRole('button', { name: 'Rename Visual' }),
    e.labels.getByRole('button', { name: 'Delete Visual' }),
    e.modules.getByRole('button', { name: 'Pin Phase one' }),
    e.modules.getByRole('button', { name: 'Rename Phase one' }),
    e.modules.getByRole('button', { name: 'Delete Phase one' }),
  ]) {
    await expect(button).toBeDisabled()
    await expect(button).toHaveAttribute('title', OFFLINE)
  }
  await expect(e.newLabel).toBeDisabled()
  await expect(e.newModule).toBeDisabled()
  await editor.context().setOffline(false)
  await expect(connection(editor)).toContainText('Connected')
  await e.labels.getByRole('button', { name: 'Rename Visual' }).click()
  await field.fill('Look')
  await field.press('Enter')
  await expect(e.labelNames).toHaveText(['Look'])
  await expect(c.labelNames).toHaveText(['Look'])
  expect(problems).toEqual([])
  expect(watched).toEqual([])
})

test('the archive lists archived work items, last archived first; each opens over it, and editors restore them', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Attic', 'ATTIC')
  const ln = await lanes(o, p)
  const first = await task(o, p, { title: 'Archived first', lane_id: ln.todo })
  const second = await task(o, p, { title: 'Archived second', lane_id: ln.doing })
  await task(o, p, { title: 'Still here', lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = changes(page)
  await page.goto('/w/acme/p/ATTIC/archive')
  await expect(page).toHaveTitle('Archive · Attic · Acme')
  const main = page.getByRole('main')
  await expect(main.getByText('Nothing archived.')).toBeVisible()
  await expect(
    main.getByText(
      'Archived work items are hidden from the board and from search. Restoring puts one back in its lane, with its history.',
    ),
  ).toBeVisible()
  await call(o, 'POST', `/tasks/${first.id}/archive`)
  await call(o, 'POST', `/tasks/${second.id}/archive`)
  const rows = main.getByRole('listitem')
  await expect(rows).toHaveCount(2)
  await expect(rows.locator('.t')).toHaveText(['Archived second', 'Archived first'])

  // A row opens the item over the archive, with its Archived chip; closing it is the archive again.
  const link = rows.getByRole('link', { name: /Archived second/ })
  await link.click()
  await expect(page).toHaveURL('/w/acme/p/ATTIC/archive?item=ATTIC-2')
  const sheet = page.getByRole('dialog', { name: 'ATTIC-2 Archived second' })
  await expect(sheet.locator('.sh .chip', { hasText: 'Archived' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL('/w/acme/p/ATTIC/archive')
  await expect(link).toBeFocused()

  // Restore puts it back in its lane; the keyboard goes to the next row's Restore.
  await rows.getByRole('button', { name: 'Restore ATTIC-2' }).click()
  await expect(rows.locator('.t')).toHaveText(['Archived first'])
  await expect(rows.getByRole('button', { name: 'Restore ATTIC-1' })).toBeFocused()
  await expect.poll(() => sent).toEqual([{ method: 'POST', path: `/tasks/${second.id}/restore`, body: null }])
  await page.keyboard.press('Enter')
  await expect(main.getByText('Nothing archived.')).toBeVisible()
  await expect(page.locator('.tabs [aria-current="page"]')).toBeFocused()
  await expect.poll(() => sent[1]).toEqual({ method: 'POST', path: `/tasks/${first.id}/restore`, body: null })
  await page.getByRole('link', { name: 'Board', exact: true }).click()
  await expect(page.getByRole('region', { name: 'In Progress', exact: true })).toContainText('Archived second')
  await expect(page.getByRole('region', { name: 'To Do', exact: true })).toContainText('Archived first')

  // A viewer sees the archive without Restore; offline, Restore waits.
  await call(o, 'POST', `/tasks/${first.id}/archive`)
  const viewer = await join(o, playwright, baseURL!, { name: 'Ava Archive', email: 'ava.archive@example.com' })
  await call(o, 'PUT', `/projects/${p.id}/members/${viewer.id}`, { role: 'viewer' })
  const other = await signedIn(browser, viewer.email)
  await other.goto('/w/acme/p/ATTIC/archive')
  await expect(other.getByRole('main').getByRole('listitem')).toHaveCount(1)
  await expect(other.getByRole('main').getByRole('button', { name: /^Restore/ })).toHaveCount(0)
  await page.goto('/w/acme/p/ATTIC/archive')
  const restore = rows.getByRole('button', { name: 'Restore ATTIC-1' })
  await expect(restore).toBeEnabled()
  await expect(connection(page)).toContainText('Connected')
  await page.context().setOffline(true)
  await expect(restore).toBeDisabled()
  await expect(restore).toHaveAttribute('title', OFFLINE)
  await page.context().setOffline(false)
  await expect(restore).toBeEnabled()
  expect(problems).toEqual([])
})
