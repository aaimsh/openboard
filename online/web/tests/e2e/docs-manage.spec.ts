// Keeping pages in order in the browser: New page makes one where the person is, open with its title
// chosen to type over; History lists who saved each version and restores an earlier one as a new
// version; Move puts a page under another or at the top of its place; Archive puts a page away
// with the pages under it and Restore brings them back; the Page menu's keys; Cmd-K finds pages by
// title or text; the composer and a work item's notes offer pages after `@`.
import { expect, test, type Browser, type Locator, type Page } from './fixtures.ts'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { connection, join, signIn } from './team.ts'
import { watch } from './watch.ts'

const MAC = process.platform === 'darwin'
const OFFLINE = 'Offline: nothing can be changed until the connection is back.'
const RESTORED = 'Restored as a new version. Nothing is lost: the current text stays in history.'

/** A browser of the person's own, live on Home, with what its page reports that it shouldn't
 * (answers with `statuses` are expected). */
async function opened(browser: Browser, email: string, statuses?: number[]) {
  const page = await (await browser.newContext()).newPage()
  const problems = await watch(page, statuses)
  await page.goto('/')
  await signIn(page, email)
  await expect(connection(page)).toContainText('Connected')
  return { page, problems }
}

/** Opens an address, live. */
async function at(page: Page, address: string) {
  await page.goto(address)
  await expect(connection(page)).toContainText('Connected')
}

type NewPage = { title: string; project_id?: string; parent_id?: string; content?: string }

async function made(o: Owner, body: NewPage): Promise<DocRecord> {
  return call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, body)
}

const stored = async (o: Owner, doc: string) => call<DocRecord>(o, 'GET', `/docs/${doc}`)

/** A page as the server has it, or null while it isn't there yet (a page just made here). */
async function onServer(o: Owner, doc: string): Promise<DocRecord | null> {
  const response = await o.api.get(`/api/v1/docs/${doc}`)
  return response.status() === 404 ? null : ((await response.json()) as DocRecord)
}

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const sidebarDocs = (page: Page) => sidebar(page).getByRole('list', { name: 'Docs' })
const main = (page: Page) => page.getByRole('main')
const header = (page: Page) => main(page).locator('.head')
const place = (page: Page) => header(page).locator('.place')
const chip = (page: Page) => header(page).getByText('Archived: read-only', { exact: true })
const button = (page: Page, name: string) => header(page).getByRole('button', { name, exact: true })
const titleField = (page: Page) => page.getByRole('textbox', { name: 'Page title' })
const editor = (page: Page) => page.getByRole('textbox', { name: 'Page text' })
const text = (page: Page) => main(page).locator('.md')
const banner = (page: Page) => main(page).locator('.lease')
const toast = (page: Page, name: string) => page.locator('#toasts').getByRole('button', { name })
const pageId = (page: Page) => new URL(page.url()).pathname.split('/').at(-1)!

/** Waits for the page to draw what the last event changed. */
const drawn = (page: Page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(done)))

/** A key as the page shows it in a title: ⇧H on a Mac, Shift+H elsewhere. */
const shifted = (key: string) => (MAC ? `⇧${key}` : `Shift+${key}`)

/** Holds back the editor's code, which comes the first time a page is edited, until the function
 * this returns lets it come. */
async function heldEditor(page: Page): Promise<() => void> {
  let release = () => {}
  const held = new Promise<void>((done) => (release = done))
  await page.route('**/assets/page-editor-*.js', async (route) => {
    await held
    await route.continue()
  })
  return release
}

async function named(rows: Locator, names: string[]) {
  await expect(rows).toHaveCount(names.length)
  for (const [n, name] of names.entries()) await expect(rows.nth(n)).toHaveAccessibleName(name)
}

