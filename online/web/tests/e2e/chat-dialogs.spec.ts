// Chat's dialogs in the browser: New channel (public, or private with the people ticked), New message
// (the direct message there is, or a new one, and one that crossed the other person's), a private
// channel's members (adding, taking out, leaving) and Edit channel; what each sends, what others see
// as it happens, and what guests, offline pages and refusals get.
import { expect, test, type Browser, type Page } from '@playwright/test'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { MessageRecord } from '../../src/lib/types/MessageRecord.ts'
import type { Snapshot } from '../../src/lib/types/Snapshot.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { project } from './projects.ts'
import { connection, greeting, join, signIn } from './team.ts'
import { watch } from './watch.ts'

/** The page draws shortcuts for its own system: a Mac's ⇧U, Shift+U elsewhere. */
const MAC = process.platform === 'darwin'
const OFFLINE = 'Offline: nothing can be changed until the connection is back.'

/** A browser of the person's own, live on Home, with what its page reports that it shouldn't, the
 * scripts it loaded, and the changes it asked the server for with what they sent. */
async function opened(browser: Browser, email: string, statuses?: number[]) {
  const page = await (await browser.newContext()).newPage()
  const problems = await watch(page, statuses)
  const scripts: string[] = []
  const changes: { what: string; body: unknown }[] = []
  page.on('request', (r) => {
    const path = new URL(r.url()).pathname
    if (r.resourceType() === 'script') scripts.push(path)
    if (r.method() === 'GET' || !path.startsWith('/api/v1/')) return
    let body: unknown = null
    try {
      body = r.postDataJSON()
    } catch {
      // No JSON sent.
    }
    changes.push({ what: `${r.method()} ${path.slice(7)}`, body })
  })
  await page.goto('/')
  await signIn(page, email)
  await expect(connection(page)).toContainText('Connected')
  return { page, problems, scripts, changes }
}

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const channels = (page: Page) => sidebar(page).getByRole('list', { name: 'Channels' })
const dms = (page: Page) => sidebar(page).getByRole('list', { name: 'Direct messages' })
/** A channel's row in the sidebar, whatever its counts. */
const channelRow = (page: Page, name: string) =>
  channels(page).getByRole('link', { name: new RegExp(`^(Private )?${name}( \\d+ unread.*)?$`) })
const heading = (page: Page) => page.getByRole('heading', { level: 1 })
const composer = (page: Page) => page.getByRole('textbox', { name: /^Message / })
const toast = (page: Page, text: string) => page.locator('#toasts').getByRole('button', { name: text })
/** The channel open on the page, by its address. */
const shownId = (page: Page) => new URL(page.url()).pathname.split('/c/')[1]!

/** The channels someone can see, as the server has them. */
async function seen(o: Owner): Promise<ChannelRecord[]> {
  return Object.values((await call<Snapshot>(o, 'GET', `/workspaces/${o.ws}/snapshot`)).channels)
}

