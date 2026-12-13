// Chat in the browser: the sidebar's Channels and Direct messages, with their unread and @ counts and
// who is online, and a channel's page: its header, its messages with mentions as chips, the New line,
// edits and deletions as they happen, the composer with what `@` suggests, who is typing, editing and
// deleting one's own messages, read marks, and a long channel that draws only what is in sight and
// brings in older pages as it is scrolled up. Members shows who is online.
import { expect, test, type Browser, type Page } from './fixtures.ts'
import { docMention, personMention } from '../../src/lib/state/chat-rules.ts'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { MessageRecord } from '../../src/lib/types/MessageRecord.ts'
import type { ReadState } from '../../src/lib/types/ReadState.ts'
import type { Snapshot } from '../../src/lib/types/Snapshot.ts'
import { isolated } from '../../src/lib/state/text.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { project, task } from './projects.ts'
import { greeting, join, signedIn, signIn } from './team.ts'
import { watch } from './watch.ts'

/** A browser of the person's own on Home, with what its page reports that it shouldn't, the
 * scripts it loaded, the changes it asked the server for, and what it sent on the live connection. */
async function opened(browser: Browser, email: string) {
  const page = await (await browser.newContext()).newPage()
  const problems = await watch(page)
  const scripts: string[] = []
  const changes: string[] = []
  page.on('request', (r) => {
    const path = new URL(r.url()).pathname
    if (r.resourceType() === 'script') scripts.push(path)
    if (r.method() !== 'GET' && path.startsWith('/api/v1/')) changes.push(`${r.method()} ${path.slice(7)}`)
  })
  const frames: string[] = []
  page.on('websocket', (ws) => ws.on('framesent', (f) => frames.push(String(f.payload))))
  await page.goto('/')
  await signIn(page, email)
  return { page, problems, scripts, changes, frames }
}

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const channels = (page: Page) => sidebar(page).getByRole('list', { name: 'Channels' })
const dms = (page: Page) => sidebar(page).getByRole('list', { name: 'Direct messages' })
/** A channel's row in the sidebar, whatever its counts. */
const channelRow = (page: Page, name: string) =>
  channels(page).getByRole('link', { name: new RegExp(`^(Private )?${name}( \\d+ unread.*)?$`) })
const messages = (page: Page) => page.getByRole('region', { name: 'Messages' })
/** The message whose whole text is `text`. */
const message = (page: Page, text: string) =>
  messages(page)
    .locator('.msg')
    .filter({ has: page.locator('.md').getByText(text, { exact: true }) })

async function made(o: Owner, body: { kind: 'public' | 'private'; name: string; topic?: string; members?: string[] }) {
  return call<ChannelRecord>(o, 'POST', `/workspaces/${o.ws}/channels`, body)
}

async function post(o: Owner, channel: string, body: string): Promise<MessageRecord> {
  return call<MessageRecord>(o, 'POST', `/channels/${channel}/messages`, { body })
}

/** Someone's read mark in a channel, as the server has it. */
async function read(o: Owner, channel: string): Promise<ReadState | undefined> {
  return (await call<Snapshot>(o, 'GET', `/workspaces/${o.ws}/snapshot`)).reads[channel]
}

/** Every message of a channel, as the server has them now (none of these channels has 200). */
async function everything(o: Owner, channel: string): Promise<MessageRecord[]> {
  return call<MessageRecord[]>(o, 'GET', `/channels/${channel}/messages?limit=200`)
}

