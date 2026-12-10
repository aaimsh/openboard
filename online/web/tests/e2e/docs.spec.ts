// Pages in the browser: the sidebar's Docs (the workspace's pages as a tree, archived ones after
// them), a project's Docs tab (its pages, who is editing each, their versions), and a page: where
// it is, its title and version, its text formatted, someone else's text as they type it with who
// they are and for how long, why it can only be read, where it is mentioned, and a page that can't
// be seen as Not found.
import { expect, test, type Browser, type Page } from '@playwright/test'
import { docMention } from '../../src/lib/state/chat-rules.ts'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { project, task } from './projects.ts'
import { client, stopSessions } from './sessions.ts'
import { connection, join, signIn } from './team.ts'
import { watch } from './watch.ts'

test.afterEach(stopSessions)

/** A browser of the person's own, live on Home, with what its page reports that it shouldn't and
 * the scripts it loaded. */
async function opened(browser: Browser, email: string) {
  const page = await (await browser.newContext()).newPage()
  const problems = await watch(page)
  const scripts: string[] = []
  page.on('request', (r) => {
    if (r.resourceType() === 'script') scripts.push(new URL(r.url()).pathname)
  })
  await page.goto('/')
  await signIn(page, email)
  await expect(connection(page)).toContainText('Connected')
  return { page, problems, scripts }
}

type NewPage = { title: string; project_id?: string; parent_id?: string; content?: string }

async function made(o: Owner, body: NewPage): Promise<DocRecord> {
  return call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, body)
}

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const docs = (page: Page) => sidebar(page).getByRole('list', { name: 'Docs' })
const docsTab = (page: Page) => page.getByRole('navigation', { name: 'Project' }).getByRole('link', { name: 'Docs' })
const header = (page: Page) => page.getByRole('main').locator('.head')
/** The page's title, named by it while it is a field to edit (its text may have headings of the
 * first level too). */
const heading = (page: Page) => header(page).getByRole('heading', { level: 1 })
const banner = (page: Page) => page.getByRole('main').locator('.lease')
/** What the banner says, besides the editor's avatar. */
const said = (page: Page) => banner(page).locator(':scope > :not(.av)')
const text = (page: Page) => page.getByRole('main').locator('.md')
/** Picks View: the page to read, though the person can edit it. */
const view = (page: Page) =>
  page.getByRole('group', { name: 'Edit or view' }).getByRole('button', { name: 'View' }).click()