test('New channel makes a public or a private channel and opens it; guests make none', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const nia = await join(o, playwright, baseURL!, { name: 'Nia Newchannel', email: 'nia.newchannel@example.com' })
  const ike = await join(o, playwright, baseURL!, { name: 'Ike Invited', email: 'ike.invited@example.com' })
  const lou = await join(o, playwright, baseURL!, { name: 'Lou Leftout', email: 'lou.leftout@example.com' })
  const garden = await project(o, 'Chat Dialog Garden', 'CDG')
  await join(o, playwright, baseURL!, {
    name: 'Gil Guestchat',
    email: 'gil.guestchat@example.com',
    role: 'guest',
    projects: [{ project_id: garden.id, role: 'editor' }],
  })
  const { page, problems, scripts, changes } = await opened(browser, nia.email, [401, 403])
  const ikes = await opened(browser, ike.email)
  const dialogCode = () => scripts.filter((s) => /\/chat-dialogs-[\w-]+\.js$/.test(s))
  const made = () => changes.filter((c) => c.what === `POST /workspaces/${o.ws}/channels`)

  // The dialogs' code comes when one first opens; until it has come, a stand-in says so, and Esc
  // closes it.
  expect(dialogCode()).toEqual([])
  const code = /\/chat-dialogs-[\w-]+\.js$/
  let release!: () => void
  const held = new Promise<void>((done) => (release = done))
  await page.route(code, async (route) => {
    await held
    await route.continue()
  })
  const plus = sidebar(page).getByRole('button', { name: 'New channel' })
  await expect(plus).toHaveAttribute('title', 'New channel')
  await plus.click()
  await expect(page.getByRole('dialog', { name: 'Loading' })).toContainText('Loading…')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(plus).toBeFocused()
  release()
  await page.unrouteAll({ behavior: 'wait' })

  // The keyboard starts in the name.
  await plus.click()
  const dialog = page.getByRole('dialog', { name: 'New channel' })
  const name = dialog.getByRole('textbox', { name: 'Name' })
  const topic = dialog.getByRole('textbox', { name: 'Topic' })
  const error = dialog.getByRole('alert')
  await expect(name).toBeFocused()
  await expect(name).toHaveAttribute('placeholder', 'design-review')
  await expect(topic).toHaveAttribute('placeholder', 'What it is for (optional)')
  expect(dialogCode()).toHaveLength(1)

  // A field with a problem says why and takes the keyboard back; a change clears it.
  await dialog.getByRole('button', { name: 'Create' }).click()
  await expect(error).toHaveText('A channel needs a name.')
  await expect(name).toBeFocused()
  await expect(name).toHaveAttribute('aria-invalid', 'true')
  await name.fill('Team News')
  await expect(error).toBeHidden()
  await expect(name).not.toHaveAttribute('aria-invalid')
  await topic.fill('x'.repeat(251))
  await name.press('Enter')
  await expect(error).toHaveText('A topic has at most 250 characters.')
  await expect(topic).toBeFocused()
  await topic.fill('What is new')

  // Public, as it starts: its people can't be ticked, and this person isn't among them. Return
  // creates it; it opens with the keyboard in its composer, and others see it at once.
  const tick = (who: string) => dialog.getByRole('checkbox', { name: new RegExp(`^${who} `) })
  await expect(tick('Ike Invited')).toBeDisabled()
  await expect(tick('Nia Newchannel')).toHaveCount(0)
  await topic.press('Enter')
  await expect(dialog).toHaveCount(0)
  await expect(heading(page)).toHaveText('team-news')
  await expect(page.getByText('What is new', { exact: true })).toBeVisible()
  await expect(page).toHaveTitle('#team-news · Acme')
  await expect(composer(page)).toBeFocused()
  const news = shownId(page)
  expect(made()).toEqual([
    {
      what: `POST /workspaces/${o.ws}/channels`,
      body: { id: news, kind: 'public', name: 'team-news', topic: 'What is new', members: [] },
    },
  ])
  await expect(channelRow(ikes.page, 'team-news')).toHaveAccessibleName('team-news')
  // Its maker may edit it; a public channel has no list of members.
  await expect(page.getByRole('button', { name: 'Edit', exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: /^\d+ members?$/ })).toHaveCount(0)

  // Private, with the people ticked: Ike sees it, Lou (ticked, then not) doesn't.
  await plus.click()
  await name.fill('Nia Private')
  await dialog.getByRole('radio', { name: 'Private: only people you add' }).check()
  await expect(tick('Ike Invited')).toBeEnabled()
  await tick('Ike Invited').check()
  await tick('Lou Leftout').check()
  await tick('Lou Leftout').uncheck()
  await dialog.getByRole('button', { name: 'Create' }).click()
  await expect(heading(page)).toHaveText('nia-private')
  await expect(page.getByText('Private: members only')).toBeVisible()
  await expect(page.getByRole('button', { name: '2 members' })).toBeVisible()
  await expect(composer(page)).toBeFocused()
  expect(made()[1]).toEqual({
    what: `POST /workspaces/${o.ws}/channels`,
    body: { id: shownId(page), kind: 'private', name: 'nia-private', topic: '', members: [ike.id] },
  })
  await expect(channelRow(ikes.page, 'nia-private')).toHaveAccessibleName('Private nia-private')
  expect((await seen(lou)).map((c) => c.name)).not.toContain('nia-private')
  // Back goes to where it was made.
  await page.goBack()
  await expect(heading(page)).toHaveText('team-news')

  // Refused by the server: the toast says why, and the page goes back to where it was made.
  const endpoint = `**/api/v1/workspaces/${o.ws}/channels`
  await page.route(endpoint, (route) =>
    route.fulfill({ status: 403, json: { error: { code: 'forbidden', message: 'Refused for this test.' } } }),
  )
  await plus.click()
  await name.fill('refused-room')
  await name.press('Enter')
  await expect(toast(page, 'Refused for this test.')).toBeVisible()
  await expect(page).toHaveURL(new RegExp(`/c/${news}$`))
  await expect(heading(page)).toHaveText('team-news')
  await expect(channelRow(page, 'refused-room')).toHaveCount(0)
  await page.unroute(endpoint)

  // Offline, nothing can be made: the button says so.
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await expect(plus).toBeDisabled()
  await expect(plus).toHaveAttribute('title', OFFLINE)
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(plus).toBeEnabled()

  // A guest has no New channel, by button or by keys, but writes to people.
  const gil = await opened(browser, 'gil.guestchat@example.com')
  await expect(sidebar(gil.page).getByRole('button', { name: 'New channel' })).toHaveCount(0)
  await gil.page.keyboard.press('n')
  await gil.page.keyboard.press('c')
  await expect(gil.page.getByRole('dialog')).toHaveCount(0)
  await gil.page.keyboard.press('n')
  await gil.page.keyboard.press('m')
  await expect(gil.page.getByRole('dialog', { name: 'New message' })).toContainText(
    'As a guest you can message the owner, admins and people who share a project or channel with you.',
  )
  expect(problems).toEqual([])
  expect(ikes.problems).toEqual([])
  expect(gil.problems).toEqual([])
})