test('the sidebar lists channels and direct messages, with unread and @ counts and who is online', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const uma = await join(o, playwright, baseURL!, { name: 'Uma Unread', email: 'uma.unread@example.com' })
  const pip = await join(o, playwright, baseURL!, { name: 'Pip Presence', email: 'pip.presence@example.com' })
  const news = await made(o, { kind: 'public', name: 'sidebar-news' })
  const secrets = await made(o, { kind: 'private', name: 'sidebar-secrets', members: [uma.id] })
  const elsewhere = await made(o, { kind: 'private', name: 'sidebar-elsewhere' })
  await call(uma, 'POST', `/workspaces/${o.ws}/dms`, { user_id: pip.id })
  const { page, problems, scripts } = await opened(browser, uma.email)
  const chat = () => scripts.filter((s) => /\/Channel-[\w-]+\.js$/.test(s))

  // Public channels and the private ones this person is in; the direct message with Pip.
  await expect(channelRow(page, 'sidebar-news')).toHaveAccessibleName('sidebar-news')
  await expect(channelRow(page, 'sidebar-secrets')).toHaveAccessibleName('Private sidebar-secrets')
  await expect(channelRow(page, 'sidebar-elsewhere')).toHaveCount(0)
  await expect(dms(page).getByRole('link')).toHaveText(['Pip Presence'])

  // What others write counts as unread; a mention of this person shows as a red @ count instead.
  await post(o, news.id, 'news one')
  await post(o, news.id, 'news two')
  await expect(channelRow(page, 'sidebar-news')).toHaveAccessibleName('sidebar-news 2 unread')
  await expect(channelRow(page, 'sidebar-news')).toHaveClass(/\bunread\b/)
  await expect(channelRow(page, 'sidebar-news').locator('.badge')).toHaveText('2')
  await post(o, secrets.id, 'secret one')
  await post(o, secrets.id, `${personMention(uma.id, uma.name)} can you look?`)
  const secretsRow = channelRow(page, 'sidebar-secrets')
  await expect(secretsRow).toHaveAccessibleName('Private sidebar-secrets 1 unread mentioning you')
  await expect(secretsRow.locator('.badge.m')).toHaveText('@1')

  // Who is online: Pip's dot fills while Pip has the app open.
  const dot = dms(page).getByRole('link', { name: /Pip Presence/ }).getByRole('img')
  await expect(dot).toHaveAccessibleName('Offline')
  const pips = await signedIn(browser, pip.email)
  await expect(dot).toHaveAccessibleName('Online')
  await expect(dot).toHaveClass(/\bon\b/)
  await pips.context().close()
  await expect(dot).toHaveAccessibleName('Offline')

  // Opening a channel reads it, here and on the server. Chat's code comes then, not before.
  expect(chat()).toEqual([])
  await channelRow(page, 'sidebar-news').click()
  await expect(page).toHaveURL(new RegExp(`/c/${news.id}$`))
  await expect(page).toHaveTitle('#sidebar-news · Acme')
  await expect(channelRow(page, 'sidebar-news')).toHaveAccessibleName('sidebar-news')
  await expect(channelRow(page, 'sidebar-news')).toHaveAttribute('aria-current', 'page')
  await expect(channelRow(page, 'sidebar-news')).not.toHaveClass(/\bunread\b/)
  await expect.poll(async () => (await read(uma, news.id))?.unread).toBe(0)
  expect(chat()).toHaveLength(1)
  await secretsRow.click()
  await expect(secretsRow).toHaveAccessibleName('Private sidebar-secrets')
  await expect.poll(async () => (await read(uma, secrets.id))?.mentions).toEqual([])
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('sidebar-secrets')
  await expect(page.getByText('Private: members only')).toBeVisible()

  // The direct message: Pip's name and initials above it.
  await dms(page).getByRole('link', { name: /Pip Presence/ }).click()
  await expect(page).toHaveTitle('Pip Presence · Acme')
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Pip Presence')
  await expect(page.locator('.head .av')).toHaveText('PP')
  await expect(page.getByText('Direct message', { exact: true })).toBeVisible()
  await expect(page.getByText('No messages yet.')).toBeVisible()
  await expect(page.getByRole('textbox', { name: 'Message Pip Presence' })).toHaveAttribute(
    'aria-placeholder',
    'Message Pip Presence · @ mentions people, work items and pages · Enter to send',
  )

  // A private channel this person isn't in can't be opened by its address either.
  await page.goto(new URL(page.url()).pathname.replace(/\/c\/[^/]+$/, `/c/${elsewhere.id}`))
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Not found')
  expect(chat(), 'loaded once').toHaveLength(1)
  expect(problems).toEqual([])
})

