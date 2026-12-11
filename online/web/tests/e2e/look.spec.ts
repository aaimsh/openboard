// M6's project look on the web: Project Settings (the name, key, notes and icon, saved together),
// Change Icon (each pick saved at once), and the theme editor (shown live on the sidebar and the
// page, saved when it closes); only a project's managers change these. Settings' "Project themes"
// say where a theme shows. Each is checked where it shows: the header, the sidebar, behind the page,
// the address, what the page sends, and the server.
import { expect, test, type Locator, type Page } from '@playwright/test'
import { KEY_RULE } from '../../src/lib/state/rules.ts'
import { hsbFromHex } from '../../src/lib/theme-editor.ts'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import type { ProjectBundle } from '../../src/lib/types/ProjectBundle.ts'
import type { Theme } from '../../src/lib/types/Theme.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER, WORKSPACE } from './people.ts'
import { lanes, project, task, type Made } from './projects.ts'
import { connection, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1600, height: 900 } })

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const workspaceMenu = (page: Page) => sidebar(page).getByRole('button', { name: WORKSPACE, exact: true })
const header = (page: Page) => page.getByRole('main').locator('.head')
const title = (page: Page) => header(page).getByRole('heading', { level: 1 })
/** The project's glyph in its header. */
const glyph = (page: Page) => header(page).locator('[data-project-icon] .glyph')
const gear = (page: Page) => page.getByRole('button', { name: 'Project Settings…', exact: true })
const iconButton = (page: Page) => page.getByRole('button', { name: 'Change Icon…', exact: true })
const settings = (page: Page) => page.getByRole('dialog', { name: 'Project Settings', exact: true })
const picker = (page: Page) => page.getByRole('dialog', { name: 'Change Icon', exact: true })
const editor = (page: Page) => page.getByRole('dialog', { name: 'Edit Theme', exact: true })
const tab = (page: Page, name: string) =>
  page.getByRole('navigation', { name: 'Project' }).getByRole('link', { name, exact: true })
/** A menu item or a Cmd-K row by its name, whatever key it shows. */
const named = (items: Locator, name: string) => items.filter({ has: items.page().getByText(name, { exact: true }) })
const options = (page: Page) => page.getByRole('listbox', { name: 'Results' }).getByRole('option')
const drawn = (page: Page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(done)))
/** A color as this browser writes it in what it computes (Chromium keeps 8 bits of alpha: 0.077 is 0.08). */
const written = (page: Page, color: string) =>
  page.evaluate((c) => {
    const probe = document.createElement('i')
    probe.style.color = c
    document.body.append(probe)
    const computed = getComputedStyle(probe).color
    probe.remove()
    return computed
  }, color)

/** The sidebar's tint as the browser draws it ('none' without one), its light or dark, and its grain. */
const sidebarTint = (page: Page) => sidebar(page).evaluate((nav) => getComputedStyle(nav).backgroundImage)
const sidebarScheme = (page: Page) => sidebar(page).evaluate((nav) => getComputedStyle(nav).colorScheme)
/** What the sidebar's grey text is drawn with. */
const greys = (page: Page) => sidebar(page).evaluate((nav) => getComputedStyle(nav).getPropertyValue('--mute').trim())
const sidebarGrain = (page: Page) =>
  sidebar(page).evaluate((nav) => {
    const style = getComputedStyle(nav, '::before')
    return { image: style.backgroundImage, opacity: style.opacity }
  })
/** The tint behind the page, and its grain. */
const wash = (page: Page) =>
  page.getByRole('main').evaluate((main) => getComputedStyle(main, '::before').backgroundImage)
const washGrain = (page: Page) =>
  page.getByRole('main').evaluate((main) => {
    const style = getComputedStyle(main, '::after')
    return { image: style.backgroundImage, opacity: style.opacity }
  })

/** What the page asks the server to change in its projects, in order. */
function patches(page: Page): object[] {
  const sent: object[] = []
  page.on('request', (r) => {
    if (r.method() === 'PATCH' && /^\/api\/v1\/projects\/[^/]+$/.test(new URL(r.url()).pathname)) {
      sent.push(r.postDataJSON() as object)
    }
  })
  return sent
}

