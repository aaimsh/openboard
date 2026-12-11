// M6's Pinned: the person's own pins by project, in the workspace's order of projects, each under
// its project's name. A pin dragged among its project's pins (with the mouse or a finger), or moved
// with Alt and the arrow keys, moves there for the person, in their other browsers too; Unpin takes
// one away. A pin the server hasn't made yet, and every pin while offline, stays where it is.
import { expect, test, type Page } from '@playwright/test'
import { compareAscii } from '../../src/lib/state/text.ts'
import type { PinRecord } from '../../src/lib/types/PinRecord.ts'
import { call, owner } from './owner.ts'
import { lanes, project, task, type Made } from './projects.ts'
import { copyUnder, frames, halfOf, holdOf, lift, type Point } from './rows.ts'
import { connection, join, signIn, signedIn, type Person } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1400, height: 900 } })

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'
const DRAG_NOTE = "Drag a pin to change its place among its project's pins."

type Moved = { pin: string; body: unknown }

/** The pins the page moves, as it asks the server. */
function moves(page: Page): Moved[] {
  const sent: Moved[] = []
  page.on('request', (r) => {
    const move = /^\/api\/v1\/pins\/([^/]+)\/move$/.exec(new URL(r.url()).pathname)
    if (r.method() === 'POST' && move !== null) sent.push({ pin: move[1]!, body: r.postDataJSON() })
  })
  return sent
}

const group = (page: Page, name: RegExp) => page.getByRole('main').getByRole('region', { name })
const rows = (page: Page, name = /^Pinwheel$/) => group(page, name).getByRole('listitem')
const row = (page: Page, title: string) => rows(page).filter({ hasText: title })

/** The person's pins in a project on the server, in their order, by what they pin. */
async function stored(person: Person, p: Made, names: Record<string, string>): Promise<string[]> {
  const pins = await call<PinRecord[]>(person, 'GET', `/projects/${p.id}/pins`)
  pins.sort((a, b) => compareAscii(a.position, b.position) || compareAscii(a.id, b.id))
  return pins.map((pin) => names[pin.item_id] ?? pin.item_id)
}