test('a channel shows its messages with mentions as chips, what is new, and changes as they happen', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const cora = await join(o, playwright, baseURL!, { name: 'Cora Channel', email: 'cora.channel@example.com' })
  const open = await project(o, 'Chat Chips', 'CHC')
  const shut = await project(o, 'Chat Shut', 'CHS', 'private')
  await task(o, open, { title: 'Chip the open task' })
  await task(o, shut, { title: 'Chip the shut task' })
  const handbook = await call(o, 'POST', `/workspaces/${o.ws}/docs`, { title: 'Chat handbook' })
  const c = await made(o, { kind: 'public', name: 'page-checks', topic: 'Where chips are checked' })
  const welcome = await post(o, c.id, 'Welcome to **chat**')
  const page_ = docMention(handbook.id, 'Chat handbook')
  await post(o, c.id, `${personMention(cora.id, cora.name)} see @CHC-1, @CHS-1 and ${page_}`)
  const { page, problems } = await opened(browser, cora.email)
  await channelRow(page, 'page-checks').click()

  // The header: name, topic and kind.
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('page-checks')
  await expect(page.getByText('Where chips are checked')).toBeVisible()
  await expect(page.getByText('Public: every member (not guests) can read and join')).toBeVisible()

  // Who wrote each message, when, and what, with mentions as chips: of this person (the message
  // stands out), of a work item that can be seen (its key, kind and title, a link to it), of one that
  // can't (no title), and of a page.
  const rows = messages(page).locator('.msg')
  await expect(rows).toHaveCount(2)
  await expect(rows.nth(0).locator('.who')).toHaveText('Maya Chen')
  await expect(rows.nth(0).locator('.when').first()).toHaveText('just now')
  await expect(rows.nth(0).locator('.md strong')).toHaveText('chat')
  await expect(rows.nth(0)).not.toHaveClass(/mine-m/)
  await expect(rows.nth(1)).toHaveClass(/mine-m/)
  await expect(rows.nth(1).locator('.mention.me')).toHaveText('@Cora Channel')
  await expect(rows.nth(1).locator('.mention.me'), 'in the line, not a block of its own').toHaveCSS('display', 'inline')
  const chip = rows.nth(1).getByRole('link', { name: 'Task CHC-1 Chip the open task' })
  await expect(chip).toHaveText('CHC-1 Chip the open task')
  await expect(rows.nth(1).locator('.mention.hid')).toHaveText('@Hidden work item')
  await expect(rows.nth(1).locator('.mention.obj', { hasText: 'Chat handbook' })).toBeVisible()
  await expect(rows.nth(1)).not.toContainText('Chip the shut task')
  await chip.click()
  await expect(page.getByRole('dialog', { name: 'CHC-1' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // Away from the channel, what others write waits under New.
  await sidebar(page).getByRole('link', { name: 'Home' }).click()
  await expect(greeting(page)).toBeVisible()
  await post(o, c.id, 'after you left, one')
  await post(o, c.id, 'after you left, two')
  await expect(channelRow(page, 'page-checks')).toHaveAccessibleName('page-checks 2 unread')
  await channelRow(page, 'page-checks').click()
  await expect(messages(page).locator('.newline')).toHaveCount(1)
  const drawn = () =>
    messages(page)
      .locator('.newline, .msg .text > :last-child')
      .evaluateAll((all) => all.map((e) => (e.classList.contains('newline') ? 'New' : e.textContent!.trim())))
  await expect.poll(drawn).toEqual([
    'Welcome to chat',
    '@Cora Channel see CHC-1 Chip the open task, @Hidden work item and Chat handbook',
    'New',
    'after you left, one',
    'after you left, two',
  ])
  await expect(channelRow(page, 'page-checks')).toHaveAccessibleName('page-checks')

  // While it is open, what comes in shows at the end and counts as read.
  await post(o, c.id, 'while you read')
  await expect(message(page, 'while you read')).toBeInViewport()
  await expect.poll(async () => (await read(cora, c.id))?.unread).toBe(0)
  await expect(channelRow(page, 'page-checks')).toHaveAccessibleName('page-checks')

  // Edits and deletions show as they happen.
  await call(o, 'PATCH', `/messages/${welcome.id}`, { body: 'Welcome to **chat**, edited' })
  await expect(message(page, 'Welcome to chat, edited').locator('.when', { hasText: '(edited)' })).toBeVisible()
  await call(o, 'DELETE', `/messages/${welcome.id}`)
  await expect(rows.first()).toContainText('This message was deleted.')
  await expect(rows.first().locator('.md')).toHaveCount(0)
  await expect(rows.first().locator('.when', { hasText: '(edited)' })).toHaveCount(0)

  // The composer has the keyboard. Enter sends, Shift+Enter starts a new line, and nothing is sent
  // while it is empty.
  const composer = page.getByRole('textbox', { name: 'Message #page-checks' })
  await expect(composer).toBeFocused()
  await expect(composer).toHaveAttribute(
    'aria-placeholder',
    'Message #page-checks · @ mentions people, work items and pages · Enter to send',
  )
  await composer.press('Enter')
  await composer.pressSequentially('line one')
  await composer.press('Shift+Enter')
  await composer.pressSequentially('line **two**')
  await composer.press('Enter')
  await expect(composer).toHaveText('')
  const mine = rows.last()
  await expect(mine.locator('.who')).toHaveText('Cora Channel')
  await expect(mine.locator('.md br')).toHaveCount(1)
  await expect(mine.locator('.md strong')).toHaveText('two')
  await expect(mine.locator('.when', { hasText: 'Sending…' })).toHaveCount(0)
  await expect.poll(async () => (await everything(o, c.id)).map((m) => m.body).slice(-2)).toEqual([
    'while you read',
    'line one\nline **two**',
  ])
  expect(await everything(o, c.id)).toHaveLength(6)
  // What others write after that is new.
  await post(o, c.id, 'after yours')
  await expect(message(page, 'after yours')).toBeInViewport()
  await expect.poll(drawn).toEqual([
    'This message was deleted.',
    '@Cora Channel see CHC-1 Chip the open task, @Hidden work item and Chat handbook',
    'after you left, one',
    'after you left, two',
    'while you read',
    'line one\nline two',
    'New',
    'after yours',
  ])

  // What was being written stays while another screen is open.
  await composer.fill('half a thought')
  await sidebar(page).getByRole('link', { name: 'Home' }).click()
  await expect(greeting(page)).toBeVisible()
  await channelRow(page, 'page-checks').click()
  await expect(composer).toHaveText('half a thought')
  await composer.fill('')

  // Offline, nothing can be sent; back online, the composer takes the keyboard again.
  await page.context().setOffline(true)
  const readOnly = page.getByRole('textbox', { name: 'Read-only' })
  await expect(readOnly).toBeDisabled()
  await expect(readOnly).toHaveAttribute('aria-placeholder', 'Read-only')
  await page.context().setOffline(false)
  await expect(composer).toBeEnabled()
  await expect(composer).toBeFocused()

  // A project's channel can't be written in once the project is archived.
  await call(o, 'POST', `/projects/${open.id}/archive`)
  await channelRow(page, 'chc').click()
  await expect(page.getByText('Project channel: follows access to Chat Chips')).toBeVisible()
  await expect(page.getByRole('textbox', { name: 'Read-only' })).toBeDisabled()
  expect(problems).toEqual([])
})

test('@ suggests people and work items, others see who is typing, and Members who is online', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const wren = await join(o, playwright, baseURL!, { name: 'Wren Writer', email: 'wren.writer@example.com' })
  const ned = await join(o, playwright, baseURL!, { name: 'Ned Typist', email: 'ned.typist@example.com' })
  const p = await project(o, 'Pick Mentions', 'PKM')
  await task(o, p, { title: 'Pick the mention task' })
  // Newer, but in another project: the channel's project comes first.
  await task(o, await project(o, 'Pick Others', 'PKO'), { title: 'Newer elsewhere' })
  const c = Object.values((await call<Snapshot>(o, 'GET', `/workspaces/${o.ws}/snapshot`)).channels).find(
    (x) => x.project_id === p.id,
  )!
  const { page, problems, frames } = await opened(browser, wren.email)
  const neds = await opened(browser, ned.email)
  await channelRow(page, 'pkm').click()
  const composer = page.getByRole('textbox', { name: 'Message #pkm' })
  await expect(composer).toBeFocused()
  const list = page.getByRole('listbox', { name: 'Mentions' })
  const options = list.getByRole('option')

  // Escape closes what `@` offers; so do the caret leaving what was typed after it, and the keyboard
  // leaving the composer. Typing again brings it back.
  await composer.pressSequentially('@')
  await expect(list).toBeVisible()
  await composer.press('Escape')
  await expect(list).toHaveCount(0)
  await expect(composer).toBeFocused()
  await expect(composer).toHaveText('@')
  await composer.pressSequentially('N')
  await expect(list).toBeVisible()
  // ProseMirror takes a caret at the text's very start within 200 ms of the box getting the
  // keyboard for the browser's own reset, and puts it back: a person is never that quick.
  await page.waitForTimeout(250)
  await composer.press('Home')
  await expect(list).toHaveCount(0)
  await composer.press('End')
  await expect(list, 'only typing opens it').toHaveCount(0)
  await composer.pressSequentially('e')
  await expect(list).toBeVisible()
  await page.getByRole('heading', { level: 1 }).click()
  await expect(list).toHaveCount(0)
  await composer.fill('')
  await composer.focus()

  // A bare `@` offers the people who can read the channel and the work items this person can see,
  // the channel's project's first, and the first one is chosen. The keyboard stays in the composer:
  // up and down choose, round the ends.
  await composer.pressSequentially('Ask @')
  await expect(list).toBeVisible()
  await expect(list.getByRole('group', { name: 'Work items' }).getByRole('option').first()).toHaveAccessibleName(
    'Task PKM-1 Pick the mention task',
  )
  await expect(composer).toHaveAttribute('aria-controls', (await list.getAttribute('id'))!)
  const ids = await options.evaluateAll((all) => all.map((e) => e.id))
  expect(ids.length).toBeGreaterThan(2)
  const chosen = async (n: number) => {
    await expect(options.nth(n)).toHaveAttribute('aria-selected', 'true')
    await expect(options.nth(n)).toHaveClass(/\bon\b/)
    await expect(list.locator('[aria-selected="true"]')).toHaveCount(1)
    await expect(composer).toHaveAttribute('aria-activedescendant', ids[n]!)
  }
  await chosen(0)
  await composer.press('ArrowDown')
  await chosen(1)
  await composer.press('ArrowUp')
  await chosen(0)
  await composer.press('ArrowUp')
  await chosen(ids.length - 1)
  await composer.press('ArrowDown')
  await chosen(0)

  // What is typed after it narrows the list, and Enter writes the person's name.
  await composer.pressSequentially('Ned')
  const person = list.getByRole('group', { name: 'People' }).getByRole('option')
  await expect(person).toHaveCount(1)
  await expect(person).toHaveAccessibleName('Ned Typist')
  await chosen(0)
  await composer.press('Enter')
  await expect(list).toHaveCount(0)
  await expect(composer).toHaveText('Ask @Ned Typist ')
  await expect(composer).not.toHaveAttribute('aria-activedescendant')

  // A work item, picked with the mouse: its id is written, and the keyboard stays in the composer.
  await composer.pressSequentially('about @pkm-1')
  const item = list.getByRole('group', { name: 'Work items' }).getByRole('option')
  await expect(item).toHaveCount(1)
  await expect(item).toHaveAccessibleName('Task PKM-1 Pick the mention task')
  await expect(list.getByRole('group', { name: 'People' })).toHaveCount(0)
  await item.click()
  await expect(list).toHaveCount(0)
  await expect(composer).toHaveText('Ask @Ned Typist about @PKM-1 Pick the mention task')
  await expect(composer).toBeFocused()

  // The draft keeps what the name stands for while another screen is open.
  await sidebar(page).getByRole('link', { name: 'Home' }).click()
  await expect(greeting(page)).toBeVisible()
  await channelRow(page, 'pkm').click()
  await expect(composer).toHaveText('Ask @Ned Typist about @PKM-1 Pick the mention task')

  // Sent, the name goes as a mention of Ned, which Ned's sidebar counts.
  await composer.press('Enter')
  await expect(composer).toHaveText('')
  const wanted = `Ask ${personMention(ned.id, 'Ned Typist')} about @PKM-1`
  await expect.poll(async () => (await everything(o, c.id)).at(-1)?.body).toBe(wanted)
  expect((await everything(o, c.id)).at(-1)!.mentions).toEqual([ned.id])
  const nedsRow = channelRow(neds.page, 'pkm')
  await expect(nedsRow).toHaveAccessibleName('pkm 1 unread mentioning you')
  await nedsRow.click()
  await expect(messages(neds.page).locator('.mention.me')).toHaveText('@Ned Typist')
  await expect(messages(neds.page).getByRole('link', { name: 'Task PKM-1 Pick the mention task' })).toBeVisible()

  // Ned sees Wren typing, until Wren's message comes. Blank text tells no one.
  const typing = neds.page.locator('.typing')
  await expect(typing).toHaveText('')
  const typed = () => frames.filter((f) => f.includes('"typing"')).length
  const before = typed()
  await composer.pressSequentially('  ')
  // Nothing to wait for: a frame would have gone at once.
  await page.waitForTimeout(500)
  expect(typed()).toBe(before)
  await expect(typing).toHaveText('')
  await composer.fill('')
  await composer.pressSequentially('on my way')
  await expect(typing).toHaveText(`${isolated('Wren Writer')} is typing…`)
  expect(typed(), 'one frame for a few words').toBe(before + 1)
  await composer.press('Enter')
  await expect(message(neds.page, 'on my way')).toBeVisible()
  await expect(typing).toHaveText('')

  // Once sent, a name stands for no one: typed by hand, it stays text.
  await composer.pressSequentially('by hand @Ned Typist')
  await expect(list).toHaveCount(0)
  await composer.press('Enter')
  await expect.poll(async () => (await everything(o, c.id)).at(-1)?.body).toBe('by hand @Ned Typist')

  // Members says who has the app open.
  const mayas = await opened(browser, OWNER.email)
  await sidebar(mayas.page).getByRole('link', { name: /^Members/ }).click()
  const status = (name: string) =>
    mayas.page
      .getByRole('row')
      .filter({ has: mayas.page.getByText(name, { exact: true }) })
      .getByRole('cell')
      .nth(4)
  await expect(status('Wren Writer')).toHaveText('online')
  await expect(status('Wren Writer').locator('.pres.on')).toBeVisible()
  await expect(status('Ned Typist')).toHaveText('online')
  await neds.page.context().close()
  await expect(status('Ned Typist')).toHaveText('away')
  await expect(status('Ned Typist').locator('.pres')).toHaveCount(0)
  expect(problems).toEqual([])
  expect(mayas.problems).toEqual([])
})

test("one edits and deletes one's own messages, and others see it as it happens", async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const eda = await join(o, playwright, baseURL!, { name: 'Eda Editor', email: 'eda.editor@example.com' })
  const maya = (await call<Snapshot>(o, 'GET', `/workspaces/${o.ws}/snapshot`)).me
  const c = await made(o, { kind: 'public', name: 'edit-checks' })
  // Enough before them that the list scrolls.
  for (let i = 1; i <= 12; i++) await post(o, c.id, `earlier ${i}`)
  await post(o, c.id, 'from the owner')
  const draft = await post(eda, c.id, 'first draft')
  const asked = await post(eda, c.id, `ask ${personMention(maya, 'Maya Chen')} please`)
  const { page, problems, changes } = await opened(browser, eda.email)
  const mayas = await opened(browser, OWNER.email)
  await channelRow(page, 'edit-checks').click()
  await channelRow(mayas.page, 'edit-checks').click()
  const composer = page.getByRole('textbox', { name: 'Message #edit-checks' })
  await expect(composer).toBeFocused()
  const editor = page.getByRole('textbox', { name: 'Edit message' })
  const edit = (text: string) => message(page, text).getByRole('button', { name: 'Edit message' })
  const remove = (text: string) => message(page, text).getByRole('button', { name: 'Delete message' })
  const edits = () => changes.filter((x) => x.startsWith('PATCH /messages/'))

  // Only one's own messages can be changed. Their buttons show on hover, or with the keyboard on one.
  await expect(message(page, 'from the owner')).toBeVisible()
  await expect(message(page, 'from the owner').getByRole('button')).toHaveCount(0)
  const tools = message(page, 'first draft').locator('.acts')
  await page.mouse.move(1, 1)
  await expect(tools).toHaveCSS('opacity', '0')
  await message(page, 'first draft').hover()
  await expect(tools).toHaveCSS('opacity', '1')
  await page.mouse.move(1, 1)
  await expect(tools).toHaveCSS('opacity', '0')
  await edit('first draft').focus()
  await expect(tools).toHaveCSS('opacity', '1')
  await expect(edit('first draft')).toHaveAttribute('title', 'Edit')
  await expect(remove('first draft')).toHaveAttribute('title', 'Delete')

  // Edited in place: the box has the keyboard, at the end of the text. Enter saves, for everyone.
  await edit('first draft').click()
  await expect(editor).toBeFocused()
  await expect(editor).toHaveText('first draft')
  const editing = messages(page).locator('.msg').filter({ has: editor })
  await expect(editing.getByRole('button', { name: /^(Save|Cancel)$/ })).toHaveText(['Cancel', 'Save'])
  await expect(editing.getByRole('button', { name: 'Add an image or a file' })).toBeVisible()
  await editor.pressSequentially(' and more')
  await editor.press('Enter')
  await expect(editor).toHaveCount(0)
  await expect(composer).toBeFocused()
  for (const where of [page, mayas.page]) {
    await expect(message(where, 'first draft and more').locator('.when', { hasText: '(edited)' })).toBeVisible()
  }
  await expect.poll(async () => (await everything(o, c.id)).find((m) => m.id === draft.id)?.body).toBe(
    'first draft and more',
  )

  // Mentions show by name in the box and stay mentions when saved (here with the Save button). The
  // last message's box shows whole, its buttons too.
  await edit('ask @Maya Chen please').click()
  await expect(editor).toHaveText('ask @Maya Chen please')
  await expect(page.getByRole('button', { name: 'Save' })).toBeInViewport()
  await expect(page.getByRole('button', { name: 'Cancel' })).toBeInViewport()
  await editor.pressSequentially(' now')
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(editor).toHaveCount(0)
  await expect(message(mayas.page, 'ask @Maya Chen please now').locator('.mention.me')).toHaveText('@Maya Chen')
  await expect.poll(async () => (await everything(o, c.id)).find((m) => m.id === asked.id)?.body).toBe(
    `ask ${personMention(maya, 'Maya Chen')} please now`,
  )
  expect((await everything(o, c.id)).find((m) => m.id === asked.id)!.mentions).toEqual([maya])

  // Saved as it was, nothing is sent; Escape and Cancel put it back; emptied, it can't be saved.
  await edit('ask @Maya Chen please now').click()
  await editor.press('Enter')
  await expect(editor).toHaveCount(0)
  await edit('ask @Maya Chen please now').click()
  await editor.pressSequentially(' nope')
  await editor.press('Escape')
  await expect(editor).toHaveCount(0)
  await expect(composer).toBeFocused()
  await expect(message(page, 'ask @Maya Chen please now')).toBeVisible()
  await edit('ask @Maya Chen please now').click()
  await editor.fill('')
  await editor.press('Enter')
  await expect(page.getByText("A message can't be empty. To remove it, delete it.")).toBeVisible()
  await expect(editor).toBeVisible()
  await page.getByRole('button', { name: 'Cancel' }).click()
  await expect(editor).toHaveCount(0)
  await expect(composer).toBeFocused()
  expect(edits()).toEqual([`PATCH /messages/${draft.id}`, `PATCH /messages/${asked.id}`])

  // Deleted at once, for everyone.
  await message(page, 'first draft and more').hover()
  await remove('first draft and more').click()
  const gone = (where: Page) => messages(where).locator('.msg').filter({ hasText: 'This message was deleted.' })
  for (const where of [page, mayas.page]) await expect(gone(where)).toHaveCount(1)
  await expect(composer).toBeFocused()
  expect(changes.filter((x) => x.startsWith('DELETE /messages/'))).toEqual([`DELETE /messages/${draft.id}`])
  await expect(gone(page).getByRole('button')).toHaveCount(0)

  // Offline, nothing can be changed.
  await page.context().setOffline(true)
  await expect(page.getByRole('textbox', { name: 'Read-only' })).toBeDisabled()
  await expect(messages(page).getByRole('button', { name: 'Edit message' })).toHaveCount(0)
  await page.context().setOffline(false)
  await expect(edit('ask @Maya Chen please now')).toHaveCount(1)

  // A message deleted elsewhere while it is being edited: the box goes.
  await edit('ask @Maya Chen please now').click()
  await expect(editor).toBeVisible()
  await call(eda, 'DELETE', `/messages/${asked.id}`)
  await expect(editor).toHaveCount(0)
  await expect(gone(page)).toHaveCount(2)
  expect(problems).toEqual([])
  expect(mayas.problems).toEqual([])
})

