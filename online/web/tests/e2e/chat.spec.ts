// Chat in the browser: the sidebar's Channels and Direct messages, with their unread and @ counts and
// who is online, and a channel's page: its header, its messages with mentions as chips, the New line,
// edits and deletions as they happen, the composer, read marks, and a long channel that draws only
// what is in sight and brings in older pages as it is scrolled up.
import { expect, test, type Browser, type Page } from '@playwright/test'
import { docMention, personMention } from '../../src/lib/state/chat-rules.ts'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { MessageRecord } from '../../src/lib/types/MessageRecord.ts'
import type { ReadState } from '../../src/lib/types/ReadState.ts'
import type { Snapshot } from '../../src/lib/types/Snapshot.ts'
import { call, owner, type Owner } from './owner.ts'
import { project, task } from './projects.ts'
import { greeting, join, signedIn, signIn } from './team.ts'
import { watch } from './watch.ts'

/** A browser of the person's own on Home, with what its page reports that it shouldn't, and the
 * scripts it loaded. */
async function opened(browser: Browser, email: string) {
  const page = await (await browser.newContext()).newPage()
  const problems = await watch(page)
  const scripts: string[] = []
  page.on('request', (r) => {
    if (r.resourceType() === 'script') scripts.push(new URL(r.url()).pathname)
  })
  await page.goto('/')
  await signIn(page, email)
  return { page, problems, scripts }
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
    'placeholder',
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
    'placeholder',
    'Message #page-checks · @ mentions people, work items and pages · Enter to send',
  )
  await composer.press('Enter')
  await composer.pressSequentially('line one')
  await composer.press('Shift+Enter')
  await composer.pressSequentially('line **two**')
  await composer.press('Enter')
  await expect(composer).toHaveValue('')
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
  await expect(composer).toHaveValue('half a thought')
  await composer.fill('')

  // Offline, nothing can be sent; back online, the composer takes the keyboard again.
  await page.context().setOffline(true)
  const readOnly = page.getByRole('textbox', { name: 'Read-only' })
  await expect(readOnly).toBeDisabled()
  await expect(readOnly).toHaveAttribute('placeholder', 'Read-only')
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