test('New message opens the direct message there is, or starts one, and follows one that crossed it', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const dee = await join(o, playwright, baseURL!, { name: 'Dee Directer', email: 'dee.directer@example.com' })
  const max = await join(o, playwright, baseURL!, { name: 'Max Messaged', email: 'max.messaged@example.com' })
  const rae = await join(o, playwright, baseURL!, { name: 'Rae Racer', email: 'rae.racer@example.com' })
  const del = await join(o, playwright, baseURL!, { name: 'Del Deactivated', email: 'del.deactivated@example.com' })
  const yard = await project(o, 'Chat Dialog Yard', 'CDY')
  await join(o, playwright, baseURL!, {
    name: 'Gia Guestnote',
    email: 'gia.guestnote@example.com',
    role: 'guest',
    projects: [{ project_id: yard.id, role: 'editor' }],
  })
  await call(o, 'POST', `/workspaces/${o.ws}/members/${del.id}/deactivate`)
  const withMax = await call<ChannelRecord>(dee, 'POST', `/workspaces/${o.ws}/dms`, { user_id: max.id })
  const { page, problems, changes } = await opened(browser, dee.email)
  const started = () => changes.filter((c) => c.what === `POST /workspaces/${o.ws}/dms`)

  // Everyone active this person can see, but themselves, by name; the first has the keyboard.
  const plus = sidebar(page).getByRole('button', { name: 'New message' })
  await plus.click()
  const dialog = page.getByRole('dialog', { name: 'New message' })
  await expect(dialog.getByText('Choose a person.', { exact: true })).toBeVisible()
  const rows = dialog.getByRole('list', { name: 'People' }).getByRole('button')
  const row = (who: string) => rows.filter({ hasText: who })
  await expect(rows.first()).toBeFocused()
  const names = await rows.locator('.t').allInnerTexts()
  expect(names).not.toContain('Dee Directer')
  expect(names).not.toContain('Del Deactivated')
  const order = ['Gia Guestnote', 'Max Messaged', OWNER.name, 'Rae Racer'].map((n) => names.indexOf(n))
  expect(order.every((i) => i >= 0)).toBe(true)
  expect(order).toEqual([...order].sort((a, b) => a - b))
  await expect(row('Gia Guestnote')).toContainText('guest')

  // The one there is opens, and nothing is sent; chosen again from there, the keyboard is back in
  // its composer.
  await row('Max Messaged').click()
  await expect(dialog).toHaveCount(0)
  await expect(page).toHaveURL(new RegExp(`/c/${withMax.id}$`))
  await expect(heading(page)).toHaveText('Max Messaged')
  await expect(composer(page)).toBeFocused()
  await plus.click()
  await row('Max Messaged').click()
  await expect(dialog).toHaveCount(0)
  await expect(page).toHaveURL(new RegExp(`/c/${withMax.id}$`))
  await expect(composer(page)).toBeFocused()
  expect(started()).toEqual([])

  // A new one opens at once, with the id this page gave it, and can be written in straight away.
  await plus.click()
  await row('Rae Racer').click()
  await expect(heading(page)).toHaveText('Rae Racer')
  await expect(page).toHaveTitle('Rae Racer · Acme')
  const withRae = shownId(page)
  expect(started()).toEqual([{ what: `POST /workspaces/${o.ws}/dms`, body: { user_id: rae.id, id: withRae } }])
  await expect(dms(page).getByRole('link', { name: /Rae Racer/ })).toHaveAttribute('aria-current', 'page')
  await composer(page).fill('hello rae')
  await composer(page).press('Enter')
  // Rae reads it on the server, once the direct message and then the message are there.
  const raeReads = async () => {
    const r = await rae.api.fetch(`/api/v1/channels/${withRae}/messages`)
    return r.ok() ? ((await r.json()) as MessageRecord[]).map((m) => m.body) : r.status()
  }
  await expect.poll(raeReads).toEqual(['hello rae'])

  // The owner starts one with this person at the same moment: the server answers with the owner's,
  // and the page goes there; Back doesn't come to the one that wasn't made.
  const endpoint = `**/api/v1/workspaces/${o.ws}/dms`
  let theirs: ChannelRecord | undefined
  await page.route(endpoint, async (route) => {
    theirs = await call<ChannelRecord>(o, 'POST', `/workspaces/${o.ws}/dms`, { user_id: dee.id })
    await route.continue()
  })
  await plus.click()
  await row(OWNER.name).click()
  await expect.poll(() => theirs?.id).toBeDefined()
  await expect(page).toHaveURL(new RegExp(`/c/${theirs!.id}$`))
  await expect(heading(page)).toHaveText(OWNER.name)
  await expect(dms(page).getByRole('link', { name: new RegExp(OWNER.name) })).toHaveCount(1)
  await page.unroute(endpoint)
  await page.goBack()
  await expect(heading(page)).toHaveText('Rae Racer')

  // Offline: the one there is opens; a new one waits, the dialog stays, and the toast says why.
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await plus.click()
  await row('Max Messaged').click()
  await expect(page).toHaveURL(new RegExp(`/c/${withMax.id}$`))
  await plus.click()
  await row('Gia Guestnote').click()
  await expect(toast(page, OFFLINE)).toBeVisible()
  await expect(dialog).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(plus, 'the keyboard back on the button').toBeFocused()
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  expect(started()).toHaveLength(2)
  expect(problems).toEqual([])
})