test('Pinned shows each project’s pins under its name; one dragged, or moved with Alt and the arrows, moves there', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const wheel = await project(o, 'Pinwheel', 'PWHL')
  const kite = await project(o, 'Kite string', 'KSTR')
  const wl = await lanes(o, wheel)
  const one = await task(o, wheel, { title: 'Spoke one', lane_id: wl.todo })
  const two = await task(o, wheel, { title: 'Spoke two', lane_id: wl.todo })
  const three = await task(o, wheel, { title: 'Spoke three', lane_id: wl.todo })
  const hub = await call(o, 'POST', `/projects/${wheel.id}/modules`, { name: 'Wheel hub' })
  const tail = await task(o, kite, { title: 'Kite tail', lane_id: (await lanes(o, kite)).todo })
  const names: Record<string, string> = {
    [one.id]: 'Spoke one',
    [two.id]: 'Spoke two',
    [three.id]: 'Spoke three',
    [hub.id]: 'Wheel hub',
  }
  const pam = await join(o, playwright, baseURL!, { name: 'Pam Pinwright', email: 'pam.pinwright@example.com' })
  const pins: Record<string, string> = {}
  for (const [kind, id] of [
    ['task', one.id],
    ['task', two.id],
    ['task', three.id],
    ['module', hub.id],
    ['task', tail.id],
  ] as const) {
    pins[id] = (await call<PinRecord>(pam, 'POST', `/workspaces/${o.ws}/pins`, { kind, item_id: id })).id
  }
  // An archived project's pins show, under its name, which says so.
  await call(o, 'POST', `/projects/${kite.id}/archive`)
  // The owner's own pin is theirs alone.
  await call(o, 'POST', `/workspaces/${o.ws}/pins`, { kind: 'task', item_id: two.id })

  const page = await signedIn(browser, pam.email)
  const problems = await watch(page)
  const sent = moves(page)
  const other = await signedIn(browser, pam.email)
  for (const p of [page, other]) await p.goto('/w/acme/pinned')
  const headings = page.getByRole('main').getByRole('heading', { level: 2 })
  await expect(headings).toHaveText([/^\s*Pinwheel\s*$/, /^\s*Kite string\s*archived\s*$/])
  await expect(rows(page)).toHaveText([/PWHL-1\s*Spoke one/, /PWHL-2\s*Spoke two/, /Spoke three/, /Module: Wheel hub/])
  await expect(rows(page, /^Kite string/)).toHaveText([/KSTR-1\s*Kite tail/])
  await expect(page.getByText(DRAG_NOTE)).toBeVisible()
  // A project's name opens its board.
  await headings.filter({ hasText: 'Kite string' }).getByRole('link').click()
  await expect(page).toHaveURL('/w/acme/p/KSTR')
  await page.goBack()

  // A press that moves less than a few pixels is a click: the work item opens. One with Shift drags
  // nothing.
  const at = await holdOf(row(page, 'Spoke one'))
  await page.mouse.move(at.x, at.y)
  await page.mouse.down()
  await page.mouse.move(at.x + 2, at.y + 1)
  await frames(page)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await page.mouse.up()
  await expect(page).toHaveURL('/w/acme/pinned?item=PWHL-1')
  await page.keyboard.press('Escape')
  await expect(page).toHaveURL('/w/acme/pinned')
  await page.keyboard.down('Shift')
  await page.mouse.move(at.x, at.y)
  await page.mouse.down()
  await page.mouse.move(at.x + 10, at.y + 40, { steps: 4 })
  await frames(page)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await page.mouse.up()
  await page.keyboard.up('Shift')

  // Dragged with the mouse: a copy follows the pointer, the row waits faded, and a line shows where
  // it would land. Let go, it moves there at once, and the click that ends the drag opens nothing.
  await lift(page, row(page, 'Spoke three'))
  await expect(page.locator('.lifted')).toHaveText('Spoke three')
  await expect(row(page, 'Spoke three')).toHaveClass(/away/)
  await expect(row(page, 'Spoke three')).toHaveCSS('opacity', '0.4')
  const target = await halfOf(row(page, 'Spoke one'), 'upper')
  await page.mouse.move(target.x, target.y, { steps: 6 })
  await expect(row(page, 'Spoke one').locator('.dropline.above')).toBeVisible()
  await expect(page.locator('.dropline')).toHaveCount(1)
  await copyUnder(page, target)
  await page.mouse.up()
  await expect(page.locator('.lifted')).toHaveCount(0)
  await expect(rows(page)).toHaveText([/Spoke three/, /Spoke one/, /Spoke two/, /Wheel hub/])
  await frames(page)
  await expect(page).toHaveURL('/w/acme/pinned')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect.poll(() => sent).toEqual([{ pin: pins[three.id], body: { after: null, before: pins[one.id] } }])
  await expect(rows(other), 'in their other browser too').toHaveText([/Spoke three/, /Spoke one/, /Spoke two/, /hub/])
  await expect.poll(() => stored(pam, wheel, names)).toEqual(['Spoke three', 'Spoke one', 'Spoke two', 'Wheel hub'])

  // Below the last row, the line shows under it.
  await lift(page, row(page, 'Spoke one'))
  const last = await halfOf(row(page, 'Wheel hub'), 'lower')
  await page.mouse.move(last.x, last.y, { steps: 6 })
  await expect(row(page, 'Wheel hub').locator('.dropline.below')).toBeVisible()
  await page.mouse.up()
  await expect(rows(page)).toHaveText([/Spoke three/, /Spoke two/, /Wheel hub/, /Spoke one/])
  await expect.poll(() => sent.at(-1)).toEqual({ pin: pins[one.id], body: { after: pins[hub.id], before: null } })

  // Let go on its own row, it moves nothing and opens nothing.
  await lift(page, row(page, 'Spoke two'))
  await page.mouse.up()
  await frames(page)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await expect(page).toHaveURL('/w/acme/pinned')
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // Over its own place, over another project's pins, or let go after Escape: nothing moves.
  await lift(page, row(page, 'Spoke two'))
  const own = await halfOf(row(page, 'Wheel hub'), 'upper')
  await page.mouse.move(own.x, own.y, { steps: 4 })
  await frames(page)
  await expect(page.locator('.dropline')).toHaveCount(0)
  const end = await halfOf(row(page, 'Spoke one'), 'lower')
  await page.mouse.move(end.x, end.y, { steps: 4 })
  await expect(row(page, 'Spoke one').locator('.dropline.below')).toBeVisible()
  const beside = await halfOf(rows(page, /^Kite string/).first(), 'upper')
  await page.mouse.move(beside.x, beside.y, { steps: 4 })
  await frames(page)
  await expect(page.locator('.dropline')).toHaveCount(0)
  await page.mouse.up()
  await lift(page, row(page, 'Wheel hub'))
  const top = await halfOf(row(page, 'Spoke three'), 'upper')
  await page.mouse.move(top.x, top.y, { steps: 4 })
  await expect(row(page, 'Spoke three').locator('.dropline.above')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.locator('.lifted, .dropline')).toHaveCount(0)
  await page.mouse.up()
  // So does the window losing focus.
  await lift(page, row(page, 'Wheel hub'))
  await page.mouse.move(top.x, top.y, { steps: 4 })
  await expect(row(page, 'Spoke three').locator('.dropline.above')).toBeVisible()
  await page.evaluate(() => window.dispatchEvent(new Event('blur')))
  await expect(page.locator('.lifted, .dropline')).toHaveCount(0)
  await page.mouse.up()
  // And the browser taking the pointer back.
  await lift(page, row(page, 'Wheel hub'))
  await page.mouse.move(top.x, top.y, { steps: 4 })
  await expect(row(page, 'Spoke three').locator('.dropline.above')).toBeVisible()
  await page.evaluate(() =>
    window.dispatchEvent(new PointerEvent('pointercancel', { pointerId: 1, pointerType: 'mouse', isPrimary: true })),
  )
  await expect(page.locator('.lifted, .dropline')).toHaveCount(0)
  await page.mouse.up()
  await frames(page)
  await expect(rows(page)).toHaveText([/Spoke three/, /Spoke two/, /Wheel hub/, /Spoke one/])
  expect(sent).toHaveLength(2)

  // Alt and the arrows move the row whose link has the keyboard, which keeps it; not past an end.
  // The arrows alone move nothing.
  const link = row(page, 'Spoke two').getByRole('link')
  await link.focus()
  await page.keyboard.press('ArrowDown')
  await frames(page)
  await expect(rows(page)).toHaveText([/Spoke three/, /Spoke two/, /Wheel hub/, /Spoke one/])
  expect(sent).toHaveLength(2)
  await page.keyboard.press('Alt+ArrowUp')
  await expect(rows(page)).toHaveText([/Spoke two/, /Spoke three/, /Wheel hub/, /Spoke one/])
  await expect(link).toBeFocused()
  await page.keyboard.press('Alt+ArrowUp')
  await page.keyboard.press('Alt+ArrowDown')
  await page.keyboard.press('Alt+ArrowDown')
  await expect(rows(page)).toHaveText([/Spoke three/, /Wheel hub/, /Spoke two/, /Spoke one/])
  await expect(link).toBeFocused()
  await expect(row(page, 'Spoke two')).toHaveAttribute('aria-keyshortcuts', 'Alt+ArrowUp Alt+ArrowDown')
  await expect.poll(() => sent.length).toBe(5)
  await expect(rows(other)).toHaveText([/Spoke three/, /Wheel hub/, /Spoke two/, /Spoke one/])
  await expect.poll(() => stored(pam, wheel, names)).toEqual(['Spoke three', 'Wheel hub', 'Spoke two', 'Spoke one'])
  // The Unpin button's keys move its row too.
  await row(page, 'Spoke one').getByRole('button', { name: 'Unpin Spoke one' }).focus()
  await page.keyboard.press('Alt+ArrowUp')
  await expect(rows(page)).toHaveText([/Spoke three/, /Wheel hub/, /Spoke one/, /Spoke two/])
  await expect(row(page, 'Spoke one').getByRole('button', { name: 'Unpin Spoke one' })).toBeFocused()

  // Unpin: gone here and in the other browser, and from the sidebar's count; the owner's pin stays.
  // A press on Unpin that moves away drags nothing, and let go away from it unpins nothing.
  const count = page.getByRole('navigation', { name: 'Workspace' }).getByRole('link', { name: /^Pinned/ })
  await expect(count).toHaveText(/5$/)
  const unpinTwo = row(page, 'Spoke two').getByRole('button', { name: 'Unpin Spoke two' })
  const button = (await unpinTwo.boundingBox())!
  await page.mouse.move(button.x + button.width / 2, button.y + button.height / 2)
  await page.mouse.down()
  await page.mouse.move(button.x - 40, button.y - 30, { steps: 4 })
  await frames(page)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await page.mouse.up()
  await expect(rows(page)).toHaveText([/Spoke three/, /Wheel hub/, /Spoke one/, /Spoke two/])
  await unpinTwo.click()
  await expect(rows(page)).toHaveText([/Spoke three/, /Wheel hub/, /Spoke one/])
  await expect(rows(other)).toHaveText([/Spoke three/, /Wheel hub/, /Spoke one/])
  await expect(count).toHaveText(/4$/)
  await expect.poll(async () => (await call<PinRecord[]>(o, 'GET', `/projects/${wheel.id}/pins`)).length).toBe(1)
  // Taken away in the other browser while it is dragged here: the drag ends as the pointer moves.
  await lift(page, row(page, 'Spoke one'))
  await row(other, 'Spoke one').getByRole('button', { name: 'Unpin Spoke one' }).click()
  await expect(rows(page)).toHaveText([/Spoke three/, /Wheel hub/])
  const first = await halfOf(row(page, 'Spoke three'), 'upper')
  await page.mouse.move(first.x, first.y, { steps: 2 })
  await expect(page.locator('.lifted, .dropline')).toHaveCount(0)
  await page.mouse.up()
  await expect(count).toHaveText(/3$/)

  // Offline, pins stay where they are: a drag ends, no note, no drag, Unpin off and saying why, and
  // the keys say why too.
  await lift(page, row(page, 'Wheel hub'))
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await expect(page.locator('.lifted')).toHaveCount(0)
  await page.mouse.up()
  await expect(page.getByText(DRAG_NOTE)).toHaveCount(0)
  const unpin = row(page, 'Wheel hub').getByRole('button', { name: 'Unpin Wheel hub' })
  await expect(unpin).toBeDisabled()
  await expect(unpin).toHaveAttribute('title', OFFLINE)
  await expect(rows(page).first()).not.toHaveAttribute('data-drag')
  const hold = await holdOf(row(page, 'Wheel hub'))
  await page.mouse.move(hold.x, hold.y)
  await page.mouse.down()
  await page.mouse.move(hold.x + 10, hold.y - 40, { steps: 4 })
  await frames(page)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await page.mouse.up()
  await row(page, 'Wheel hub').getByRole('link').focus()
  await page.keyboard.press('Alt+ArrowUp')
  await expect(page.locator('#toasts').getByRole('button', { name: OFFLINE })).toHaveCount(1)
  await expect(rows(page)).toHaveText([/Spoke three/, /Wheel hub/])
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(page.getByText(DRAG_NOTE)).toBeVisible()
  expect(sent).toHaveLength(6)
  expect(problems).toEqual([])
})