test('the sidebar and a project’s Docs tab list pages as trees, and a page says where it is', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const room = await made(o, { title: 'Reading room', content: '# Reading room\n\nWhere we **read** together.' })
  const list = await made(o, { title: 'Reading list', parent_id: room.id })
  const shelf = await made(o, { title: 'Reading shelf', parent_id: list.id, content: '\n  \n' })
  const old = await made(o, { title: 'Old reading' })
  await call(o, 'POST', `/docs/${old.id}/archive`)
  const p = await project(o, 'Pages tab checks', 'PGTC')
  const draft = await made(o, { title: 'Changelog draft', project_id: p.id })
  await call(o, 'PUT', `/docs/${draft.id}/content`, { base_version: 1, content: 'Second version' })
  const steps = await made(o, { title: 'Changelog steps', project_id: p.id, parent_id: draft.id })
  await project(o, 'Pageless checks', 'PGLC')
  const { page, problems, scripts } = await opened(browser, OWNER.email)
  const pageCode = () => scripts.filter((s) => /\/Page-[\w-]+\.js$/.test(s))

  // The workspace's pages, each under the page it is in, and the archived ones after all the
  // others, dimmed.
  const row = (name: string) => docs(page).getByRole('link', { name, exact: true })
  await expect(row('Reading room')).toHaveCSS('padding-inline-start', '8px')
  await expect(row('Reading list')).toHaveCSS('padding-inline-start', '22px')
  await expect(row('Reading shelf')).toHaveCSS('padding-inline-start', '36px')
  await expect(row('Old reading archived')).toHaveClass(/\bgone\b/)
  const rows = await docs(page)
    .getByRole('link')
    .evaluateAll((all) => all.map((a) => ({ title: a.querySelector('.t')!.textContent, gone: a.matches('.gone') })))
  const at = (title: string) => rows.findIndex((r) => r.title === title)
  expect([at('Reading list'), at('Reading shelf')]).toEqual([at('Reading room') + 1, at('Reading room') + 2])
  const firstGone = rows.findIndex((r) => r.gone)
  expect(
    rows.slice(firstGone).every((r) => r.gone),
    'archived ones after the rest',
  ).toBe(true)
  expect(at('Old reading')).toBeGreaterThanOrEqual(firstGone)

  // A page says where it is and which version it shows. Its code comes when one first opens.
  expect(pageCode()).toEqual([])
  await row('Reading list').click()
  await expect(page).toHaveURL(`/w/acme/d/${list.id}`)
  await expect(page).toHaveTitle('Reading list · Acme')
  await expect(heading(page)).toHaveAccessibleName('Reading list')
  await expect(header(page).locator('.place')).toHaveText('Workspace › Reading room ›')
  await expect(header(page).locator('.save')).toHaveText('v1')
  // The owner can edit it, so it opens to edit (docs-edit.spec.ts); View shows it to read.
  await view(page)
  await expect(page.getByRole('main').getByText('This page is empty.')).toBeVisible()
  // The text is on the page itself, at a line length that reads (the prototype's .pv), not in a
  // box.
  const column = page.getByRole('main').locator('.pv > div')
  await expect(column).toHaveCSS('max-width', '780px')
  await expect(column).toHaveCSS('border-top-style', 'none')
  await expect(row('Reading list')).toHaveAttribute('aria-current', 'page')
  expect(pageCode()).toHaveLength(1)
  // Blank lines are nothing to show either.
  await row('Reading shelf').click()
  await expect(page).toHaveURL(`/w/acme/d/${shelf.id}`)
  await expect(header(page).locator('.place')).toHaveText('Workspace › Reading room › Reading list ›')
  await view(page)
  await expect(page.getByRole('main').getByText('This page is empty.')).toBeVisible()
  await expect(text(page)).toHaveCount(0)
  // Its text, formatted.
  await row('Reading room').click()
  await expect(text(page).locator('h1')).toHaveText('Reading room')
  await expect(text(page).locator('strong')).toHaveText('read')
  await expect(header(page).locator('.place')).toHaveText('Workspace ›')
  await expect(row('Reading list')).not.toHaveAttribute('aria-current')
  await expect(banner(page), 'nothing to say: the owner can edit it, and nobody is').toHaveCount(0)

  // A project's pages are in its Docs tab, with their versions.
  await sidebar(page).getByRole('link', { name: 'Pages tab checks' }).click()
  await docsTab(page).click()
  await expect(page).toHaveURL('/w/acme/p/PGTC/docs')
  await expect(page).toHaveTitle('Docs · Pages tab checks · Acme')
  await expect(docsTab(page)).toHaveAttribute('aria-current', 'page')
  await expect(page.getByText("Project pages follow the project's access: viewers read, editors edit.")).toBeVisible()
  const pages = page.getByRole('list', { name: 'Pages' }).getByRole('link')
  await expect(pages).toHaveText([/^\s*Changelog draft\s*v2$/, /^\s*Changelog steps\s*v1$/])
  await expect(pages.nth(0)).toHaveCSS('padding-inline-start', '4px')
  await expect(pages.nth(1)).toHaveCSS('padding-inline-start', '24px')
  await pages.nth(1).click()
  await expect(page).toHaveURL(`/w/acme/d/${steps.id}`)
  await expect(header(page).locator('.place')).toHaveText('Pages tab checks › Changelog draft ›')
  await expect(page).toHaveTitle('Changelog steps · Acme')
  expect(pageCode(), 'loaded once').toHaveLength(1)
  await sidebar(page).getByRole('link', { name: 'Pageless checks' }).click()
  await docsTab(page).click()
  await expect(page.getByRole('main').getByText('No pages yet.')).toBeVisible()
  expect(problems).toEqual([])
})