test('a long channel draws only what is in sight and brings in older pages as it is scrolled up', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const lou = await join(o, playwright, baseURL!, { name: 'Lou Longread', email: 'lou.longread@example.com' })
  const c = await made(o, { kind: 'public', name: 'long-scroll' })
  for (let i = 1; i <= 230; i++) await post(o, c.id, `long ${i}`)
  const { page, problems } = await opened(browser, lou.email)
  await channelRow(page, 'long-scroll').click()
  const list = messages(page)

  // It opens at its end, and of the newest page (181 to 230) draws only what is in sight.
  await expect(message(page, 'long 230')).toBeInViewport()
  const few = async () => list.locator('.msg').count()
  expect(await few()).toBeGreaterThan(5)
  expect(await few()).toBeLessThan(30)
  await expect(message(page, 'long 181')).toHaveCount(0)

  // Scrolled to its top, the page before comes in above it, and what was in sight stays in place;
  // the last page too, when the button above makes way for where the channel starts.
  const asked: (() => void)[] = []
  await page.route(/\/messages\?.*before=/, async (route) => {
    await new Promise<void>((resolve) => asked.push(resolve))
    await route.continue()
  })
  for (const first of [181, 131, 81, 31]) {
    await list.evaluate((e) => e.scrollTo({ top: 0 }))
    await expect.poll(() => asked.length).toBe(1)
    await expect(page.getByRole('button', { name: 'Loading…' })).toBeDisabled()
    // Earlier messages may be new too, so no New line yet.
    await expect(messages(page).locator('.newline')).toHaveCount(0)
    const top = (await message(page, `long ${first}`).boundingBox())!.y
    asked.shift()!()
    await expect(message(page, `long ${first - 1}`)).toBeAttached()
    await expect
      .poll(async () => Math.abs((await message(page, `long ${first}`).boundingBox())!.y - top), {
        message: `long ${first} stays in place`,
      })
      .toBeLessThan(2)
    expect(await few(), 'messages drawn').toBeLessThan(30)
  }
  await expect(page.getByRole('button', { name: /Show earlier messages|Loading…/ })).toHaveCount(0)
  // At the top, the first messages are measured as they are drawn, and virtua keeps what is in sight
  // in place while they are, so a second scroll reaches the very top.
  await list.evaluate((e) => e.scrollTo({ top: 0 }))
  await expect(message(page, 'long 1')).toBeInViewport()
  await list.evaluate((e) => e.scrollTo({ top: 0 }))
  await expect(page.getByText('This is the start of #long-scroll.')).toBeInViewport({ ratio: 1 })
  await expect(messages(page).locator('.newline'), 'everything is new to Lou').toHaveCount(1)

  // While it scrolls, down and then up, all that is in sight is drawn: nothing missing at its top or
  // bottom edge. (Measured, not hit: the list takes no pointer while it scrolls. Each way starts once
  // the last scroll has ended, when virtua learns which way it goes and draws ahead only that way.)
  const gaps = await list.evaluate(async (e) => {
    const frame = () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
    const ended = () => new Promise((resolve) => setTimeout(resolve, 300))
    const box = e.getBoundingClientRect()
    const missing: string[] = []
    for (const step of [37, -37]) {
      await ended()
      for (let i = 0; i < 30; i++) {
        e.scrollTop += step
        await frame()
        const drawn = [...e.querySelectorAll(':scope > .top, :scope > div:not(.top) > *')].map((d) =>
          d.getBoundingClientRect(),
        )
        for (const [edge, y] of [['top', box.top + 1], ['bottom', box.bottom - 1]] as const) {
          if (!drawn.some((r) => r.top <= y && r.bottom >= y)) missing.push(`${edge} at ${Math.round(e.scrollTop)}`)
        }
      }
    }
    return missing
  })
  expect(gaps).toEqual([])
  await list.evaluate((e) => e.scrollTo({ top: 0 }))
  await page.unroute(/\/messages\?.*before=/)

  // Scrolled up, what comes in doesn't move what is in sight; at the end, it comes into sight.
  const height = await list.evaluate((e) => e.scrollHeight)
  const at = await list.evaluate((e) => e.scrollTop)
  await post(o, c.id, 'long 231')
  await expect.poll(() => list.evaluate((e) => e.scrollHeight)).toBeGreaterThan(height)
  expect(await list.evaluate((e) => e.scrollTop)).toBe(at)
  await expect(message(page, 'long 1')).toBeInViewport()
  await list.evaluate((e) => e.scrollTo({ top: e.scrollHeight }))
  await expect(message(page, 'long 231')).toBeInViewport()
  await post(o, c.id, 'long 232')
  await expect(message(page, 'long 232')).toBeInViewport()
  expect(problems).toEqual([])
})