test('a pin the server hasn’t made yet stays put, and Pinned says so when nothing is pinned', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Pin wait', 'PWAIT')
  const ln = await lanes(o, p)
  await task(o, p, { title: 'First to wait', lane_id: ln.todo })
  await task(o, p, { title: 'Second to wait', lane_id: ln.todo })
  const nell = await join(o, playwright, baseURL!, { name: 'Nell Nopins', email: 'nell.nopins@example.com' })
  const page = await signedIn(browser, nell.email)
  const problems = await watch(page)
  await page.goto('/w/acme/p/PWAIT?item=PWAIT-1')
  const sheet = page.getByRole('dialog', { name: /^PWAIT-1 / })
  await sheet.getByRole('button', { name: 'Pin', exact: true }).click()
  await expect(sheet.getByRole('button', { name: 'Unpin', exact: true })).toBeEnabled()

  // The second pin's answer is held: on Pinned it can't be moved or taken away yet.
  let answer!: () => void
  const answered = new Promise<void>((done) => (answer = done))
  await page.route('**/api/v1/workspaces/*/pins', async (route) => {
    await answered
    await route.continue()
  })
  await page.goto('/w/acme/p/PWAIT?item=PWAIT-2')
  await page
    .getByRole('dialog', { name: /^PWAIT-2 / })
    .getByRole('button', { name: 'Pin', exact: true })
    .click()
  await page.keyboard.press('Escape')
  await page
    .getByRole('navigation', { name: 'Workspace' })
    .getByRole('link', { name: /^Pinned/ })
    .click()
  const waiting = group(page, /^Pin wait$/).getByRole('listitem')
  await expect(waiting).toHaveText([/First to wait/, /Second to wait/])
  await expect(waiting.nth(1).getByRole('button', { name: 'Unpin Second to wait' })).toBeDisabled()
  await expect(waiting.nth(1)).not.toHaveAttribute('data-drag')
  await waiting.nth(1).getByRole('link').focus()
  await page.keyboard.press('Alt+ArrowUp')
  await frames(page)
  await expect(waiting).toHaveText([/First to wait/, /Second to wait/])
  answer()
  await expect(waiting.nth(1).getByRole('button', { name: 'Unpin Second to wait' })).toBeEnabled()
  await expect(waiting.nth(1)).toHaveAttribute('data-drag', '')
  await page.unroute('**/api/v1/workspaces/*/pins')

  // Both unpinned, nothing is: the page says how to pin.
  await expect(page.getByText(DRAG_NOTE)).toBeVisible()
  await waiting.nth(1).getByRole('button', { name: 'Unpin Second to wait' }).click()
  await waiting.nth(0).getByRole('button', { name: 'Unpin First to wait' }).click()
  await expect(page.getByRole('main').getByRole('region')).toHaveCount(0)
  await expect(
    page.getByText('Nothing pinned. Open a work item and choose Pin, or pin a module from Labels and modules.'),
  ).toBeVisible()
  await expect(page.getByText(DRAG_NOTE)).toHaveCount(0)
  expect(problems).toEqual([])
})