async function stored(o: Owner, p: Made) {
  return (await call<ProjectBundle>(o, 'GET', `/projects/${p.id}/snapshot`)).project
}

async function opened(page: Page, address: string) {
  await page.goto(address)
  await expect(connection(page)).toContainText('Connected')
}

test('Project Settings: Save sends what changed, Cancel keeps nothing, and the address follows a new key', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Kite works', 'KITE')
  await project(o, 'Glass studio', 'GLAS')
  const ln = await lanes(o, p)
  await task(o, p, { title: 'Fly the red kite', lane_id: ln.todo, on_top: false })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = patches(page)
  await opened(page, '/w/acme/p/KITE')

  // The gear beside the tabs opens it, the keyboard in the name; Save with nothing changed sends
  // nothing, and the keyboard goes back to the gear.
  const name = settings(page).getByRole('textbox', { name: 'Name', exact: true })
  const key = settings(page).getByRole('textbox', { name: 'Key', exact: true })
  const notes = settings(page).getByRole('textbox', { name: 'Notes', exact: true })
  const save = settings(page).getByRole('button', { name: 'Save', exact: true })
  await gear(page).click()
  await expect(name).toBeFocused()
  await expect(name).toHaveValue('Kite works')
  await expect(key).toHaveValue('KITE')
  await expect(notes).toHaveValue('')
  await expect(settings(page).getByText('Work items show as KITE-12', { exact: true })).toBeVisible()
  await save.click()
  await expect(settings(page)).toHaveCount(0)
  await expect(gear(page)).toBeFocused()

  // The name, what it is for, and an icon (a new project's is a folder), which shows as picked
  // before it is saved; Save sends them.
  const drawing = glyph(page).locator('svg path')
  await expect(drawing).toHaveCount(1)
  const folder = (await drawing.getAttribute('d'))!
  await gear(page).click()
  await name.fill('Kite workshop')
  await notes.fill('Kites for the spring fair.')
  const picked = settings(page).locator('.who .glyph svg path')
  await expect(picked).toHaveAttribute('d', folder)
  const icons = settings(page).getByRole('group', { name: 'Icon', exact: true })
  await icons.getByRole('button', { name: 'star', exact: true }).click()
  await expect(picked).not.toHaveAttribute('d', folder)
  const star = (await picked.getAttribute('d'))!
  await expect(drawing).toHaveAttribute('d', folder)
  await save.click()
  await expect(settings(page)).toHaveCount(0)
  await expect(title(page)).toHaveText('Kite workshop')
  await expect(drawing).toHaveAttribute('d', star)
  await expect.poll(() => sent.length).toBe(1)
  expect(sent[0]).toEqual({ name: 'Kite workshop', notes: 'Kites for the spring fair.', icon: 'star.fill' })

  // Cancel and Escape keep nothing.
  await gear(page).click()
  await name.fill('Kite junk')
  await settings(page).getByRole('button', { name: 'Cancel', exact: true }).click()
  await expect(settings(page)).toHaveCount(0)
  await expect(title(page)).toHaveText('Kite workshop')
  await gear(page).click()
  await expect(name).toHaveValue('Kite workshop')
  await notes.fill('Nothing to keep.')
  await page.keyboard.press('Escape')
  await expect(settings(page)).toHaveCount(0)
  await gear(page).click()
  await expect(notes).toHaveValue('Kites for the spring fair.')

  // What can't be saved says why, with the keyboard in the field to fix.
  const why = settings(page).getByRole('alert')
  await name.fill('   ')
  await save.click()
  await expect(why).toHaveText('A project needs a name.')
  await expect(name).toBeFocused()
  await name.fill('Kite workshop')
  await key.fill('glas')
  await save.click()
  await expect(why).toHaveText('Another project already uses the key GLAS.')
  await expect(key).toBeFocused()
  await key.fill('1KITE')
  await key.press('Enter')
  await expect(why).toHaveText(KEY_RULE)
  await expect(key).toBeFocused()
  await expect(settings(page)).toBeVisible()

  // Edit Theme… saves what the sheet has, then opens the theme editor.
  await key.fill('KITE')
  await notes.fill('Kites and their strings.')
  await settings(page).getByRole('button', { name: 'Edit Theme…', exact: true }).click()
  await expect(editor(page)).toBeVisible()
  await expect(settings(page)).toHaveCount(0)
  await expect.poll(() => sent.length).toBe(2)
  expect(sent[1]).toEqual({ notes: 'Kites and their strings.' })
  await page.keyboard.press('Escape')
  await expect(editor(page)).toHaveCount(0)

  // A new key (Return saves): the address says it at once, on the same tab, and Back to the old
  // address finds the project too.
  await tab(page, 'Overview').click()
  await expect(page).toHaveURL(/\/w\/acme\/p\/KITE\/overview$/)
  await gear(page).click()
  await key.fill('kites')
  await expect(settings(page).getByText('Work items show as KITES-12', { exact: true })).toBeVisible()
  await key.press('Enter')
  await expect(settings(page)).toHaveCount(0)
  await expect(page).toHaveURL(/\/w\/acme\/p\/KITES\/overview$/)
  await expect(header(page).locator('.mono')).toHaveText('KITES')
  await expect(tab(page, 'Overview')).toHaveAttribute('aria-current', 'page')
  await expect.poll(() => sent.length).toBe(3)
  expect(sent[2]).toEqual({ key: 'KITES' })
  await page.goBack()
  await expect(page).toHaveURL(/\/w\/acme\/p\/KITES$/)
  await expect(title(page)).toHaveText('Kite workshop')

  // Someone else's new key while a work item is open: the address follows, and the item stays open.
  // Neither the screen nor the item is drawn again (nothing flashes, and nothing typed is lost).
  await page.locator('.card').filter({ hasText: 'Fly the red kite' }).locator('.open').click()
  await expect(page).toHaveURL(/\/w\/acme\/p\/KITES\?item=KITES-1$/)
  const item = page.getByRole('dialog', { name: /-1 Fly the red kite$/ })
  await expect(item).toHaveAccessibleName('KITES-1 Fly the red kite')
  await item.evaluate((d) => (d.dataset.seen = 'before'))
  await header(page).evaluate((h) => (h.dataset.seen = 'before'))
  await call(o, 'PATCH', `/projects/${p.id}`, { key: 'KTW' })
  await expect(page).toHaveURL(/\/w\/acme\/p\/KTW\?item=KTW-1$/)
  await expect(item).toHaveAccessibleName('KTW-1 Fly the red kite')
  await expect(item).toHaveAttribute('data-seen', 'before')
  await expect(header(page)).toHaveAttribute('data-seen', 'before')
  await expect(header(page).locator('.mono')).toHaveText('KTW')
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL(/\/w\/acme\/p\/KTW$/)

  // Someone else's changes while the sheet is open: it stays open (the address follows their key),
  // and Save sends only what this person changed, never undoing theirs.
  await gear(page).click()
  await call(o, 'PATCH', `/projects/${p.id}`, { name: 'Kite hall', key: 'KTWO' })
  await expect(page).toHaveURL(/\/w\/acme\/p\/KTWO$/)
  await expect(title(page)).toHaveText('Kite hall')
  await expect(settings(page)).toBeVisible()
  await expect(name).toHaveValue('Kite workshop')
  await notes.fill('Kites, strings and reels.')

  // Offline, Save is refused and the sheet keeps what was typed; once back, it saves.
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await save.click()
  await expect(page.locator('#toasts').getByRole('button', { name: OFFLINE })).toHaveCount(1)
  await expect(settings(page)).toBeVisible()
  await expect(notes).toHaveValue('Kites, strings and reels.')
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await save.click()
  await expect(settings(page)).toHaveCount(0)
  await expect.poll(() => sent.length).toBe(4)
  expect(sent[3]).toEqual({ notes: 'Kites, strings and reels.' })
  await expect(title(page)).toHaveText('Kite hall')

  // A page that never saw the old key doesn't know it.
  await opened(page, '/w/acme/p/KITE')
  await expect(page.getByRole('heading', { level: 1, name: 'Not found' })).toBeVisible()
  expect(sent).toHaveLength(4)
  expect(await stored(o, p)).toMatchObject({
    name: 'Kite hall',
    key: 'KTWO',
    notes: 'Kites, strings and reels.',
    icon: 'star.fill',
  })
  expect(problems).toEqual([])
})

