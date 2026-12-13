// Finding things in chat, and where work items are said: Cmd-K finds channels, people (choosing
// someone opens a direct message) and the messages the server finds, in channels the person can
// see; a work item's sheet lists the messages and other items' notes that mention it, and follows
// what is said; `@` in its notes suggests people and work items, shows people by name and stores
// them as mentions.
import { expect, test, type Browser, type Locator, type Page } from './fixtures.ts'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { MessageRecord } from '../../src/lib/types/MessageRecord.ts'
import type { Snapshot } from '../../src/lib/types/Snapshot.ts'
import type { TaskRecord } from '../../src/lib/types/TaskRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { project, task } from './projects.ts'
import { connection, join, signIn } from './team.ts'
import { watch } from './watch.ts'

// Wide enough for the sheet's two columns.
test.use({ viewport: { width: 1400, height: 900 } })

/** A browser of the person's own, live on Home, with what its page reports that it shouldn't, and
 * the requests it makes to the API (method and path, query included) with what they sent. */
async function opened(browser: Browser, email: string, statuses?: number[]) {
  const page = await (await browser.newContext()).newPage()
  const problems = await watch(page, statuses)
  const requests: { what: string; body: unknown }[] = []
  page.on('request', (r) => {
    const url = new URL(r.url())
    if (!url.pathname.startsWith('/api/v1/')) return
    let body: unknown = null
    try {
      body = r.postDataJSON()
    } catch {
      // No JSON sent.
    }
    requests.push({ what: `${r.method()} ${url.pathname.slice(7)}${url.search}`, body })
  })
  await page.goto('/')
  await signIn(page, email)
  await expect(connection(page)).toContainText('Connected')
  return { page, problems, requests }
}

async function made(o: Owner, body: { kind: 'public' | 'private'; name: string; members?: string[] }) {
  return call<ChannelRecord>(o, 'POST', `/workspaces/${o.ws}/channels`, body)
}

async function post(o: Owner, channel: string, body: string): Promise<MessageRecord> {
  return call<MessageRecord>(o, 'POST', `/channels/${channel}/messages`, { body })
}

const heading = (page: Page) => page.getByRole('heading', { level: 1 })
const home = (page: Page) =>
  page.getByRole('navigation', { name: 'Workspace' }).getByRole('link', { name: 'Home', exact: true })
const composer = (page: Page) => page.getByRole('textbox', { name: /^Message / })
const toast = (page: Page, text: string) => page.locator('#toasts').getByRole('button', { name: text })
const OFFLINE = 'Offline: nothing can be changed until the connection is back.'

/** Rows by their accessible names (an avatar beside a name is hidden from them). */
async function named(rows: Locator, names: (string | RegExp)[]) {
  await expect(rows).toHaveCount(names.length)
  for (const [n, name] of names.entries()) await expect(rows.nth(n)).toHaveAccessibleName(name)
}

/** Cmd-K, open, with what it lists. */
function palette(page: Page) {
  const dialog = page.getByRole('dialog', { name: 'Search' })
  const results = dialog.getByRole('listbox', { name: 'Results' })
  return {
    dialog,
    field: dialog.getByRole('combobox', { name: 'Search' }),
    /** The rows of one group, by what they say. */
    group: (name: string) => results.getByRole('group', { name, exact: true }).getByRole('option'),
    said: dialog.locator('.res'),
  }
}