test('a pin held still a moment under a finger lifts and follows it; one that slides scrolls the page', async ({
  browser,
  browserName,
  playwright,
  baseURL,
}) => {
  test.skip(browserName !== 'chromium', 'touches the screen through Chromium')
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Pin touch', 'PTCH')
  const ln = await lanes(o, p)
  const toby = await join(o, playwright, baseURL!, { name: 'Toby Tapwell', email: 'toby.tapwell@example.com' })
  const made: Record<string, string> = {}
  for (const title of ['Tap one', 'Tap two', 'Tap three']) {
    const t = await task(o, p, { title, lane_id: ln.todo })
    made[t.id] = title
    await call(toby, 'POST', `/workspaces/${o.ws}/pins`, { kind: 'task', item_id: t.id })
  }
  const page = await (await browser.newContext({ hasTouch: true })).newPage()
  await page.goto('/')
  await signIn(page, toby.email)
  const problems = await watch(page)
  await page.goto('/w/acme/pinned')
  const taps = group(page, /^Pin touch$/).getByRole('listitem')
  await expect(taps).toHaveText([/Tap one/, /Tap two/, /Tap three/])
  const cdp = await page.context().newCDPSession(page)
  const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd' | 'touchCancel', at?: Point) =>
    cdp.send('Input.dispatchTouchEvent', { type, touchPoints: at === undefined ? [] : [at] })
  const at = await holdOf(taps.filter({ hasText: 'Tap three' }))

  // A finger that slides before the moment is up is the page's, not a drag; nor a tap that opens.
  await touch('touchStart', at)
  for (let i = 1; i <= 4; i++) await touch('touchMove', { x: at.x, y: at.y - 6 * i })
  await page.waitForTimeout(600)
  await frames(page)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await touch('touchEnd')
  await frames(page)
  await expect(page).toHaveURL('/w/acme/pinned')
  // Nor one that slides a little, less than the page takes to start scrolling.
  await touch('touchStart', at)
  await touch('touchMove', { x: at.x, y: at.y - 5 })
  await touch('touchMove', { x: at.x, y: at.y - 10 })
  await page.waitForTimeout(600)
  await frames(page)
  await expect(page.locator('.lifted')).toHaveCount(0)
  await touch('touchCancel')

  // Held still, it lifts, and goes where the finger takes it.
  const to = await halfOf(taps.filter({ hasText: 'Tap one' }), 'upper')
  await touch('touchStart', at)
  await expect(page.locator('.lifted')).toBeVisible()
  for (let i = 1; i <= 6; i++) await touch('touchMove', { x: at.x, y: at.y + ((to.y - at.y) * i) / 6 })
  await expect(taps.filter({ hasText: 'Tap one' }).locator('.dropline.above')).toBeVisible()
  await touch('touchEnd')
  await expect(page.locator('.lifted')).toHaveCount(0)
  await expect(taps).toHaveText([/Tap three/, /Tap one/, /Tap two/])
  await expect.poll(() => stored(toby, p, made)).toEqual(['Tap three', 'Tap one', 'Tap two'])
  await frames(page)
  await expect(page).toHaveURL('/w/acme/pinned')
  expect(problems).toEqual([])
})