test('New page makes an Untitled page where the person is, open with its title chosen to type over', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Pottery studio', 'PTRY')
  await join(o, playwright, baseURL!, {
    name: 'Pim Pageview',
    email: 'pim.pageview@example.com',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  await join(o, playwright, baseURL!, {
    name: 'Oona Ovenly',
    email: 'oona.ovenly@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'editor' }],
  })
  const { page, problems } = await opened(browser, OWNER.email, [401, 403])

  // The sidebar's + makes a workspace page, open to edit with "Untitled" chosen: typing replaces
  // it, and Return goes on to the text. The editor's code comes the first time a page is edited:
  // held back here, Return before it came moves the keyboard on to the text once it is here.
  const release = await heldEditor(page)
  await sidebar(page).getByRole('button', { name: 'New page' }).click()
  await expect(page).toHaveURL(/\/w\/acme\/d\/[0-9a-f-]{36}$/)
  const kiln = pageId(page)
  await expect(titleField(page)).toBeFocused()
  await expect(titleField(page)).toHaveValue('Untitled')
  expect(await titleField(page).evaluate((t: HTMLInputElement) => [t.selectionStart, t.selectionEnd])).toEqual([0, 8])
  await expect(place(page)).toHaveText('Workspace ›')
  await page.keyboard.type('Kiln schedule')
  await page.keyboard.press('Enter')
  await drawn(page)
  await expect(titleField(page)).toBeFocused()
  await expect(editor(page)).toHaveCount(0)
  release()
  await expect(editor(page)).toBeFocused()
  await page.unrouteAll({ behavior: 'wait' })
  await page.keyboard.type('Fire on Friday.')
  await expect(header(page).locator('.save')).toHaveText('Saved · v2')
  await expect(sidebarDocs(page).getByRole('link', { name: 'Kiln schedule', exact: true })).toHaveAttribute(
    'aria-current',
    'page',
  )
  await expect
    .poll(() => onServer(o, kiln))
    .toMatchObject({ title: 'Kiln schedule', content: 'Fire on Friday.', project_id: null })

  // A project's Docs tab makes one in the project, and so do N then P there.
  await at(page, '/w/acme/p/PTRY/docs')
  const newPage = main(page).getByRole('button', { name: 'New page' })
  await expect(newPage).toHaveAttribute('title', 'New page (N P)')
  await newPage.click()
  await expect(titleField(page)).toBeFocused()
  await expect(place(page)).toHaveText('Pottery studio ›')
  const glaze = pageId(page)
  await page.keyboard.type('Glaze notes')
  await page.keyboard.press('Enter')
  await expect(editor(page)).toBeFocused()
  await page.goBack()
  await expect(page).toHaveURL('/w/acme/p/PTRY/docs')
  await expect(main(page).getByRole('list', { name: 'Pages' }).getByRole('link')).toHaveText([/Glaze notes/])
  await page.keyboard.press('n')
  await page.keyboard.press('p')
  await expect(titleField(page)).toBeFocused()
  await expect(place(page)).toHaveText('Pottery studio ›')
  await page.keyboard.type('Clay order')
  await page.keyboard.press('Enter')
  await expect.poll(async () => (await onServer(o, pageId(page)))?.title).toBe('Clay order')
  expect((await stored(o, glaze)).project_id).toBe(p.id)

  // Cmd-K's New Page, opened from the sidebar's Search: the new page's title keeps the keyboard.
  await sidebar(page).getByRole('button', { name: 'Search' }).click()
  await page.getByRole('combobox', { name: 'Search' }).fill('new page')
  await page.keyboard.press('Enter')
  await expect(titleField(page)).toBeFocused()
  await expect(place(page)).toHaveText('Pottery studio ›')
  await drawn(page)
  await expect(titleField(page)).toBeFocused()
  await page.keyboard.type('Glaze test')
  await page.keyboard.press('Enter')
  await expect.poll(async () => (await onServer(o, pageId(page)))?.title).toBe('Glaze test')

  // Offline, the sidebar's + waits, and says why.
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  const plus = sidebar(page).getByRole('button', { name: 'New page' })
  await expect(plus).toBeDisabled()
  await expect(plus).toHaveAttribute('title', OFFLINE)
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(plus).toBeEnabled()

  // A page the server doesn't make goes again, and the person is back where they made it; the toast
  // says why.
  await at(page, '/w/acme/p/PTRY/docs')
  await page.route('**/api/v1/workspaces/*/docs', (route) =>
    route.request().method() === 'POST'
      ? route.fulfill({ status: 403, json: { error: { code: 'forbidden', message: 'No pages here today.' } } })
      : route.continue(),
  )
  await newPage.click()
  await expect(toast(page, 'No pages here today.')).toBeVisible()
  await expect(page).toHaveURL('/w/acme/p/PTRY/docs')
  await page.unrouteAll({ behavior: 'wait' })

  // The sidebar's + makes a workspace page from a project's screen too.
  await sidebar(page).getByRole('button', { name: 'New page' }).click()
  await expect(titleField(page)).toBeFocused()
  await expect(place(page)).toHaveText('Workspace ›')
  await page.keyboard.type('Kiln log')
  await page.keyboard.press('Enter')
  await expect.poll(() => onServer(o, pageId(page))).toMatchObject({ title: 'Kiln log', project_id: null })
  expect(problems).toEqual([])

  // A viewer of the project makes no page there: the button is off and says why, and N then P do
  // nothing. Members make workspace pages.
  const pim = await opened(browser, 'pim.pageview@example.com')
  await at(pim.page, '/w/acme/p/PTRY/docs')
  const off = main(pim.page).getByRole('button', { name: 'New page' })
  await expect(off).toBeDisabled()
  await expect(off).toHaveAttribute('title', 'You can view this project, not edit it.')
  await pim.page.keyboard.press('n')
  await pim.page.keyboard.press('p')
  await drawn(pim.page)
  await expect(pim.page).toHaveURL('/w/acme/p/PTRY/docs')
  await expect(sidebar(pim.page).getByRole('button', { name: 'New page' })).toBeEnabled()
  expect(pim.problems).toEqual([])

  // A guest makes none in the workspace (the sidebar has no +), and makes them in their project.
  // Return before the editor's code came, then Tab on: the keyboard stays where it went.
  const oona = await opened(browser, 'oona.ovenly@example.com')
  await expect(sidebar(oona.page).getByRole('button', { name: 'New page' })).toHaveCount(0)
  await at(oona.page, '/w/acme/p/PTRY/docs')
  const letGo = await heldEditor(oona.page)
  await main(oona.page).getByRole('button', { name: 'New page' }).click()
  await expect(titleField(oona.page)).toBeFocused()
  await oona.page.keyboard.type('Oven rota')
  await oona.page.keyboard.press('Enter')
  await oona.page.keyboard.press('Tab')
  const history = button(oona.page, 'History')
  await expect(history).toBeFocused()
  letGo()
  await expect(editor(oona.page)).toBeVisible()
  await drawn(oona.page)
  await expect(history).toBeFocused()
  await oona.page.unrouteAll({ behavior: 'wait' })
  await expect.poll(() => onServer(o, pageId(oona.page))).toMatchObject({ title: 'Oven rota', project_id: p.id })
  expect(oona.problems).toEqual([])
})

test('History lists who saved each version, and restores an earlier one as a new version', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const teo = await join(o, playwright, baseURL!, { name: 'Teo Tidewater', email: 'teo.tidewater@example.com' })
  const tide = await made(o, { title: 'Tide tables', content: 'High tide at six.' })
  await call(teo, 'PUT', `/docs/${tide.id}/content`, { base_version: 1, content: 'High tide at seven.' })
  await call(o, 'PUT', `/docs/${tide.id}/content`, { base_version: 2, content: 'High tide at eight.' })
  const { page, problems } = await opened(browser, OWNER.email)
  await at(page, `/w/acme/d/${tide.id}`)
  await expect(text(page)).toHaveText('High tide at eight.')
  // Read here, a version restored shows at once. (While the person edits the page, their editor
  // takes it once the server did, as it takes others' saves: below.)
  await button(page, 'View').click()

  // Newest first: who saved it, its version, when. Restore is on the earlier ones; the keyboard
  // starts on the dialog, not on a Restore.
  const history = button(page, 'History')
  await expect(history).toHaveAttribute('title', `History (${shifted('H')})`)
  await history.click()
  const dialog = page.getByRole('dialog', { name: 'History of Tide tables' })
  await expect(dialog).toBeFocused()
  const rows = dialog.getByRole('list', { name: 'Versions' }).getByRole('listitem')
  await expect(rows).toHaveText([
    /^MC\s*Edited by Maya Chen\s*v3\s*just now\s*$/,
    /^TT\s*Edited by Teo Tidewater\s*v2\s*just now\s*Restore$/,
    /^MC\s*Created by Maya Chen\s*v1\s*just now\s*Restore$/,
  ])
  // The versions start where the heading does, as the prototype's rows: the list adds no indent.
  const left = async (target: Locator) => (await target.boundingBox())!.x
  expect(await left(rows.first())).toBeCloseTo(await left(dialog.getByRole('heading')), 1)

  // Restoring saves the old text as a new version: the page shows it at once, the toast says so once
  // the server took it, and History lists the restore.
  let answer = () => {}
  const answered = new Promise<void>((done) => (answer = done))
  await page.route('**/api/v1/docs/*/revisions/*/restore', async (route) => {
    await answered
    await route.continue()
  })
  await dialog.getByRole('button', { name: 'Restore v1' }).click()
  await expect(text(page)).toHaveText('High tide at six.')
  await expect(toast(page, RESTORED)).toHaveCount(0)
  answer()
  await expect(toast(page, RESTORED)).toBeVisible()
  await page.unrouteAll({ behavior: 'wait' })
  await expect(rows).toHaveText([
    /^MC\s*Restored by Maya Chen\s*v4/,
    /^MC\s*Edited by Maya Chen\s*v3/,
    /^TT\s*Edited by Teo Tidewater\s*v2/,
    /^MC\s*Created by Maya Chen\s*v1/,
  ])
  await expect.poll(() => stored(o, tide.id)).toMatchObject({ content: 'High tide at six.', version: 4 })
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(history, 'the keyboard goes back').toBeFocused()
  await button(page, 'Edit').click()
  await expect(editor(page).locator(':scope > *')).toHaveText(['High tide at six.'])

  // While someone else edits the page, nothing is restored: the rows say who and when, no more.
  const teoPage = await opened(browser, teo.email)
  await at(teoPage.page, `/w/acme/d/${tide.id}`)
  await editor(teoPage.page).click()
  await teoPage.page.keyboard.press('Control+End')
  await teoPage.page.keyboard.type(' Or seven.')
  await expect(banner(page)).toContainText('Teo Tidewater is editing')
  await page.keyboard.press('Shift+H')
  await expect(dialog).toBeVisible()
  await expect(rows.first()).toContainText('Edited by Teo Tidewater')
  await expect(dialog.getByRole('button', { name: /^Restore/ })).toHaveCount(0)
  // Once they view it, the page is let go, and Restore is back.
  await teoPage.page.getByRole('button', { name: 'View', exact: true }).click()
  await expect(dialog.getByRole('button', { name: /^Restore/ })).toHaveCount(4)

  // Offline, Restore waits, and says why.
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  const restore = dialog.getByRole('button', { name: 'Restore v2' })
  await expect(restore).toBeDisabled()
  await expect(restore).toHaveAttribute('title', OFFLINE)
  // Opened offline, it can't load the versions; it does once the connection is back.
  await page.keyboard.press('Escape')
  await page.keyboard.press('Shift+H')
  await expect(dialog.getByText("Couldn't load the history.")).toBeVisible()
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(rows.first()).toContainText('Edited by Teo Tidewater')
  await expect(restore).toBeEnabled()

  // While the person edits the page, their editor takes the restored text once the server took it.
  await restore.click()
  await expect.poll(async () => (await stored(o, tide.id)).content).toBe('High tide at seven.')
  await expect(editor(page).locator(':scope > *')).toHaveText(['High tide at seven.'])
  expect(problems).toEqual([])
  expect(teoPage.problems).toEqual([])
})