test('Cmd-K finds channels, people and messages the person can see, and opens them', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const fay = await join(o, playwright, baseURL!, { name: 'Fay Finder', email: 'fay.finder@example.com' })
  const pip = await join(o, playwright, baseURL!, { name: 'Pip Pinged', email: 'pip.pinged@example.com' })
  const hal = await join(o, playwright, baseURL!, { name: 'Hal Hushed', email: 'hal.hushed@example.com' })
  const news = await made(o, { kind: 'public', name: 'find-news' })
  const hush = await made(hal, { kind: 'private', name: 'find-hush' })
  const withFay = await call<ChannelRecord>(o, 'POST', `/workspaces/${o.ws}/dms`, { user_id: fay.id })
  await post(o, news.id, 'The zebracorn plan is ready')
  await post(o, withFay.id, `Zebracorn notes for you, @[Fay Finder](user:${fay.id})`)
  await post(hal, hush.id, 'A secret zebracorn')
  const gone = await post(o, news.id, 'A zebracorn said and taken back')
  await call(o, 'DELETE', `/messages/${gone.id}`)
  await post(o, news.id, 'مَرْحَبًا بالفريق')
  const { page, problems, requests } = await opened(browser, fay.email, [401, 500])
  const searches = () => requests.filter((r) => r.what.startsWith(`GET /workspaces/${o.ws}/search?`))
  const k = palette(page)

  // Channels by their names as rows show them, not those the person can't see.
  await page.keyboard.press('ControlOrMeta+k')
  await expect(k.field).toBeFocused()
  await expect(k.field).toHaveAttribute(
    'placeholder',
    'Search work items, projects, channels, people, pages, messages… or type a command',
  )
  await page.keyboard.type('#find')
  await named(k.group('Channels'), ['#find-news'])
  await page.keyboard.press('Escape')

  // A person opens the direct message with them: a new one, started at once.
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('pip.pinged')
  await named(k.group('People'), ['Pip Pinged'])
  await k.group('People').click()
  await expect(k.dialog).toHaveCount(0)
  await expect(heading(page)).toHaveText('Pip Pinged')
  await expect(composer(page)).toBeFocused()
  const started = requests.filter((r) => r.what === `POST /workspaces/${o.ws}/dms`)
  expect(started).toEqual([{ what: `POST /workspaces/${o.ws}/dms`, body: { user_id: pip.id, id: expect.any(String) } }])

  // Enter opens the chosen row, the first; the composer gets the keyboard, not what had it before.
  await home(page).focus()
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('find-news')
  await named(k.group('Channels'), ['#find-news'])
  await expect(k.group('Channels')).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Enter')
  await expect(heading(page)).toHaveText('find-news')
  await expect(page).toHaveURL(new RegExp(`/c/${news.id}$`))
  await expect(composer(page)).toBeFocused()

  // Messages are the server's to find, once typing pauses: one search for a word typed in one go.
  // They come newest first, in channels the person can see, with mentions by name; not the
  // private channel's, nor the one taken back.
  await home(page).focus()
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('zebracorn')
  await named(k.group('Messages'), [
    // The name keeps its own direction (between U+2068 and U+2069).
    'Maya Chen · Maya Chen: Zebracorn notes for you, \u2068@Fay Finder\u2069',
    '#find-news · Maya Chen: The zebracorn plan is ready',
  ])
  expect(searches().map((r) => r.what)).toEqual([`GET /workspaces/${o.ws}/search?q=zebracorn&limit=1`])
  await k.group('Messages').first().click()
  await expect(heading(page)).toHaveText('Maya Chen')
  await expect(page).toHaveURL(new RegExp(`/c/${withFay.id}$`))
  await expect(composer(page)).toBeFocused()

  // Arabic is found without its tashkeel.
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('مرحبا')
  await named(k.group('Messages'), ['#find-news · Maya Chen: مَرْحَبًا بالفريق'])
  await page.keyboard.press('Escape')

  // While the server looks, a list with nothing else says so; then that nothing matches. An answer
  // for words no longer typed shows nothing.
  const gate = () => {
    let open!: () => void
    const opened = new Promise<void>((done) => (open = done))
    return { open, opened }
  }
  const [stale, fresh] = [gate(), gate()]
  const endpoint = `**/api/v1/workspaces/${o.ws}/search?**`
  await page.route(endpoint, async (route) => {
    await (new URL(route.request().url()).searchParams.get('q') === 'zebracorn' ? stale : fresh).opened
    await route.continue()
  })
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('zebracorn')
  await expect(k.said).toContainText('Searching…')
  await expect.poll(() => searches().length).toBe(3)
  // The next search waits for this one's answer, which comes when the words have changed.
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('qqxyzzy')
  stale.open()
  await expect.poll(() => searches().length).toBe(4)
  await expect(k.said).toContainText('Searching…')
  await expect(k.group('Messages')).toHaveCount(0)
  fresh.open()
  await expect(k.said).toHaveText('Nothing you can see matches.')
  await page.unrouteAll({ behavior: 'wait' })

  // A search that fails says so.
  await page.route(endpoint, (route) => route.fulfill({ status: 500, json: { error: 'internal', message: 'No.' } }))
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('zebracorn')
  await expect(k.said).toContainText("Couldn't search messages.")
  await expect(k.group('Messages')).toHaveCount(0)
  await page.unrouteAll({ behavior: 'wait' })
  await page.keyboard.press('Escape')

  // Offline, nothing is asked, however long the words stay (the pause before a search is 150 ms):
  // the list says when messages can be searched.
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  const before = searches().length
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('zebracorn')
  await expect(k.said).toContainText('Messages can be searched once the connection is back.')
  await page.waitForTimeout(500)
  expect(searches()).toHaveLength(before)
  await expect(k.said).not.toContainText('Searching…')
  // Someone with no direct message yet waits for the connection too, and choosing them says so,
  // leaving Cmd-K open.
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('hal.hushed')
  await named(k.group('People'), ['Hal Hushed Offline'])
  await expect(k.group('People')).toHaveClass(/\boff\b/)
  await page.keyboard.press('Enter')
  await expect(toast(page, OFFLINE)).toBeVisible()
  await expect(k.dialog).toBeVisible()
  // One already there opens.
  await page.keyboard.press('ControlOrMeta+a')
  await page.keyboard.type('pip.pinged')
  await named(k.group('People'), ['Pip Pinged'])
  await page.keyboard.press('Enter')
  await expect(heading(page)).toHaveText('Pip Pinged')
  expect(searches()).toHaveLength(before)
  // Words typed meanwhile are searched once the connection is back.
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('zebracorn')
  await expect(k.said).toContainText('Messages can be searched once the connection is back.')
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(k.group('Messages')).toHaveCount(2)
  await expect(k.said).not.toContainText('Messages can be searched')
  expect(searches()).toHaveLength(before + 1)
  expect(problems).toEqual([])
})