test('what comes in counts as read only while the channel is in front', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const rex = await join(o, playwright, baseURL!, { name: 'Rex Front', email: 'rex.front@example.com' })
  const c = await made(o, { kind: 'public', name: 'front-reading' })
  await post(o, c.id, 'before')
  const { page, problems } = await opened(browser, rex.email)
  await channelRow(page, 'front-reading').click()
  await expect(message(page, 'before')).toBeVisible()
  await expect(channelRow(page, 'front-reading')).toHaveAccessibleName('front-reading')

  // Something open over the channel: what comes in waits, unread, until it closes.
  await page.keyboard.press('ControlOrMeta+k')
  await expect(page.getByRole('dialog', { name: 'Search' })).toBeVisible()
  await post(o, c.id, 'while covered')
  await expect(channelRow(page, 'front-reading')).toHaveAccessibleName('front-reading 1 unread')
  await page.keyboard.press('Escape')
  await expect(channelRow(page, 'front-reading')).toHaveAccessibleName('front-reading')

  // The tab out of sight: the same, until it is back in sight.
  const seen = (state: 'hidden' | 'visible') =>
    page.evaluate((state) => {
      Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => state })
      document.dispatchEvent(new Event('visibilitychange'))
    }, state)
  await seen('hidden')
  await post(o, c.id, 'while away')
  await expect(channelRow(page, 'front-reading')).toHaveAccessibleName('front-reading 1 unread')
  await seen('visible')
  await expect(channelRow(page, 'front-reading')).toHaveAccessibleName('front-reading')
  await expect.poll(async () => (await read(rex, c.id))?.unread).toBe(0)
  expect(problems).toEqual([])
})