test('Move puts a page under another or at the top of its place, last there, with the pages under it', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Quarry works', 'QRYW')
  await join(o, playwright, baseURL!, {
    name: 'Wynn Wickman',
    email: 'wynn.wickman@example.com',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const map = await made(o, { title: 'Quarry map', project_id: p.id })
  const roads = await made(o, { title: 'Quarry roads', project_id: p.id })
  const gate = await made(o, { title: 'Quarry gate', project_id: p.id, parent_id: roads.id })
  const { page, problems } = await opened(browser, OWNER.email)
  await at(page, `/w/acme/d/${roads.id}`)

  // The places: the top of the project, here now, and its other pages, not those below this one.
  const move = button(page, 'Move…')
  await expect(move).toHaveAttribute('title', `Move… (${shifted('M')})`)
  await move.click()
  const dialog = page.getByRole('dialog', { name: 'Move Quarry roads' })
  await expect(dialog.getByText('Pick where it goes. It goes last there, with the pages under it.')).toBeVisible()
  const places = dialog.getByRole('list', { name: 'Places' }).getByRole('button')
  await named(places, ['Top of Quarry works here', 'Quarry map'])
  await expect(places.first(), 'the keyboard starts where the page is').toBeFocused()
  await expect(places.first()).toHaveAttribute('aria-current', 'true')

  // Under the map: the pages under it go with it.
  await places.nth(1).click()
  await expect(dialog).toHaveCount(0)
  await expect(place(page)).toHaveText('Quarry works › Quarry map ›')
  await expect.poll(async () => (await stored(o, roads.id)).parent_id).toBe(map.id)
  expect((await stored(o, gate.id)).parent_id).toBe(roads.id)

  // Shift-M opens it too, on where the page is now; Cancel changes nothing.
  await page.keyboard.press('Shift+M')
  await expect(dialog).toBeVisible()
  await named(places, ['Top of Quarry works', 'Quarry map here'])
  await expect(places.nth(1)).toBeFocused()
  await expect(places.first()).toHaveCSS('padding-inline-start', '6px')
  await expect(places.nth(1), 'under the top').toHaveCSS('padding-inline-start', '24px')
  await dialog.getByRole('button', { name: 'Cancel' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(move).toBeFocused()
  await expect(place(page)).toHaveText('Quarry works › Quarry map ›')

  // Back to the top, last there, by keyboard.
  await page.keyboard.press('Shift+M')
  await expect(places.nth(1)).toBeFocused()
  await page.keyboard.press('Shift+Tab')
  await expect(places.first()).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(dialog).toHaveCount(0)
  await expect(place(page)).toHaveText('Quarry works ›')
  await expect.poll(async () => (await stored(o, roads.id)).parent_id).toBeNull()

  // Offline, Move and Archive wait, and say why.
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  for (const waits of [move, button(page, 'Archive')]) {
    await expect(waits).toBeDisabled()
    await expect(waits).toHaveAttribute('title', OFFLINE)
  }
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(move).toBeEnabled()

  // Archived by someone meanwhile, the page can't be moved: the dialog closes.
  await page.keyboard.press('Shift+M')
  await expect(dialog).toBeVisible()
  await call(o, 'POST', `/docs/${roads.id}/archive`)
  await expect(dialog).toHaveCount(0)
  await expect(chip(page)).toBeVisible()
  await call(o, 'POST', `/docs/${roads.id}/restore`)
  await expect(chip(page)).toHaveCount(0)
  await at(page, '/w/acme/p/QRYW/docs')
  const rows = main(page).getByRole('list', { name: 'Pages' }).getByRole('link')
  await expect(rows).toHaveText([/Quarry map/, /Quarry roads/, /Quarry gate/])
  await expect(rows.nth(2)).toHaveCSS('padding-inline-start', '24px')
  expect(problems).toEqual([])

  // A viewer reads the page and its history; nothing moves or is archived.
  const wynn = await opened(browser, 'wynn.wickman@example.com')
  await at(wynn.page, `/w/acme/d/${roads.id}`)
  await expect(button(wynn.page, 'History')).toBeVisible()
  await expect(button(wynn.page, 'Move…')).toHaveCount(0)
  await expect(button(wynn.page, 'Archive')).toHaveCount(0)
  await wynn.page.keyboard.press('Shift+M')
  await wynn.page.keyboard.press('Shift+A')
  await drawn(wynn.page)
  await expect(wynn.page.getByRole('dialog')).toHaveCount(0)
  await expect(chip(wynn.page)).toHaveCount(0)
  // Archived, it is still read, and not restored by a viewer.
  await call(o, 'POST', `/docs/${roads.id}/archive`)
  await expect(chip(wynn.page)).toBeVisible()
  await expect(button(wynn.page, 'Restore')).toHaveCount(0)
  await wynn.page.keyboard.press('Shift+A')
  await drawn(wynn.page)
  await expect(chip(wynn.page)).toBeVisible()
  expect(wynn.problems).toEqual([])
})

test('Archive puts a page away with the pages under it, read-only, after saving what was typed; Restore brings them back', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const saul = await join(o, playwright, baseURL!, { name: 'Saul Shelfmark', email: 'saul.shelfmark@example.com' })
  const guide = await made(o, { title: 'Lantern guide', content: 'Light at dusk.' })
  const wicks = await made(o, { title: 'Lantern wicks', parent_id: guide.id })
  const { page, problems } = await opened(browser, OWNER.email)
  await at(page, `/w/acme/d/${guide.id}`)

  // What was typed right before is saved first, then the page and the one under it are archived.
  await editor(page).click()
  await page.keyboard.press('Control+End')
  await page.keyboard.type(' Trim the wicks.')
  const archive = button(page, 'Archive')
  await expect(archive).toHaveAttribute('title', `Archive (${shifted('A')})`)
  await archive.click()
  await expect(chip(page)).toBeVisible()
  const restore = button(page, 'Restore')
  await expect(restore, 'the keyboard stays on the button').toBeFocused()
  await expect(titleField(page)).toHaveCount(0)
  await expect(editor(page)).toHaveCount(0)
  await expect(text(page)).toHaveText('Light at dusk. Trim the wicks.')
  await expect(button(page, 'Move…')).toHaveCount(0)
  await expect(sidebarDocs(page).getByRole('link', { name: 'Lantern guide archived', exact: true })).toHaveClass(
    /\bgone\b/,
  )
  await expect(sidebarDocs(page).getByRole('link', { name: 'Lantern wicks archived', exact: true })).toBeVisible()
  await expect
    .poll(() => stored(o, guide.id))
    .toMatchObject({ content: 'Light at dusk. Trim the wicks.', archived_at: expect.any(String) })
  expect((await stored(o, wicks.id)).archived_at).not.toBeNull()

  // Shift-A restores it, with the page archived with it: editable again, in its place.
  await page.keyboard.press('Shift+A')
  await expect(chip(page)).toHaveCount(0)
  await expect(button(page, 'Archive')).toBeFocused()
  await expect(titleField(page)).toBeVisible()
  const wicksRow = sidebarDocs(page).getByRole('link', { name: 'Lantern wicks', exact: true })
  await expect(wicksRow).toHaveCSS('padding-inline-start', '22px')
  await expect.poll(async () => (await stored(o, wicks.id)).archived_at).toBeNull()

  // Not while someone else edits it: it would turn read-only under their typing.
  const away = await opened(browser, saul.email)
  await at(away.page, `/w/acme/d/${guide.id}`)
  await editor(away.page).click()
  await away.page.keyboard.type('Saul was here. ')
  await expect(banner(page)).toContainText('Saul Shelfmark is editing')
  await expect(button(page, 'Archive')).toHaveCount(0)
  await page.keyboard.press('Shift+A')
  await drawn(page)
  await expect(chip(page)).toHaveCount(0)
  await away.page.getByRole('button', { name: 'View', exact: true }).click()
  await expect(button(page, 'Archive')).toBeVisible()
  expect((await stored(o, guide.id)).archived_at).toBeNull()
  // View lasts until the page is opened again: then it opens to edit.
  await sidebar(away.page).getByRole('link', { name: 'Home', exact: true }).click()
  await sidebarDocs(away.page).getByRole('link', { name: 'Lantern guide', exact: true }).click()
  await expect(button(away.page, 'Edit')).toHaveAttribute('aria-pressed', 'true')
  await expect(editor(away.page)).toBeVisible()
  expect(problems).toEqual([])
  expect(away.problems).toEqual([])
})

test('Cmd-K finds pages by title or text, and the composer and notes offer pages after @', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Orchard checks', 'ORCK')
  await task(o, p, { title: 'Prune the rows', lane_id: (await lanes(o, p)).todo })
  const rota = await made(o, { title: 'Orchard rota', content: 'Pick apples on Tuesday.' })
  const tools = await made(o, { title: 'Orchard tools', content: 'Ladders and baskets.' })
  await call(o, 'POST', `/docs/${tools.id}/archive`)
  const room = await call(o, 'POST', `/workspaces/${o.ws}/channels`, { kind: 'public', name: 'orchard-talk' })
  const { page, problems } = await opened(browser, OWNER.email)
  const k = page.getByRole('dialog', { name: 'Search' })
  const found = (group: string) =>
    k.getByRole('listbox', { name: 'Results' }).getByRole('group', { name: group, exact: true }).getByRole('option')

  // By title, live ones first; by text; Return opens the page.
  await page.keyboard.press('ControlOrMeta+k')
  await expect(k.getByRole('combobox', { name: 'Search' })).toHaveAttribute(
    'placeholder',
    'Search work items, projects, channels, people, pages, messages… or type a command',
  )
  await page.keyboard.type('orchard')
  await named(found('Pages'), ['Orchard rota', 'Orchard tools archived'])
  await k.getByRole('combobox', { name: 'Search' }).fill('apples on tue')
  await named(found('Pages'), ['Orchard rota'])
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(`/w/acme/d/${rota.id}`)
  await expect(k).toHaveCount(0)

  // The composer offers live pages after @, and sends one as a link to it.
  await at(page, `/w/acme/c/${room.id}`)
  const composer = page.getByRole('textbox', { name: 'Message #orchard-talk' })
  await composer.click()
  await page.keyboard.type('See @orchard')
  const list = page.getByRole('listbox', { name: 'Mentions' })
  const offered = (group: string) => list.getByRole('group', { name: group, exact: true }).getByRole('option')
  await named(offered('Pages'), ['Orchard rota'])
  await page.keyboard.press('Enter')
  await expect(composer).toHaveValue('See @Orchard rota ')
  await page.keyboard.press('Enter')
  const link = main(page).locator('.mention.obj', { hasText: 'Orchard rota' })
  await expect(link).toHaveAttribute('href', `/w/acme/d/${rota.id}`)

  // So do a work item's notes.
  await at(page, '/w/acme/p/ORCK?item=ORCK-1')
  const notes = page.getByRole('dialog', { name: /^ORCK-1 / }).getByRole('textbox', { name: 'Notes', exact: true })
  await notes.click()
  await page.keyboard.type('@orchard')
  await named(offered('Pages'), ['Orchard rota'])
  await page.keyboard.press('Escape')
  await expect(list).toHaveCount(0)
  expect(problems).toEqual([])
})