test('a work item lists the messages and notes that mention it, and follows what is said', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const kit = await join(o, playwright, baseURL!, { name: 'Kit Keeper', email: 'kit.keeper@example.com' })
  const p = await project(o, 'Mention Places', 'MNP')
  const first = await task(o, p, { title: 'Find my mentions' })
  await task(o, p, { title: 'Points at one', notes: 'See @MNP-1 for why' })
  const archived = await task(o, p, { title: 'Old pointer', notes: 'Was @MNP-1' })
  await call(o, 'POST', `/tasks/${archived.id}/archive`)
  const snap = await call<Snapshot>(o, 'GET', `/workspaces/${o.ws}/snapshot`)
  const room = Object.values(snap.channels).find((c) => c.project_id === p.id)!
  await post(o, room.id, 'Look at @MNP-1 first')
  const hidden = await made(kit, { kind: 'private', name: 'mnp-hidden' })
  await post(kit, hidden.id, 'Also @MNP-1, privately')
  await post(o, room.id, 'Not @MNP-10, nor `@MNP-1` in code')

  const { page, problems, requests } = await opened(browser, OWNER.email)
  const reads = () => requests.filter((r) => r.what === `GET /tasks/${first.id}/mentions`)
  await page.goto('/w/acme/p/MNP?item=MNP-1')
  const sheet = page.getByRole('dialog', { name: 'MNP-1 Find my mentions' })
  const mentioned = sheet.getByRole('list', { name: /^Mentioned in/ }).getByRole('listitem')
  await expect(sheet.getByRole('heading', { name: 'Mentioned in 2' })).toBeVisible()
  // The row's mark comes first: a message's, or a work item's.
  await expect(mentioned).toHaveText([/^\s*#mnp\s*Maya Chen · just now$/, /^\s*MNP-2 Points at one$/])
  await expect(sheet.getByText('Only places you can see are listed.')).toBeVisible()
  expect(reads()).toHaveLength(1)

  // Something said elsewhere that mentions it shows as it is said, newest first; taken back, it goes.
  const said = await post(kit, room.id, 'And @MNP-1 again')
  await expect(sheet.getByRole('heading', { name: 'Mentioned in 3' })).toBeVisible()
  await expect(mentioned).toHaveText([
    /^\s*#mnp\s*Kit Keeper · just now$/,
    /^\s*#mnp\s*Maya Chen · just now$/,
    /^\s*MNP-2 Points at one$/,
  ])
  await call(kit, 'DELETE', `/messages/${said.id}`)
  await expect(sheet.getByRole('heading', { name: 'Mentioned in 2' })).toBeVisible()

  // A row opens what it names: another work item's sheet, or the channel.
  await mentioned.getByRole('link', { name: 'MNP-2 Points at one' }).click()
  await expect(page).toHaveURL('/w/acme/p/MNP?item=MNP-2')
  await expect(page.getByRole('dialog', { name: 'MNP-2 Points at one' })).toBeVisible()
  await page.goBack()
  await expect(sheet).toBeVisible()
  await mentioned.getByRole('link', { name: /^#mnp/ }).click()
  await expect(page).toHaveURL(new RegExp(`/c/${room.id}$`))
  await expect(heading(page)).toHaveText('mnp')
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // A work item nothing mentions shows no list.
  await page.goto('/w/acme/p/MNP?item=MNP-2')
  await expect(page.getByRole('dialog', { name: 'MNP-2 Points at one' })).toBeVisible()
  await expect(page.getByRole('heading', { name: /^Mentioned in/ })).toHaveCount(0)
  expect(problems).toEqual([])
})

test('@ in a work item’s notes suggests people and work items, shows names and stores mentions', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const noa = await join(o, playwright, baseURL!, { name: 'Noa Noted', email: 'noa.noted@example.com' })
  const p = await project(o, 'Note Mentions', 'NTM')
  const written = await task(o, p, { title: 'Write the notes' })
  await task(o, p, { title: 'Linked item' })
  const { page, problems, requests } = await opened(browser, OWNER.email)
  const saves = () => requests.filter((r) => r.what === `PATCH /tasks/${written.id}`)
  await page.goto('/w/acme/p/NTM?item=NTM-1')
  const sheet = page.getByRole('dialog', { name: 'NTM-1 Write the notes' })
  const notes = sheet.getByRole('textbox', { name: 'Notes', exact: true })
  const title = sheet.getByRole('textbox', { name: 'Title', exact: true })
  const list = page.getByRole('listbox', { name: 'Mentions' })

  // `@` offers the people who can see the project, under the caret's line.
  await notes.click()
  await notes.pressSequentially('Ask @noa')
  await expect(list).toBeVisible()
  await named(list.getByRole('group', { name: 'People' }).getByRole('option'), ['Noa Noted'])
  await expect(notes).toHaveAttribute('aria-controls', (await list.getAttribute('id'))!)
  const [box, shown] = [await notes.boundingBox(), await list.boundingBox()]
  expect(shown!.y).toBeGreaterThan(box!.y + 12)
  await notes.press('Enter')
  await expect(list).toHaveCount(0)
  await expect(notes).toHaveText('Ask @Noa Noted ')

  // The caret leaving what was typed after `@` closes the list.
  await notes.pressSequentially('@n')
  await expect(list).toBeVisible()
  // As a person would: not within 200 ms of the notes getting the keyboard, when ProseMirror takes
  // a caret at the text's very start for the browser's own reset (chat.spec.ts).
  await page.waitForTimeout(250)
  await notes.press('Home')
  await expect(list).toHaveCount(0)
  await notes.press('End')
  await notes.press('Backspace')
  await notes.press('Backspace')
  await expect(notes).toHaveText('Ask @Noa Noted ')

  // Escape closes the list, not the sheet.
  await notes.pressSequentially('about @ntm-')
  await expect(list).toBeVisible()
  await notes.press('Escape')
  await expect(list).toHaveCount(0)
  await expect(sheet).toBeVisible()
  await expect(notes).toBeFocused()

  // A work item, picked with Tab: its id is written.
  await notes.pressSequentially('2')
  await named(list.getByRole('group', { name: 'Work items' }).getByRole('option'), ['Task NTM-2 Linked item'])
  await notes.press('Tab')
  await expect(notes).toHaveText('Ask @Noa Noted about @NTM-2 Linked item')
  await expect(notes).toBeFocused()

  // Leaving the notes stores the name as a mention, which shows as a chip; the item, by its title.
  await title.click()
  const stored = `Ask @[Noa Noted](user:${noa.id}) about @NTM-2`
  await expect.poll(() => saves().map((s) => (s.body as { notes?: string }).notes)).toEqual([stored])
  await expect.poll(async () => (await call<TaskRecord>(o, 'GET', `/tasks/${written.id}`)).notes).toBe(stored)
  await expect(notes.locator('.mention')).toHaveText(['@Noa Noted'])
  await expect(notes.locator('.ref-title')).toHaveText('Linked item')
  await expect(notes).toHaveText('Ask @Noa Noted about @NTM-2 Linked item')

  // Opened again, the notes show the name; leaving them as they were saves nothing.
  await page.keyboard.press('Escape')
  await expect(sheet).toHaveCount(0)
  await page.goto('/w/acme/p/NTM?item=NTM-1')
  await expect(notes).toHaveText('Ask @Noa Noted about @NTM-2 Linked item')
  // (Clicked at its start: a click on a chip opens what it names.)
  await notes.click({ position: { x: 4, y: 4 } })
  await title.click()
  await notes.click({ position: { x: 4, y: 4 } })
  await notes.press('End')
  await notes.pressSequentially(' soon')
  await title.click()
  await expect
    .poll(() => saves().map((s) => (s.body as { notes?: string }).notes))
    .toEqual([stored, `Ask @[Noa Noted](user:${noa.id}) about @NTM-2 soon`])

  // The item it names lists it where it is mentioned.
  await page.goto('/w/acme/p/NTM?item=NTM-2')
  const other = page.getByRole('dialog', { name: 'NTM-2 Linked item' })
  await expect(other.getByRole('list', { name: /^Mentioned in/ }).getByRole('listitem')).toHaveText([
    /^\s*NTM-1 Write the notes$/,
  ])
  expect(problems).toEqual([])
})