test('only its managers change a project’s look, and everyone sees a change at once', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Dye house', 'DYEH')
  const ivo = await join(o, playwright, baseURL!, { name: 'Ivo Iconsmith', email: 'ivo.iconsmith@example.com' })
  const tess = await join(o, playwright, baseURL!, {
    name: 'Tess Tintwright',
    email: 'tess.tintwright@example.com',
    projects: [{ project_id: p.id, role: 'manager' }],
  })

  // A member edits an open project's work but not its look: no gear, an icon that isn't a button,
  // keys that do nothing, menu items that are off, and nothing in Cmd-K.
  const member = await signedIn(browser, ivo.email)
  const problems = await watch(member)
  await opened(member, '/w/acme/p/DYEH')
  await expect(gear(member)).toHaveCount(0)
  await expect(iconButton(member)).toHaveCount(0)
  await expect(glyph(member).locator('svg')).toHaveCount(1)
  for (const keys of ['Shift+S', 'Shift+O', 'Shift+T']) {
    await member.keyboard.press(keys)
    await drawn(member)
    await expect(member.getByRole('dialog'), keys).toHaveCount(0)
  }
  await workspaceMenu(member).click()
  for (const name of ['Project Settings…', 'Change Icon…', 'Edit Theme…']) {
    await expect(named(member.getByRole('menuitem'), name)).toHaveAttribute('aria-disabled', 'true')
  }
  await member.keyboard.press('Escape')
  await member.keyboard.press('ControlOrMeta+k')
  await member.keyboard.type('Dye house')
  await expect(options(member).filter({ hasText: 'Dye house' }).first()).toBeVisible()
  await expect(options(member).filter({ hasText: /Project Settings for|Change Icon of|Edit Theme of/ })).toHaveCount(0)
  await member.keyboard.press('Escape')

  // What its managers change shows at once on everyone's page: its icon, and its theme.
  await call(o, 'PATCH', `/projects/${p.id}`, {
    icon: '🧶',
    theme: { colors: ['#46A758'], mode: 'light', intensity: 80, grain: 0 },
  })
  await expect(glyph(member)).toHaveText('🧶')
  await expect.poll(() => sidebarTint(member)).toContain(await written(member, 'rgb(70 167 88 / 0.69)'))
  await expect.poll(() => sidebarScheme(member)).toBe('light')
  await expect.poll(() => wash(member)).toContain(await written(member, 'rgb(70 167 88 / 0.123)'))

  // A project's manager has them; once no longer its manager, what was open goes, and so do they.
  const manager = await signedIn(browser, tess.email)
  const managerProblems = await watch(manager)
  await opened(manager, '/w/acme/p/DYEH')
  await gear(manager).click()
  await expect(settings(manager)).toBeVisible()
  await call(o, 'PUT', `/projects/${p.id}/members/${tess.id}`, { role: 'editor' })
  await expect(settings(manager)).toHaveCount(0)
  await expect(gear(manager)).toHaveCount(0)
  await expect(iconButton(manager)).toHaveCount(0)
  await manager.keyboard.press('Shift+S')
  await drawn(manager)
  await expect(manager.getByRole('dialog')).toHaveCount(0)

  // An archived project's look can still be changed by its managers.
  await call(o, 'POST', `/projects/${p.id}/archive`)
  const page = await signedIn(browser, OWNER.email)
  const ownerProblems = await watch(page)
  await opened(page, '/w/acme/p/DYEH')
  await expect(header(page).getByText('Archived: read-only', { exact: true })).toBeVisible()
  await page.keyboard.press('Shift+T')
  await expect(editor(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(editor(page)).toHaveCount(0)
  await iconButton(page).click()
  await expect(picker(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(picker(page)).toHaveCount(0)
  await expect(gear(page)).toBeEnabled()
  expect(problems).toEqual([])
  expect(managerProblems).toEqual([])
  expect(ownerProblems).toEqual([])
})

test('Change Icon: under the icon, each pick shows and is saved at once', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Mosaic hall', 'MOSA')
  const ln = await lanes(o, p)
  await task(o, p, { title: 'Lay the tiles', lane_id: ln.doing, on_top: false })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = patches(page)
  await opened(page, '/w/acme/p/MOSA')

  // A new project's icon is a folder. Its managers click it for the picker, which opens under it on
  // the symbols (it isn't an emoji), the keyboard on the first.
  await expect(glyph(page).locator('svg path')).toHaveCount(1)
  await iconButton(page).click()
  await expect(picker(page)).toBeVisible()
  const icon = (await iconButton(page).boundingBox())!
  const box = (await picker(page).boundingBox())!
  expect(Math.abs(box.x - icon.x), 'under the icon').toBeLessThan(1)
  expect(Math.abs(box.y - (icon.y + icon.height + 6)), 'under the icon').toBeLessThan(1)
  const kinds = picker(page).getByRole('group', { name: 'Icon kind', exact: true })
  await expect(kinds.getByRole('button', { name: 'Icon', exact: true })).toHaveAttribute('aria-pressed', 'true')
  const cell = (name: string) => picker(page).getByRole('button', { name, exact: true })
  await expect(cell('star')).toBeFocused()

  // Arrows move along the grid, Return picks; each pick is saved at once and the picker stays open.
  await page.keyboard.press('ArrowRight')
  await expect(cell('bookmark')).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(cell('bookmark')).toHaveAttribute('aria-pressed', 'true')
  await expect(glyph(page).locator('svg path')).toHaveCount(1)
  const bookmark = await glyph(page).locator('svg path').getAttribute('d')
  await cell('star').click()
  await expect(cell('star')).toHaveAttribute('aria-pressed', 'true')
  await expect(cell('bookmark')).toHaveAttribute('aria-pressed', 'false')
  await expect(glyph(page).locator('svg path')).not.toHaveAttribute('d', bookmark!)
  await expect(picker(page)).toBeVisible()
  await cell('star').click()
  await expect(cell('star')).toHaveAttribute('aria-pressed', 'true')

  // Emoji: searched by name, or by category.
  await kinds.getByRole('button', { name: 'Emoji', exact: true }).click()
  const search = picker(page).getByRole('searchbox', { name: 'Search emoji' })
  await expect(search).toBeFocused()
  await search.fill('rocket')
  await cell('rocket').click()
  await expect(glyph(page)).toHaveText('🚀')
  await expect(cell('rocket')).toHaveAttribute('aria-pressed', 'true')
  await search.fill(' xyzzy')
  await expect(picker(page).getByText('No emoji match.', { exact: true })).toBeVisible()
  await search.fill('')
  // A press inside that ends outside (choosing the search's text, say) isn't a click beside it.
  const from = (await search.boundingBox())!
  const shown = (await picker(page).boundingBox())!
  await page.mouse.move(from.x + 10, from.y + from.height / 2)
  await page.mouse.down()
  await page.mouse.move(shown.x + shown.width + 80, from.y + from.height / 2, { steps: 4 })
  await page.mouse.up()
  await expect(picker(page)).toBeVisible()
  const flag = cell('chequered flag')
  await expect(flag).not.toBeInViewport()
  const categories = picker(page).getByRole('group', { name: 'Emoji categories', exact: true })
  await categories.getByRole('button', { name: 'Flags', exact: true }).click()
  await expect(flag).toBeInViewport()

  // The trash button: no icon, which shows as a dot.
  await picker(page).getByRole('button', { name: 'No icon', exact: true }).click()
  await expect(glyph(page).locator('.dot')).toHaveCount(1)

  // A click beside it closes it, and doesn't reach the page under it.
  const card = (await page.locator('.card').filter({ hasText: 'Lay the tiles' }).boundingBox())!
  const [x, y] = [card.x + card.width / 2, card.y + card.height / 2]
  const panel = (await picker(page).boundingBox())!
  expect(x < panel.x || x > panel.x + panel.width || y < panel.y || y > panel.y + panel.height).toBe(true)
  await page.mouse.click(x, y)
  await expect(picker(page)).toHaveCount(0)
  await drawn(page)
  await expect(page).toHaveURL(/\/w\/acme\/p\/MOSA$/)
  await expect(iconButton(page)).toBeFocused()

  // Its key opens it on any tab of the project.
  await tab(page, 'Overview').click()
  await expect(page).toHaveURL(/\/w\/acme\/p\/MOSA\/overview$/)
  await page.keyboard.press('Shift+O')
  await expect(picker(page)).toBeVisible()
  await expect(page).toHaveURL(/\/w\/acme\/p\/MOSA\/overview$/)
  await page.keyboard.press('Escape')
  await expect(picker(page)).toHaveCount(0)

  expect(sent).toEqual([{ icon: 'bookmark.fill' }, { icon: 'star.fill' }, { icon: '🚀' }, { icon: '' }])
  expect((await stored(o, p)).icon).toBe('')
  expect(problems).toEqual([])
})

test('the theme editor: every change shows at once on the sidebar and the page, and closing saves it once', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Paper mill', 'PAPR')
  const theme: Theme = { colors: ['#3D8BF2'], mode: 'auto', intensity: 50, grain: 0 }
  await call(o, 'PATCH', `/projects/${p.id}`, { theme })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = patches(page)
  await opened(page, '/w/acme/p/PAPR')
  await expect.poll(() => sidebarTint(page)).toContain(await written(page, 'rgb(61 139 242 / 0.525)'))

  // It opens beside the sidebar; closing it with nothing changed sends nothing.
  await page.keyboard.press('Shift+T')
  await expect(editor(page)).toBeVisible()
  const side = (await sidebar(page).boundingBox())!
  const box = (await editor(page).boundingBox())!
  expect(Math.abs(box.x - (side.x + side.width + 12)), 'beside the sidebar').toBeLessThan(1)
  expect(Math.abs(box.y - 12)).toBeLessThan(1)
  const modes = editor(page).getByRole('group', { name: 'Sidebar', exact: true })
  await expect(modes.getByRole('button', { name: 'Auto', exact: true })).toHaveAttribute('aria-pressed', 'true')
  await page.keyboard.press('Escape')
  await expect(editor(page)).toHaveCount(0)

  // A swatch: the sidebar, the header and the icon show it at once; nothing is saved yet.
  await page.keyboard.press('Shift+T')
  await editor(page).getByRole('button', { name: '#E5484D', exact: true }).click()
  await expect.poll(() => sidebarTint(page)).toContain(await written(page, 'rgb(229 72 77 / 0.525)'))
  await expect.poll(() => wash(page)).toContain(await written(page, 'rgb(229 72 77 / 0.077)'))
  const red = await written(page, '#E5484D')
  await expect.poll(() => glyph(page).evaluate((g) => getComputedStyle(g).backgroundImage)).toContain(red)
  // The header: the first color, faint (24 of 255).
  const faint = await written(page, '#E5484D18')
  await expect.poll(() => header(page).evaluate((h) => getComputedStyle(h).backgroundImage)).toContain(faint)
  expect((await stored(o, p)).theme).toEqual(theme)

  // Up to three colors; minus takes away the one selected.
  const handles = editor(page).getByRole('button', { name: /^Color \d: #[0-9A-F]{6}$/ })
  const hex = async (n: number) => (await handles.nth(n - 1).getAttribute('aria-label'))!.slice(-7)
  const add = editor(page).getByRole('button', { name: 'Add a color', exact: true })
  const remove = editor(page).getByRole('button', { name: 'Remove the selected color', exact: true })
  await expect(handles).toHaveCount(1)
  await expect(remove).toBeDisabled()
  await add.click()
  await add.click()
  await expect(handles).toHaveCount(3)
  await expect(add).toBeDisabled()
  await remove.click()
  await expect(handles).toHaveCount(2)
  // The icon goes from the first color to the second.
  const blend = `${red}, ${await written(page, await hex(2))})`
  await expect.poll(() => glyph(page).evaluate((g) => getComputedStyle(g).backgroundImage)).toContain(blend)

  // Dark: the sidebar, and the editor with it.
  await modes.getByRole('button', { name: 'Dark', exact: true }).click()
  await expect.poll(() => sidebarScheme(page)).toBe('dark')
  await expect.poll(() => sidebarTint(page)).toContain(await written(page, 'rgb(229 72 77 / 0.42)'))
  await expect(editor(page)).toHaveCSS('color-scheme', 'dark')

  // The big handle turns the whole set: dragged straight left of the center, 60 % of the way out,
  // it is cyan at 60 %, and the other keeps its distance.
  const field = (await editor(page).getByRole('group', { name: 'Colors', exact: true }).boundingBox())!
  const [cx, cy] = [field.x + 312 / 2, field.y + 230 / 2]
  const radius = 230 / 2 - 18
  const big = (await handles.nth(0).boundingBox())!
  await page.mouse.move(big.x + big.width / 2, big.y + big.height / 2)
  await page.mouse.down()
  await page.mouse.move(cx - 0.6 * radius, cy, { steps: 5 })
  await page.mouse.up()
  const [one, two] = [hsbFromHex(await hex(1))!, hsbFromHex(await hex(2))!]
  expect(Math.abs(one.hue - 0.5), `hue of ${await hex(1)}`).toBeLessThan(0.01)
  expect(Math.abs(one.saturation - 0.6), `saturation of ${await hex(1)}`).toBeLessThan(0.01)
  expect(Math.abs(((two.hue - one.hue + 1) % 1) - 0.18), `${await hex(2)} after ${await hex(1)}`).toBeLessThan(0.01)
  expect(Math.abs(two.saturation - one.saturation)).toBeLessThan(0.01)

  // The wave: how strongly it tints, from none.
  const intensity = editor(page).getByRole('slider', { name: 'Intensity' })
  const wave = (await intensity.boundingBox())!
  await page.mouse.move(wave.x + wave.width / 2, wave.y + wave.height / 2)
  await page.mouse.down()
  await page.mouse.move(wave.x - 40, wave.y + wave.height / 2, { steps: 4 })
  await page.mouse.up()
  await expect(intensity).toHaveAttribute('aria-valuenow', '0')

  // The dial: grain, straight up its middle; keys move it too.
  const grain = editor(page).getByRole('slider', { name: 'Grain' })
  const dial = (await grain.boundingBox())!
  await page.mouse.click(dial.x + dial.width / 2, dial.y + dial.height / 2 - 20)
  await expect(grain).toHaveAttribute('aria-valuenow', '50')
  await grain.press('ArrowRight')
  await expect(grain).toHaveAttribute('aria-valuenow', '51')
  await grain.press('ArrowLeft')
  await expect(grain).toHaveAttribute('aria-valuenow', '50')

  // A swatch moves the set to it, and brings the tint back.
  await editor(page).getByRole('button', { name: '#0090FF', exact: true }).click()
  await expect(handles.nth(0)).toHaveAttribute('aria-label', 'Color 1: #0090FF')
  await expect(intensity).toHaveAttribute('aria-valuenow', '50')
  const second = await hex(2)

  // A click beside it closes it (the gear under it doesn't open), and saves the theme, once.
  const at = (await gear(page).boundingBox())!
  await page.mouse.click(at.x + at.width / 2, at.y + at.height / 2)
  await expect(editor(page)).toHaveCount(0)
  await drawn(page)
  await expect(page.getByRole('dialog')).toHaveCount(0)
  const saved: Theme = { colors: ['#0090FF', second], mode: 'dark', intensity: 50, grain: 50 }
  await expect.poll(() => sent.length).toBe(1)
  expect(sent).toEqual([{ theme: saved }])
  await expect.poll(async () => (await stored(o, p)).theme).toEqual(saved)

  // As saved: a dark sidebar with grain, and grain behind the page in the app's own light.
  await expect.poll(() => sidebarTint(page)).toContain(await written(page, 'rgb(0 144 255 / 0.42)'))
  await expect.poll(() => sidebarScheme(page)).toBe('dark')
  await expect.poll(() => sidebarGrain(page)).toEqual({ image: expect.stringMatching(/^url\("blob:/), opacity: '0.04' })
  await expect.poll(() => washGrain(page)).toEqual({ image: expect.stringMatching(/^url\("blob:/), opacity: '0.035' })
  const blue = await written(page, '#0090FF')
  await expect.poll(() => glyph(page).evaluate((g) => getComputedStyle(g).backgroundImage)).toContain(blue)

  // Once it is closed, someone else's theme shows as theirs.
  await call(o, 'PATCH', `/projects/${p.id}`, {
    theme: { colors: ['#46A758'], mode: 'light', intensity: 50, grain: 0 },
  })
  await expect.poll(() => sidebarTint(page)).toContain(await written(page, 'rgb(70 167 88 / 0.525)'))
  await expect.poll(() => sidebarScheme(page)).toBe('light')
  expect(sent).toHaveLength(1)
  expect(problems).toEqual([])
})

test('Settings say where a project’s theme shows; its pages show it, the workspace’s don’t', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Loom room', 'LOOM')
  await call(o, 'PATCH', `/projects/${p.id}`, { theme: { colors: ['#3D8BF2'], mode: 'auto', intensity: 50, grain: 0 } })
  const plan = await call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, { title: 'Warp plan', project_id: p.id })
  const rota = await call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, { title: 'Loom rota' })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)

  // Sidebar and window, at first: the sidebar takes the colors, and the page faintly.
  await opened(page, '/w/acme/p/LOOM')
  const [side, behind] = [
    await written(page, 'rgb(61 139 242 / 0.525)'),
    await written(page, 'rgb(61 139 242 / 0.077)'),
  ]
  await expect.poll(() => sidebarTint(page)).toContain(side)
  await expect.poll(() => wash(page)).toContain(behind)
  await expect.poll(() => sidebarScheme(page)).toBe('light')
  // Its grey text is its own text color, partly clear, so it shows on any color.
  expect(await greys(page)).toMatch(/^color-mix\(/)
  // Auto follows the app's light or dark.
  await page.emulateMedia({ colorScheme: 'dark' })
  await expect.poll(() => sidebarScheme(page)).toBe('dark')
  await expect.poll(() => sidebarTint(page)).toContain(await written(page, 'rgb(61 139 242 / 0.42)'))
  await page.emulateMedia({ colorScheme: 'light' })
  await expect.poll(() => sidebarScheme(page)).toBe('light')

  // Its pages too; not a page of the workspace's, nor Home.
  await opened(page, `/w/acme/d/${plan.id}`)
  await expect(header(page).getByRole('heading', { level: 1, name: 'Warp plan', exact: true })).toBeVisible()
  await expect.poll(() => sidebarTint(page)).toContain(side)
  await expect.poll(() => wash(page)).toContain(behind)
  await opened(page, `/w/acme/d/${rota.id}`)
  await expect(header(page).getByRole('heading', { level: 1, name: 'Loom rota', exact: true })).toBeVisible()
  expect(await sidebarTint(page)).toBe('none')
  expect(await wash(page)).toBe('none')
  await opened(page, '/w/acme')
  expect(await sidebarTint(page)).toBe('none')
  expect(await wash(page)).toBe('none')

  // Sidebar only, then Off.
  const choice = (name: string) =>
    page.getByRole('radiogroup', { name: 'Project themes', exact: true }).getByRole('radio', { name, exact: true })
  await opened(page, '/w/acme/settings')
  await expect(choice('Sidebar and window')).toBeChecked()
  await choice('Sidebar only').check()
  await opened(page, '/w/acme/p/LOOM')
  await expect.poll(() => sidebarTint(page)).toContain(side)
  expect(await wash(page)).toBe('none')
  await opened(page, '/w/acme/settings')
  await choice('Off').check()
  await opened(page, '/w/acme/p/LOOM')
  await expect(title(page)).toHaveText('Loom room')
  expect(await sidebarTint(page)).toBe('none')
  expect(await wash(page)).toBe('none')
  expect(await greys(page)).not.toMatch(/^color-mix\(/)
  // The sidebar is the page's own again, in its light or dark.
  expect(await sidebarScheme(page)).toBe(
    await page.evaluate(() => getComputedStyle(document.documentElement).colorScheme),
  )
  expect(problems).toEqual([])
})