test('someone else’s typing shows as it is typed, with who is editing and for how long, until they stop', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Live pages checks', 'LPGC')
  const pia = await join(o, playwright, baseURL!, { name: 'Pia Pagewright', email: 'pia.pagewright@example.com' })
  const vic = await join(o, playwright, baseURL!, {
    name: 'Vic Viewonly',
    email: 'vic.viewonly@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const minutes = await made(o, { title: 'Live minutes', project_id: p.id, content: '# Live minutes\n\nNothing yet.' })
  const maya = await opened(browser, OWNER.email)
  const viewer = await opened(browser, vic.email)
  for (const { page } of [maya, viewer]) {
    await page.goto(`/w/acme/d/${minutes.id}`)
    await expect(heading(page)).toHaveAccessibleName('Live minutes')
  }
  await expect(banner(maya.page)).toHaveCount(0)
  await expect(banner(viewer.page)).toHaveText('View only: you can view this project.')

  // Pia types: both see her text within 2 s, who is typing it, and for how long she holds it.
  const pias = await client(baseURL!, pia.email)
  expect(pias.session.startEditing(minutes.id)).toBe(true)
  const started = Date.now()
  let typed = '# Live minutes\n\nPia writes **this** now.'
  pias.session.typeDoc(minutes.id, typed)
  // She keeps typing, so nothing is saved yet: what shows comes as she types it.
  const typing = setInterval(() => pias.session.typeDoc(minutes.id, (typed += '.')), 300)
  try {
    for (const { page } of [maya, viewer]) {
      await expect(text(page).locator('strong')).toHaveText('this', { timeout: 2000 })
    }
    expect(Date.now() - started).toBeLessThan(2000)
    for (const { page } of [maya, viewer]) await expect(header(page).locator('.save'), 'not saved yet').toHaveText('v1')
  } finally {
    clearInterval(typing)
  }
  await expect(said(maya.page)).toHaveText(
    /^Pia Pagewright is editing\. You see their changes live; you can edit when they stop \((30|29|28) s\)\.$/,
  )
  await expect(banner(maya.page).locator('.av')).toHaveText('PP')
  await expect(said(viewer.page), 'a viewer can’t edit it after her').toHaveText(
    'Pia Pagewright is editing. You see their changes live.',
  )
  // Her time counts down.
  const seconds = async () => Number(/\((\d+) s\)/.exec((await said(maya.page).textContent()) ?? '')?.[1])
  const first = await seconds()
  await expect.poll(seconds, { timeout: 4000 }).toBeLessThan(first)
  // Her text is saved after a pause: a new version.
  for (const { page } of [maya, viewer]) await expect(header(page).locator('.save')).toHaveText('v2')

  // The project's Docs tab says who is editing which page.
  await sidebar(maya.page).getByRole('link', { name: 'Live pages checks' }).click()
  await docsTab(maya.page).click()
  const row = maya.page.getByRole('list', { name: 'Pages' }).getByRole('link')
  await expect(row).toHaveText(/^\s*Live minutes\s*Pia Pagewright is editing\s*v2$/)

  // She stops: the page is free, and shows its saved text.
  pias.session.stopEditing(minutes.id)
  await expect(row).toHaveText(/^\s*Live minutes\s*v2$/)
  await expect(banner(viewer.page)).toHaveText('View only: you can view this project.')
  await expect(text(viewer.page).locator('strong')).toHaveText('this')
  expect(maya.problems).toEqual([])
  expect(viewer.problems).toEqual([])
})

test('a page lists where it is mentioned, and mentions open what they name', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const map = await made(o, { title: 'Map room', content: 'Maps live here.' })
  const p = await project(o, 'Guide checks', 'GDCK')
  await task(o, p, { title: 'Compass', notes: `Kept in ${docMention(map.id, 'Map room')}` })
  const guide = await made(o, { title: 'Field guide', content: `Read ${docMention(map.id, 'Map room')} and @GDCK-1.` })
  const talk = await call<ChannelRecord>(o, 'POST', `/workspaces/${o.ws}/channels`, {
    kind: 'public',
    name: 'map-talk',
  })
  await call(o, 'POST', `/channels/${talk.id}/messages`, { body: `Find it in ${docMention(map.id, 'Map room')}` })
  const { page, problems } = await opened(browser, OWNER.email)
  const main = page.getByRole('main')
  const toMap = () => docs(page).getByRole('link', { name: 'Map room', exact: true }).click()

  // Messages, pages and work items that mention the page, among the places this person can see.
  await toMap()
  await expect(heading(page)).toHaveAccessibleName('Map room')
  const mentioned = main.getByRole('list', { name: /^Mentioned in/ }).getByRole('listitem')
  await expect(main.getByRole('heading', { name: 'Mentioned in 3' })).toBeVisible()
  await expect(mentioned).toHaveText([
    /^\s*#map-talk\s*Maya Chen · just now$/,
    /^\s*Field guide$/,
    /^\s*GDCK-1 Compass$/,
  ])
  await expect(main.getByText('Only places you can see are listed.')).toBeVisible()
  // What is said while it is open shows.
  await call(o, 'POST', `/channels/${talk.id}/messages`, { body: `Again: ${docMention(map.id, 'Map room')}` })
  await expect(main.getByRole('heading', { name: 'Mentioned in 4' })).toBeVisible()

  // A row opens the page it names, whose mentions are chips that open what they name.
  await mentioned.getByRole('link', { name: 'Field guide' }).click()
  await expect(page).toHaveURL(`/w/acme/d/${guide.id}`)
  await expect(text(page).getByRole('link', { name: 'Task GDCK-1 Compass' })).toBeVisible()
  await text(page).locator('.mention.obj', { hasText: 'Map room' }).click()
  await expect(page).toHaveURL(`/w/acme/d/${map.id}`)
  // A work item's row opens its sheet over the page; the sheet lists the pages that mention it.
  await mentioned.getByRole('link', { name: 'GDCK-1 Compass' }).click()
  await expect(page).toHaveURL(`/w/acme/d/${map.id}?item=GDCK-1`)
  const sheet = page.getByRole('dialog', { name: 'GDCK-1 Compass' })
  await expect(sheet.getByRole('heading', { name: 'Mentioned in 1' })).toBeVisible()
  const sheetRows = sheet.getByRole('list', { name: /^Mentioned in/ }).getByRole('listitem')
  await expect(sheetRows).toHaveText([/^\s*Field guide$/])
  await sheetRows.getByRole('link', { name: 'Field guide' }).click()
  await expect(page).toHaveURL(`/w/acme/d/${guide.id}`)
  await expect(page.getByRole('dialog')).toHaveCount(0)
  // A message's row opens its channel, where the chip opens the page.
  await toMap()
  await mentioned
    .getByRole('link', { name: /^#map-talk/ })
    .first()
    .click()
  await expect(page).toHaveURL(new RegExp(`/c/${talk.id}$`))
  await page.getByRole('region', { name: 'Messages' }).locator('.mention.obj', { hasText: 'Map room' }).first().click()
  await expect(page).toHaveURL(`/w/acme/d/${map.id}`)
  // A page nothing mentions shows no list.
  await docs(page).getByRole('link', { name: 'Field guide', exact: true }).click()
  await expect(heading(page)).toHaveAccessibleName('Field guide')
  await expect(main.getByRole('heading', { name: /^Mentioned in/ })).toHaveCount(0)
  expect(problems).toEqual([])
})

test('a page shows only to people who can see it, and says why it can only be read', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Guest pages checks', 'GPGC', 'private')
  const shut = await project(o, 'Shut pages checks', 'SPGC', 'private')
  const gia = await join(o, playwright, baseURL!, {
    name: 'Gia Guestpage',
    email: 'gia.guestpage@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const office = await made(o, { title: 'Back office' })
  await made(o, {
    title: 'Visitor notes',
    project_id: p.id,
    content: `Ask about ${docMention(office.id, 'Back office')}.`,
  })
  const plans = await made(o, { title: 'Shut plans', project_id: shut.id })
  const { page, problems } = await opened(browser, gia.email)

  // Workspace pages are for members: a guest's sidebar says where her pages are.
  await expect(
    sidebar(page).getByText('Workspace pages are for members. Your project pages are in each project.'),
  ).toBeVisible()
  await expect(docs(page)).toHaveCount(0)
  // Her project's pages, which she reads; a page she can't see leaks no title.
  await sidebar(page)
    .getByRole('link', { name: /^Guest pages checks/ })
    .click()
  await docsTab(page).click()
  await page
    .getByRole('list', { name: 'Pages' })
    .getByRole('link', { name: /^Visitor notes/ })
    .click()
  await expect(heading(page)).toHaveAccessibleName('Visitor notes')
  await expect(banner(page)).toHaveText('View only: you can view this project.')
  await expect(text(page).locator('.mention.hid')).toHaveText('@Hidden page')
  await expect(text(page)).not.toContainText('Back office')
  // Pages she can't see are Not found, by their address too.
  for (const hidden of [office.id, plans.id, '00000000-0000-0000-0000-000000000000']) {
    await page.goto(`/w/acme/d/${hidden}`)
    await expect(heading(page)).toHaveAccessibleName('Not found')
    await expect(page).toHaveTitle('Not found · Acme')
  }
  expect(problems).toEqual([])

  // An archived page, and a page of an archived project, can only be read, and say so.
  const old = await made(o, { title: 'Old map', content: 'Old.' })
  await call(o, 'POST', `/docs/${old.id}/archive`)
  const shelved = await project(o, 'Shelved pages checks', 'SHPC')
  const kept = await made(o, { title: 'Kept plans', project_id: shelved.id })
  await call(o, 'POST', `/projects/${shelved.id}/archive`)
  const maya = await opened(browser, OWNER.email)
  await docs(maya.page).getByRole('link', { name: 'Old map archived', exact: true }).click()
  await expect(heading(maya.page)).toHaveAccessibleName('Old map')
  await expect(header(maya.page).locator('.chip')).toHaveText('Archived: read-only')
  await expect(banner(maya.page)).toHaveText('This page is archived, so it is read-only.')
  await maya.page.goto(`/w/acme/d/${kept.id}`)
  await expect(heading(maya.page)).toHaveAccessibleName('Kept plans')
  await expect(header(maya.page).locator('.chip')).toHaveCount(0)
  await expect(banner(maya.page)).toHaveText('This project is archived, so its pages are read-only.')
  expect(maya.problems).toEqual([])
})