test('a list longer than the window scrolls under a dragged pin, with the wheel and near its ends', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Spool rack', 'SPRK')
  const ln = await lanes(o, p)
  const sid = await join(o, playwright, baseURL!, { name: 'Sid Scrollwell', email: 'sid.scrollwell@example.com' })
  const words = ['one', 'two', 'three', 'four', 'five', 'six', 'seven', 'eight', 'nine', 'ten', 'eleven', 'twelve']
  const names: Record<string, string> = {}
  for (const word of words) {
    const t = await task(o, p, { title: `Spool ${word}`, lane_id: ln.todo })
    names[t.id] = `Spool ${word}`
    await call(sid, 'POST', `/workspaces/${o.ws}/pins`, { kind: 'task', item_id: t.id })
  }
  const page = await signedIn(browser, sid.email)
  const problems = await watch(page)
  await page.setViewportSize({ width: 1400, height: 330 })
  await page.goto('/w/acme/pinned')
  const spools = group(page, /^Spool rack$/).getByRole('listitem')
  const spool = (word: string) => spools.filter({ hasText: `Spool ${word}` })
  await expect(spools).toHaveCount(12)
  const body = page.getByRole('main').locator('.body')
  const scrolled = () => body.evaluate((e) => e.scrollTop)
  expect(await scrolled()).toBe(0)

  // The wheel scrolls the list under the copy, and the line follows to the row now under the
  // pointer.
  await lift(page, spool('one'))
  await page.mouse.wheel(0, 120)
  await expect.poll(scrolled).toBeGreaterThan(100)
  await expect(page.locator('.dropline')).toHaveCount(1)
  await expect(spool('one').locator('.dropline')).toHaveCount(0)

  // Near the list's end, it scrolls on by itself; let go there, the pin goes where the line is.
  const box = (await body.boundingBox())!
  const at = await holdOf(spool('one'))
  const before = await scrolled()
  await page.mouse.move(at.x, box.y + box.height - 4, { steps: 4 })
  await expect.poll(scrolled).toBeGreaterThan(before + 40)
  const end = await body.evaluate((e) => e.scrollHeight - e.clientHeight)
  await expect.poll(scrolled).toBe(end)
  const last = await halfOf(spool('twelve'), 'lower')
  await page.mouse.move(last.x, last.y, { steps: 2 })
  await expect(spool('twelve').locator('.dropline.below')).toBeVisible()
  await page.mouse.up()
  await expect(spools.last()).toContainText('Spool one')
  await expect.poll(async () => (await stored(sid, p, names)).slice(-2)).toEqual(['Spool twelve', 'Spool one'])
  expect(problems).toEqual([])
})