test("a private channel's members: adding, taking out, leaving; and editing a channel's name and topic", async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const cara = await join(o, playwright, baseURL!, { name: 'Cara Creator', email: 'cara.creator@example.com' })
  const ben = await join(o, playwright, baseURL!, { name: 'Ben Brought', email: 'ben.brought@example.com' })
  const tia = await join(o, playwright, baseURL!, { name: 'Tia Takenout', email: 'tia.takenout@example.com' })
  await join(o, playwright, baseURL!, { name: 'Ola Onlooker', email: 'ola.onlooker@example.com' })
  const room = await call<ChannelRecord>(cara, 'POST', `/workspaces/${o.ws}/channels`, {
    kind: 'private',
    name: 'cara-room',
    members: [tia.id],
  })
  const { page, problems, changes } = await opened(browser, cara.email)
  const memberChanges = () => changes.filter((c) => c.what.includes(`/channels/${room.id}/members/`))
  const patches = () => changes.filter((c) => c.what.startsWith('PATCH '))
  await channelRow(page, 'cara-room').click()
  await expect(composer(page)).toBeFocused()

  // The header's button lists the members, and says its key.
  const membersOf = (n: number) => page.getByRole('button', { name: `${n} member${n === 1 ? '' : 's'}` })
  await expect(membersOf(2)).toHaveAttribute('title', `Members (${MAC ? '⇧U' : 'Shift+U'})`)
  await membersOf(2).click()
  const dialog = page.getByRole('dialog', { name: 'Members of #cara-room' })
  const inside = dialog.getByRole('list', { name: 'Members' }).getByRole('listitem')
  await expect(inside).toHaveText([/Cara Creator\s*member\s*Leave$/, /Tia Takenout\s*member\s*Remove$/])
  const addable = dialog.getByRole('list', { name: 'Add people' }).getByRole('button')
  await expect(addable.filter({ hasText: 'Cara Creator' })).toHaveCount(0)
  await expect(addable.filter({ hasText: 'Ola Onlooker' })).toHaveCount(1)
  await expect(dialog).toContainText(
    'In private channels and DMs, membership is the only way in. Reading a channel never grants access.',
  )

  // Adding: Ben is in, here and on the server; the keyboard goes to the Add that took his place.
  const adds = await addable.evaluateAll((buttons) => buttons.map((b) => b.getAttribute('aria-label')!))
  const at = adds.indexOf('Add Ben Brought')
  await dialog.getByRole('button', { name: 'Add Ben Brought' }).click()
  await expect(inside).toHaveText([/Ben Brought.*Remove$/, /Cara Creator.*Leave$/, /Tia Takenout.*Remove$/])
  await expect(dialog.getByRole('button', { name: adds[at + 1] ?? adds[at - 1]!, exact: true })).toBeFocused()
  await expect(membersOf(3)).toBeVisible()
  await expect.poll(async () => (await seen(ben)).map((c) => c.id)).toContain(room.id)

  // Taking out: Tia is out; the keyboard goes to the button before, there being none after.
  await dialog.getByRole('button', { name: 'Remove Tia Takenout' }).click()
  await expect(inside).toHaveText([/Ben Brought/, /Cara Creator/])
  await expect(dialog.getByRole('button', { name: 'Leave #cara-room' })).toBeFocused()
  await expect.poll(async () => (await seen(tia)).map((c) => c.id)).not.toContain(room.id)
  expect(memberChanges()).toEqual([
    { what: `PUT /channels/${room.id}/members/${ben.id}`, body: {} },
    { what: `DELETE /channels/${room.id}/members/${tia.id}`, body: null },
  ])
  await dialog.getByRole('button', { name: 'Done' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(membersOf(2), 'the keyboard back on the button').toBeFocused()

  // Someone in it who didn't make it: no Edit, and they can only take themselves out; they let
  // people in too.
  const bens = await opened(browser, ben.email)
  await channelRow(bens.page, 'cara-room').click()
  await expect(bens.page.getByRole('button', { name: 'Edit', exact: true })).toHaveCount(0)
  await bens.page.getByRole('button', { name: '2 members' }).click()
  const bensDialog = bens.page.getByRole('dialog', { name: 'Members of #cara-room' })
  await expect(bensDialog.getByRole('button', { name: /^Remove / })).toHaveCount(0)
  await expect(bensDialog.getByRole('button', { name: 'Leave #cara-room' })).toBeVisible()
  await expect(bensDialog.getByRole('list', { name: 'Add people' })).toBeVisible()
  await bens.page.keyboard.press('Escape')

  // Editing: the button says its key; unchanged, nothing is sent; an empty name says why.
  const edit = page.getByRole('button', { name: 'Edit', exact: true })
  await expect(edit).toHaveAttribute('title', `Edit channel (${MAC ? '⇧R' : 'Shift+R'})`)
  await edit.click()
  const editor = page.getByRole('dialog', { name: 'Edit channel' })
  const editName = editor.getByRole('textbox', { name: 'Name' })
  const editTopic = editor.getByRole('textbox', { name: 'Topic' })
  await expect(editName).toBeFocused()
  await expect(editName).toHaveValue('cara-room')
  await expect(editTopic).toHaveAttribute('placeholder', 'What it is for')
  await editName.press('Enter')
  await expect(editor).toHaveCount(0)
  await edit.click()
  await editName.fill('  ')
  await editName.press('Enter')
  await expect(editor.getByRole('alert')).toHaveText('A channel needs a name.')
  await editName.fill('Cara Space')
  await editTopic.fill('Plans for the space')
  await editor.getByRole('button', { name: 'Save' }).click()
  await expect(editor).toHaveCount(0)
  await expect(heading(page)).toHaveText('cara-space')
  await expect(page.getByText('Plans for the space', { exact: true })).toBeVisible()
  await expect(page).toHaveTitle('#cara-space · Acme')
  expect(patches()).toEqual([
    { what: `PATCH /channels/${room.id}`, body: { name: 'cara-space', topic: 'Plans for the space' } },
  ])
  // Others see it as it happens.
  await expect(heading(bens.page)).toHaveText('cara-space')
  await expect(channelRow(bens.page, 'cara-space')).toBeVisible()

  // Taken out while the list is open: it closes, and the channel goes.
  await bens.page.getByRole('button', { name: '2 members' }).click()
  await expect(bens.page.getByRole('dialog', { name: 'Members of #cara-space' })).toBeVisible()
  await call(cara, 'DELETE', `/channels/${room.id}/members/${ben.id}`)
  await expect(bens.page.getByRole('dialog')).toHaveCount(0)
  await expect(channelRow(bens.page, 'cara-space')).toHaveCount(0)

  // Leaving: the channel goes from the sidebar, and the page goes Home.
  await membersOf(1).click()
  const last = page.getByRole('dialog', { name: 'Members of #cara-space' })
  await last.getByRole('button', { name: 'Leave #cara-space' }).click()
  await expect(page).toHaveURL(/\/w\/acme$/)
  await expect(greeting(page)).toBeVisible()
  await expect(channelRow(page, 'cara-space')).toHaveCount(0)
  await expect.poll(async () => (await seen(cara)).map((c) => c.id)).not.toContain(room.id)
  expect(problems).toEqual([])
  expect(bens.problems).toEqual([])
})
