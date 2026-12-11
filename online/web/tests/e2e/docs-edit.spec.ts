// Editing a page in the browser: a page opens to edit for people who can edit it, formatted as it
// reads and edited in place: Markdown typed is formatted as it is typed, and pasted Markdown is
// read as Markdown. What is typed goes to others as it is typed and is saved after a pause; one
// person edits at a time, View lets the page go; the title is a field; `@` offers people, work
// items and pages by the caret; an edit lease runs out after 30 s without typing; a save that
// crossed another asks what to keep; a change that can't be saved is kept to copy; offline, the
// editor can't be typed in and what waits is saved once back; signing out or closing the tab
// right after typing saves what was typed first.
import { expect, test, type Browser, type Locator, type Page } from './fixtures.ts'
import { docMention, personMention } from '../../src/lib/state/chat-rules.ts'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import type { RevisionRecord } from '../../src/lib/types/RevisionRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { project, task } from './projects.ts'
import { connection, join, signIn } from './team.ts'
import { watch } from './watch.ts'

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

type NewPage = { title: string; project_id?: string; content?: string }

async function made(o: Owner, body: NewPage): Promise<DocRecord> {
  return call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, body)
}

const stored = async (o: Owner, doc: string) => call<DocRecord>(o, 'GET', `/docs/${doc}`)

const header = (page: Page) => page.getByRole('main').locator('.head')
const heading = (page: Page) => header(page).getByRole('heading', { level: 1 })
const saveState = (page: Page) => header(page).locator('.save')
const tabs = (page: Page) => page.getByRole('group', { name: 'Edit or view' })
const titleField = (page: Page) => page.getByRole('textbox', { name: 'Page title' })
const editor = (page: Page) => page.getByRole('textbox', { name: 'Page text' })
/** The page's blocks, as its editor shows them: a heading, a paragraph, a list… */
const blocks = (page: Page) => editor(page).locator(':scope > *')
/** What each block is (`H1`, `P`, `UL`…). */
const kinds = (page: Page) => blocks(page).evaluateAll((all) => all.map((block) => block.tagName))
const banner = (page: Page) => page.getByRole('main').locator('.lease')
/** What the banner says, besides the editor's avatar. */
const said = (page: Page) => banner(page).locator(':scope > :not(.av)')
const text = (page: Page) => page.getByRole('main').locator('.md')
const toast = (page: Page, name: string) => page.locator('#toasts').getByRole('button', { name })
const sidebarDocs = (page: Page) =>
  page.getByRole('navigation', { name: 'Workspace' }).getByRole('list', { name: 'Docs' })
const YOU_EDIT = "You are editing. Others see your text live and can't edit until you stop for 30 s. Autosaves."

/** Puts the caret at the end of the page's text (from the keyboard: a click could land on a link). */
async function toEnd(page: Page) {
  await editor(page).focus()
  await page.keyboard.press('Control+End')
}

/** Holds the page's saves on their way to the server until let go; `seen` counts those sent. */
async function heldSaves(page: Page, doc: string) {
  let gate = Promise.resolve()
  let open = () => {}
  let seen = 0
  await page.route(`**/api/v1/docs/${doc}/content`, async (route) => {
    seen++
    await gate
    await route.continue()
  })
  return {
    hold: () => (gate = new Promise<void>((go) => (open = go))),
    letGo: () => open(),
    seen: () => seen,
  }
}

/** Where each run of text in `root` starts, by its first letter, with the text. */
const places = (root: Locator) =>
  root.evaluate((element) => {
    const out: [string, number, number][] = []
    const walk = document.createTreeWalker(element, NodeFilter.SHOW_TEXT)
    for (let node = walk.nextNode(); node !== null; node = walk.nextNode()) {
      const at = node.textContent!.search(/\S/)
      if (at < 0) continue
      const range = document.createRange()
      range.setStart(node, at)
      range.setEnd(node, at + 1)
      const box = range.getBoundingClientRect()
      out.push([node.textContent!.trim(), box.left, box.top])
    }
    return out
  })

/** The same text in the same places, to within a pixel. */
function samePlaces(seen: [string, number, number][], were: [string, number, number][]) {
  expect(seen.map(([words]) => words)).toEqual(were.map(([words]) => words))
  for (const [n, [words, x, y]] of were.entries()) {
    expect(Math.abs(seen[n]![1] - x), `${words}: across`).toBeLessThan(1)
    expect(Math.abs(seen[n]![2] - y), `${words}: down`).toBeLessThan(1)
  }
}

async function named(rows: Locator, names: string[]) {
  await expect(rows).toHaveCount(names.length)
  for (const [n, name] of names.entries()) await expect(rows.nth(n)).toHaveAccessibleName(name)
}

test('a page opens to edit, formatted as it reads: what is typed reaches others as it is typed, and is saved after a pause', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const ilse = await join(o, playwright, baseURL!, { name: 'Ilse Inkwell', email: 'ilse.inkwell@example.com' })
  const pad = await made(o, { title: 'Ink pad', content: '# Ink pad\n\nFirst line.' })
  const maya = await opened(browser, OWNER.email)
  const other = await opened(browser, ilse.email)

  // Both can edit it and nobody is: each gets the page to edit, formatted as it reads, and Edit
  // picked.
  for (const { page } of [maya, other]) {
    await page.goto(`/w/acme/d/${pad.id}`)
    await expect(heading(page)).toHaveAccessibleName('Ink pad')
    await expect(titleField(page)).toHaveValue('Ink pad')
    await expect(blocks(page)).toHaveText(['Ink pad', 'First line.'])
    expect(await kinds(page)).toEqual(['H1', 'P'])
    await expect(page.getByRole('main').getByText('First line.'), 'the text shows once').toHaveCount(1)
    await expect(saveState(page)).toHaveText('v1')
    await expect(tabs(page).getByRole('button', { name: 'Edit' })).toHaveAttribute('aria-pressed', 'true')
    await expect(banner(page), 'nobody holds it until they type').toHaveCount(0)
  }

  // Maya types: the page is Maya's while typing, and Markdown is formatted as it is typed.
  await toEnd(maya.page)
  await maya.page.keyboard.type('\nSecond **line**.')
  await expect(banner(maya.page)).toHaveText(YOU_EDIT)
  await expect(blocks(maya.page)).toHaveText(['Ink pad', 'First line.', 'Second line.'])
  await expect(editor(maya.page).locator('strong')).toHaveText('line')
  // Ilse sees it as it is typed, and who is typing; Ilse's editor goes until Maya stops.
  await expect(text(other.page).locator('strong')).toHaveText('line', { timeout: 2000 })
  await expect(said(other.page)).toHaveText(
    /^Maya Chen is editing\. You see their changes live; you can edit when they stop \((30|29|28) s\)\.$/,
  )
  await expect(editor(other.page)).toHaveCount(0)
  await expect(tabs(other.page)).toHaveCount(0)
  // Saved after a pause: a new version, which Ilse's page shows too.
  await expect(saveState(maya.page)).toHaveText('Saved · v2')
  await expect(saveState(other.page)).toHaveText('v2')
  expect((await stored(o, pad.id)).content).toBe('# Ink pad\n\nFirst line.\n\nSecond **line**.')

  // An Arabic paragraph reads from the right, and its keys go as it reads: Backspace takes the last
  // mark alone, Right goes back a letter.
  await maya.page.keyboard.type('\nحبرٌ')
  await maya.page.keyboard.press('Backspace')
  await maya.page.keyboard.press('ArrowRight')
  await maya.page.keyboard.type('ي')
  const arabic = blocks(maya.page).last()
  await expect(arabic).toHaveText('حبير')
  await expect(arabic).toHaveAttribute('dir', 'rtl')
  expect(await arabic.evaluate((block) => getComputedStyle(block).direction)).toBe('rtl')
  await expect(blocks(maya.page).first()).toHaveCSS('direction', 'ltr')
  // Its start is on the right: Home goes there, and Right from there on to the end of the
  // paragraph above.
  await maya.page.keyboard.press('Home')
  await maya.page.keyboard.press('ArrowRight')
  await maya.page.keyboard.type('!')
  await expect(blocks(maya.page).nth(2)).toHaveText('Second line.!')
  await maya.page.keyboard.press('Backspace')
  await expect(blocks(maya.page).nth(2)).toHaveText('Second line.')
  // Undo takes back what was typed last (what is typed within half a second is one step), Redo
  // brings it back.
  await maya.page.waitForTimeout(600)
  await maya.page.keyboard.press('Control+End')
  await maya.page.keyboard.type('\nOops')
  await expect(blocks(maya.page).last()).toHaveText('Oops')
  await maya.page.keyboard.press('Control+z')
  await expect(blocks(maya.page).last()).toHaveText('حبير')
  await maya.page.keyboard.press('Control+y')
  await expect(blocks(maya.page).last()).toHaveText('Oops')
  await maya.page.keyboard.press('Control+z')
  const typed = '# Ink pad\n\nFirst line.\n\nSecond **line**.\n\nحبير'
  await expect.poll(async () => (await stored(o, pad.id)).content).toBe(typed)
  await expect(saveState(maya.page)).toHaveText(`Saved · v${(await stored(o, pad.id)).version}`)

  // View: Maya reads it, and lets it go; Ilse can edit it now, with the text as saved.
  await tabs(maya.page).getByRole('button', { name: 'View' }).click()
  await expect(tabs(maya.page).getByRole('button', { name: 'View' })).toHaveAttribute('aria-pressed', 'true')
  await expect(editor(maya.page)).toHaveCount(0)
  await expect(heading(maya.page)).toHaveText('Ink pad')
  await expect(banner(maya.page)).toHaveCount(0)
  await expect(banner(other.page)).toHaveCount(0)
  await expect(blocks(other.page)).toHaveText(['Ink pad', 'First line.', 'Second line.', 'حبير'])
  // Edit: Maya's editor again; once Ilse types, the page is Ilse's.
  await tabs(maya.page).getByRole('button', { name: 'Edit' }).click()
  await expect(blocks(maya.page)).toHaveText(['Ink pad', 'First line.', 'Second line.', 'حبير'])
  await toEnd(other.page)
  await other.page.keyboard.type('\nIlse was here.')
  await expect(said(maya.page)).toHaveText(/^Ilse Inkwell is editing\./)
  await expect(editor(maya.page)).toHaveCount(0)
  await expect(text(maya.page)).toContainText('Ilse was here.')
  // Ilse goes elsewhere straight away: what was typed is saved, and the page let go at once.
  await other.page.getByRole('link', { name: 'Home', exact: true }).click()
  await expect(banner(maya.page)).toHaveCount(0, { timeout: 5000 })
  await expect(blocks(maya.page).last()).toHaveText('Ilse was here.')
  expect((await stored(o, pad.id)).content).toBe(`${typed}\n\nIlse was here.`)
  expect(maya.problems).toEqual([])
  expect(other.problems).toEqual([])
})

test('as a page opens to edit, and as Edit and View swap, its text stays where it reads', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const tove = await join(o, playwright, baseURL!, { name: 'Tove Stillwater', email: 'tove.stillwater@example.com' })
  const shelf = await made(o, { title: 'Still shelf' })
  const content = [
    '# Still page',
    'Some **bold**, *slanted*, `coded` and [linked](https://example.com) words, for ' +
      `${personMention(tove.id, 'Tove Stillwater')} on ${docMention(shelf.id, 'Still shelf')}.`,
    '## Lists\n\n- ink\n  - nested pens\n- paper\n\n1. buy\n2. pay\n\n- [ ] post\n- [x] sent',
    '> Quoted line',
    '| Bed | Rows |\n|:--|--:|\n| north | 4 |',
    '```sh\nlet ink = 1\n```',
    '---',
    '### نص عربي\n\nنزرع النعناع مع Omar في الربيع.\n\n- [ ] سقي الأحواض',
  ].join('\n\n')
  const still = await made(o, { title: 'Still page', content })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.goto(`/w/acme/d/${still.id}`)
  await expect(editor(page)).toContainText('سقي الأحواض')
  await page.evaluate(() => document.fonts.ready)
  const editing = await places(editor(page))
  // Once, the reader drew a space after a checklist's box, and the title's field made the header
  // 2 px taller: the text moved as the page went from one to the other.
  await tabs(page).getByRole('button', { name: 'View' }).click()
  await expect(editor(page)).toHaveCount(0)
  samePlaces(await places(text(page)), editing)
  await tabs(page).getByRole('button', { name: 'Edit' }).click()
  await expect(editor(page)).toBeVisible()
  samePlaces(await places(editor(page)), editing)
  expect(problems).toEqual([])
})

test('Markdown typed is formatted as it is typed, Backspace at a block’s start makes it text again, and pasted or copied text is Markdown', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const sketch = await made(o, { title: 'Shortcut sketch' })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: baseURL! })
  await page.goto(`/w/acme/d/${sketch.id}`)
  await editor(page).click()

  // Each block's Markdown, typed at its start, makes the block; Return goes on with a list, and
  // leaves it (or a quote) from an empty item; Shift-Return leaves code.
  await page.keyboard.type('## Plan\nSome **bold**, *slanted* and `coded` words.\n')
  await page.keyboard.type('- ink\npens\n\n1. buy\npay\n\n[ ] post\n\n> Quoted\n\n```\nlet ink = 1')
  await page.keyboard.press('Shift+Enter')
  await page.keyboard.type('---The end.')
  await expect(blocks(page)).toHaveCount(9)
  expect(await kinds(page)).toEqual(['H2', 'P', 'UL', 'OL', 'UL', 'BLOCKQUOTE', 'PRE', 'HR', 'P'])
  const words = blocks(page).nth(1)
  await expect(words).toHaveText('Some bold, slanted and coded words.')
  const marked = { strong: 'bold', em: 'slanted', code: 'coded' }
  for (const [tag, word] of Object.entries(marked)) await expect(words.locator(tag)).toHaveText(word)
  await expect(blocks(page).nth(2).getByRole('listitem')).toHaveText(['ink', 'pens'])
  await expect(blocks(page).nth(3).getByRole('listitem')).toHaveText(['buy', 'pay'])
  // A checklist's item, with its box as the formatted page draws it, a box to tick here.
  const post = blocks(page).nth(4).getByRole('listitem')
  await expect(post).toHaveText('☐post')
  await expect(post).toHaveAttribute('data-checked', 'false')
  await expect(post.getByRole('checkbox', { name: 'Done' })).not.toBeChecked()
  await expect(blocks(page).nth(6)).toHaveText('let ink = 1')
  const written =
    '## Plan\n\nSome **bold**, *slanted* and `coded` words.\n\n- ink\n- pens\n\n1. buy\n2. pay\n\n- [ ] post\n\n' +
    '> Quoted\n\n```\nlet ink = 1\n```\n\n---\n\nThe end.'
  await expect.poll(async () => (await stored(o, sketch.id)).content).toBe(written)

  // Backspace at a block's start makes it text again; Undo takes that back.
  await page.keyboard.press('Control+Home')
  await page.keyboard.press('Backspace')
  expect(await kinds(page)).toEqual(['P', 'P', 'UL', 'OL', 'UL', 'BLOCKQUOTE', 'PRE', 'HR', 'P'])
  await expect(blocks(page).first()).toHaveText('Plan')
  await page.keyboard.press('Control+z')
  await expect(editor(page).locator(':scope > h2')).toHaveText('Plan')
  // Markdown typed at a heading's start makes it that heading.
  await page.keyboard.type('# ')
  await expect(editor(page).locator(':scope > h1')).toHaveText('Plan')
  await page.keyboard.press('Control+z')
  await expect(editor(page).locator(':scope > h2')).toHaveText('Plan')
  // Backspace right after Markdown typed takes the formatting back, leaving what was typed.
  await page.keyboard.press('Control+End')
  await page.keyboard.type('\n> ')
  await expect(blocks(page).last()).toHaveJSProperty('tagName', 'BLOCKQUOTE')
  await page.keyboard.press('Backspace')
  await expect(blocks(page).last()).toHaveJSProperty('tagName', 'P')
  await expect(blocks(page).last()).toHaveText('>')
  for (let i = 0; i < 3; i++) await page.keyboard.press('Backspace')
  await expect(blocks(page).last()).toHaveText('The end.')

  // Pasted Markdown is read as Markdown.
  const home = `${baseURL}/w/acme`
  const markdown = `Pasted **ink**, [home](${home})\n\n- one\n- two\n`
  await page.evaluate((text) => navigator.clipboard.writeText(text), markdown)
  await page.keyboard.press('Enter')
  await page.keyboard.press('Control+v')
  await expect(blocks(page)).toHaveCount(11)
  await expect(blocks(page).nth(9)).toHaveText('Pasted ink, home')
  await expect(blocks(page).nth(9).locator('strong')).toHaveText('ink')
  await expect(blocks(page).nth(10).getByRole('listitem')).toHaveText(['one', 'two'])
  const pasted = `${written}\n\nPasted **ink**, [home](${home})\n\n- one\n- two`
  await expect.poll(async () => (await stored(o, sketch.id)).content).toBe(pasted)
  // A link in the text is text to edit: a click puts the caret there, and the page stays (a link to
  // a place in the app would open it).
  await blocks(page).nth(9).getByRole('link', { name: 'home' }).click()
  await expect(editor(page)).toBeFocused()
  await expect(page).toHaveURL(`/w/acme/d/${sketch.id}`)
  // And what is copied is Markdown: all of it, or a part of a paragraph.
  await page.keyboard.press('Control+a')
  await page.keyboard.press('Control+c')
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(pasted)
  await words.getByText('bold').click()
  await page.keyboard.press('End')
  await page.keyboard.press('Shift+Home')
  await page.keyboard.press('Control+c')
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('Some **bold**, *slanted* and `coded` words.')
  expect(problems).toEqual([])
})

test('the title is a field while editing: Return saves it and goes on to the text, an empty one goes back, a long one is refused', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const quill = await made(o, { title: 'Quill page' })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.goto(`/w/acme/d/${quill.id}`)
  const field = titleField(page)
  await expect(field).toHaveValue('Quill page')
  // An empty page is an empty editor that says what to write; View says it is empty.
  await expect(editor(page)).toBeVisible()
  const hint = 'Write here. Markdown works as you type; @ mentions people, work items and pages.'
  await expect(editor(page)).toHaveAttribute('aria-placeholder', hint)
  await expect(blocks(page)).toHaveCount(1)
  expect(await blocks(page).evaluate((block) => getComputedStyle(block, '::before').content)).toBe(`"${hint}"`)
  await expect(page.getByRole('main').getByText('This page is empty.')).toHaveCount(0)

  // Return saves it, and goes on to the text.
  await field.fill('Quill page renamed')
  await field.press('Enter')
  await expect(editor(page)).toBeFocused()
  await expect.poll(async () => (await stored(o, quill.id)).title).toBe('Quill page renamed')
  await expect(page).toHaveTitle('Quill page renamed · Acme')
  await expect(heading(page)).toHaveAccessibleName('Quill page renamed')
  await expect(sidebarDocs(page).getByRole('link', { name: 'Quill page renamed', exact: true })).toBeVisible()
  // Leaving it empty goes back to the title, and sends nothing.
  await field.fill('  ')
  await editor(page).click()
  await expect(field).toHaveValue('Quill page renamed')
  // Too long: refused, saying why.
  await field.fill('q'.repeat(201))
  await field.press('Enter')
  await expect(toast(page, 'A page title has at most 200 characters.')).toBeVisible()
  await expect(field, 'kept to be put right').toBeFocused()
  expect((await stored(o, quill.id)).version).toBe(1)
  expect((await stored(o, quill.id)).title).toBe('Quill page renamed')
  await field.fill('Quill page renamed')
  await field.press('Enter')
  // A rename from elsewhere shows in the field.
  await call(o, 'PATCH', `/docs/${quill.id}`, { title: 'Quill page, by hand' })
  await expect(field).toHaveValue('Quill page, by hand')

  // View: the title is a heading again, and an empty page says so.
  await tabs(page).getByRole('button', { name: 'View' }).click()
  await expect(titleField(page)).toHaveCount(0)
  await expect(heading(page)).toHaveText('Quill page, by hand')
  await expect(page.getByRole('main').getByText('This page is empty.')).toBeVisible()
  expect(problems).toEqual([])
})

test('@ in the editor offers people, work items and pages by the caret, and writes them as mentions', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Mention desk checks', 'MNDK')
  const rafa = await join(o, playwright, baseURL!, { name: 'Rafa Rulebook', email: 'rafa.rulebook@example.com' })
  const lamp = await task(o, p, { title: 'Desk lamp' })
  const drawer = await made(o, { title: 'Desk drawer' })
  const notes = await made(o, { title: 'Desk notes', project_id: p.id })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.goto(`/w/acme/d/${notes.id}`)
  const list = page.getByRole('listbox', { name: 'Mentions' })
  const group = (name: string) => list.getByRole('group', { name, exact: true }).getByRole('option')

  // A person, by the caret: the list is under the line being written, from where the caret is.
  await editor(page).click()
  await page.keyboard.type('Ask @rulebo')
  await named(group('People'), ['Rafa Rulebook'])
  const line = (await blocks(page).first().boundingBox())!
  const box = (await list.boundingBox())!
  expect(box.y).toBeGreaterThan(line.y + line.height - 2)
  expect(box.y).toBeLessThan(line.y + line.height + 12)
  expect(box.x).toBeGreaterThan(line.x + 20)
  await expect(editor(page)).toHaveAttribute('aria-activedescendant', /-0$/)
  await page.keyboard.press('Enter')
  await expect(list).toHaveCount(0)
  await expect(blocks(page)).toHaveText(['Ask @Rafa Rulebook'])
  await expect(editor(page).locator('.mention')).toHaveText('@Rafa Rulebook')

  // A work item and pages: the project's own page first. Down and Return pick; a click picks too,
  // and leaves the keyboard in the editor.
  await page.keyboard.type('and @desk')
  await named(group('Work items'), ['Task MNDK-1 Desk lamp'])
  await named(group('Pages'), ['Desk notes', 'Desk drawer'])
  await page.keyboard.press('Enter')
  // The work item's id stays text to edit, drawn as the formatted page's chip, its title the link.
  await expect(blocks(page)).toHaveText(['Ask @Rafa Rulebook and @MNDK-1 Desk lamp'])
  await expect(editor(page).locator('.ref')).toHaveText('@MNDK-1')
  await expect(editor(page).getByRole('link', { name: 'Task MNDK-1 Desk lamp' })).toBeVisible()
  // Renamed meanwhile, it shows its title now.
  await call(o, 'PATCH', `/tasks/${lamp.id}`, { title: 'Desk lamp, brass' })
  await expect(editor(page).getByRole('link', { name: 'Task MNDK-1 Desk lamp, brass' })).toBeVisible()
  await page.keyboard.type('in @drawer')
  await named(group('Pages'), ['Desk drawer'])
  await group('Pages').first().click()
  await expect(editor(page)).toBeFocused()
  await expect(blocks(page)).toHaveText(['Ask @Rafa Rulebook and @MNDK-1 Desk lamp, brass in Desk drawer'])
  await expect(editor(page).locator('.mention.obj', { hasText: 'Desk drawer' })).toBeVisible()
  // Escape closes the list and nothing else.
  await page.keyboard.type('@')
  await expect(list).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(list).toHaveCount(0)
  await expect(editor(page)).toBeFocused()
  await expect(page).toHaveURL(`/w/acme/d/${notes.id}`)
  // So does moving the caret off what `@` started, or leaving the editor.
  await page.keyboard.press('Backspace')
  await page.keyboard.type('@')
  await expect(list).toBeVisible()
  await page.keyboard.press('ArrowLeft')
  await expect(list).toHaveCount(0)
  await page.keyboard.press('ArrowRight')
  await page.keyboard.type('d')
  await expect(list).toBeVisible()
  await page.keyboard.press('Backspace')
  await titleField(page).click()
  await expect(list).toHaveCount(0)
  await toEnd(page)
  await page.keyboard.press('Backspace')

  // Stored with what each mention stands for.
  const mentions = `Ask ${personMention(rafa.id, 'Rafa Rulebook')} and @MNDK-1 in ${docMention(drawer.id, 'Desk drawer')}`
  await expect.poll(async () => (await stored(o, notes.id)).content).toBe(mentions)
  expect(problems).toEqual([])
})

test('an edit lease runs out 30 s after the last key, and a save that crossed someone else’s asks what to keep', async ({
  browser,
  playwright,
  baseURL,
}) => {
  test.slow()
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Ledger checks', 'LDCK')
  const odo = await join(o, playwright, baseURL!, { name: 'Odo Ironpen', email: 'odo.ironpen@example.com' })
  const lev = await join(o, playwright, baseURL!, {
    name: 'Lev Lookonly',
    email: 'lev.lookonly@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const bram = await join(o, playwright, baseURL!, { name: 'Bram Elsewhere', email: 'bram.elsewhere@example.com' })
  const ledger = await made(o, { title: 'Crossed ledger', project_id: p.id, content: 'Ledger start.' })
  const maya = await opened(browser, OWNER.email, [401, 409])
  const other = await opened(browser, odo.email)
  const viewer = await opened(browser, lev.email)
  // Bram could edit it too, but is on the project's Docs tab.
  const away = await opened(browser, bram.email)
  await away.page.goto('/w/acme/p/LDCK/docs')
  const awayEditing = away.page.getByRole('main').locator('.who')
  for (const { page } of [maya, other, viewer]) await page.goto(`/w/acme/d/${ledger.id}`)
  await expect(banner(viewer.page)).toHaveText('View only: you can view this project.')

  // Maya types; the save is held on its way.
  const saves = await heldSaves(maya.page, ledger.id)
  saves.hold()
  await toEnd(maya.page)
  await maya.page.keyboard.type(' Maya adds.')
  await expect.poll(saves.seen).toBe(1)
  await expect(saveState(maya.page)).toHaveText('Saving…')
  await expect(said(other.page)).toHaveText(/^Maya Chen is editing\./)
  await expect(said(viewer.page)).toHaveText('Maya Chen is editing. You see their changes live.')
  await expect(awayEditing).toHaveText('Maya Chen is editing')

  // Nothing more is typed for 30 s: the page is let go, and those who can edit it are told.
  const mine = 'You stopped typing for 30 s, so your edit lease was released.'
  await expect(toast(maya.page, mine)).toBeVisible({ timeout: 40_000 })
  await expect(toast(other.page, 'The edit lease expired. You can edit this page now.')).toBeVisible()
  await expect(banner(viewer.page)).toHaveText('View only: you can view this project.')
  await expect(viewer.page.locator('#toasts').getByRole('button'), 'a viewer is told nothing').toHaveCount(0)
  await expect(awayEditing).toHaveCount(0)
  await expect(away.page.locator('#toasts').getByRole('button'), 'nor someone elsewhere').toHaveCount(0)

  // Odo edits it meanwhile, and saves, then lets it go.
  await toEnd(other.page)
  await other.page.keyboard.type(' Odo adds.')
  await expect(saveState(other.page)).toHaveText('Saved · v2')
  await expect(said(maya.page)).toHaveText(/^Odo Ironpen is editing\./)
  await expect(editor(maya.page), 'not while Odo edits, though what Maya typed is still on its way').toHaveCount(0)
  await tabs(other.page).getByRole('button', { name: 'View' }).click()
  await expect(banner(maya.page)).toHaveCount(0)

  // Maya's save arrives after Odo's: both texts are shown, and Maya picks.
  saves.letGo()
  const dialog = maya.page.getByRole('dialog', { name: 'Your save conflicted' })
  await expect(dialog).toBeVisible()
  await expect(dialog).toContainText('Saved by Odo Ironpen (current)')
  await expect(dialog.locator('.box')).toHaveText(['Ledger start. Odo adds.', 'Ledger start. Maya adds.'])
  await dialog.getByRole('button', { name: 'Keep both, mine below theirs' }).click()
  await expect(dialog).toHaveCount(0)
  const both = 'Ledger start. Odo adds.\n\nLedger start. Maya adds.'
  await expect(saveState(maya.page)).toHaveText('Saved · v3')
  await expect(blocks(maya.page)).toHaveText(['Ledger start. Odo adds.', 'Ledger start. Maya adds.'])
  expect((await stored(o, ledger.id)).content).toBe(both)
  const [last] = await call<RevisionRecord[]>(o, 'GET', `/docs/${ledger.id}/revisions`)
  expect(last!.content).toBe(both)
  for (const { page } of [other, viewer]) await expect(text(page)).toContainText('Ledger start. Maya adds.')

  // Crossed again, by a save of Maya's own from elsewhere: Keep theirs drops this text.
  const crossed = async (typed: string, theirs: string, base: number) => {
    const before = saves.seen()
    saves.hold()
    await toEnd(maya.page)
    await maya.page.keyboard.type(typed)
    await expect.poll(saves.seen).toBe(before + 1)
    await call(o, 'PUT', `/docs/${ledger.id}/content`, { base_version: base, content: theirs })
    saves.letGo()
    await expect(dialog).toContainText('Saved by Maya Chen (current)')
  }
  await crossed(' Again.', 'Theirs again.', 3)
  await dialog.getByRole('button', { name: 'Keep theirs' }).click()
  await expect(blocks(maya.page)).toHaveText(['Theirs again.'])
  await expect(saveState(maya.page)).toHaveText('v4')
  expect((await stored(o, ledger.id)).content).toBe('Theirs again.')
  // Closing the dialog without a pick keeps both.
  await crossed(' Third.', 'Theirs third.', 4)
  await maya.page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect.poll(async () => (await stored(o, ledger.id)).content).toBe('Theirs third.\n\nTheirs again. Third.')
  await expect(blocks(maya.page)).toHaveText(['Theirs third.', 'Theirs again. Third.'])
  for (const { problems } of [maya, other, viewer, away]) expect(problems).toEqual([])
})

test('a change that can’t be saved is kept to copy, and keeps the person signed in until they have it', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const sol = await join(o, playwright, baseURL!, { name: 'Sol Signoff', email: 'sol.signoff@example.com' })
  const shelved = await made(o, { title: 'Shelved draft', content: 'Draft start.' })
  const { page, problems } = await opened(browser, sol.email, [401, 403])
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: baseURL! })
  await page.goto(`/w/acme/d/${shelved.id}`)
  const saves = await heldSaves(page, shelved.id)
  saves.hold()
  await toEnd(page)
  await page.keyboard.type(' Gone soon.')
  await expect.poll(saves.seen).toBe(1)

  // Sol signs out while it is on its way, and the page is archived before it lands: it can't be
  // saved, so Sol stays signed in, with the text to copy.
  await page.getByRole('button', { name: 'Sign out', exact: true }).click()
  await call(o, 'POST', `/docs/${shelved.id}/archive`)
  await expect(banner(page)).toHaveText('This page is archived, so it is read-only.')
  saves.letGo()
  const dialog = page.getByRole('dialog', { name: "Your change wasn't saved" })
  await expect(dialog).toBeVisible()
  await expect(dialog).toContainText('This page is archived. Restore it to change it.')
  await expect(dialog.locator('.box')).toHaveText('Draft start. Gone soon.')
  await expect(page.locator('#toasts')).toContainText("Your change wasn't saved: copy your text before you sign out.")
  await expect(page.getByRole('heading', { name: 'Sign in' })).toHaveCount(0)
  // Closing the tab asks first too, while the text is only in the dialog.
  const asked: string[] = []
  page.on('dialog', async (question) => {
    asked.push(question.type())
    await question.dismiss()
  })
  await page.close({ runBeforeUnload: true })
  await expect.poll(() => asked).toEqual(['beforeunload'])
  expect(page.isClosed()).toBe(false)
  await dialog.getByRole('button', { name: 'Copy my text' }).click()
  await expect(toast(page, 'Copied.')).toBeVisible()
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('Draft start. Gone soon.')
  await dialog.getByRole('button', { name: 'Done' }).click()
  await expect(dialog).toHaveCount(0)
  expect((await stored(o, shelved.id)).content).toBe('Draft start.')

  // With nothing left to lose, signing out goes.
  await page.getByRole('button', { name: 'Sign out', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect(problems).toEqual([])
})

test('offline, the editor can’t be typed in, and what waits to be saved is saved once back', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const jot = await made(o, { title: 'Offline jottings', content: 'Jot one.' })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.goto(`/w/acme/d/${jot.id}`)
  const saves = await heldSaves(page, jot.id)
  saves.hold()
  await toEnd(page)
  await page.keyboard.type(' Jot two.')
  await expect.poll(saves.seen).toBe(1)

  // The connection drops while the save is on its way: it waits, and nothing more can be typed.
  await page.context().setOffline(true)
  saves.letGo()
  await expect(saveState(page)).toHaveText('Not saved yet: saves when back online')
  await expect(editor(page)).toHaveAttribute('aria-readonly', 'true')
  await expect(titleField(page)).toHaveAttribute('readonly', '')
  await page.keyboard.type(' Lost?')
  await page.keyboard.press('Enter')
  await expect(blocks(page)).toHaveText(['Jot one. Jot two.'])
  await expect(editor(page), 'the keyboard stays in the editor, as in a read-only field').toBeFocused()

  // Back: it is saved, and the editor takes typing again.
  await page.context().setOffline(false)
  await expect(saveState(page)).toHaveText('Saved · v2', { timeout: 15_000 })
  await expect(editor(page)).not.toHaveAttribute('aria-readonly')
  expect((await stored(o, jot.id)).content).toBe('Jot one. Jot two.')
  await toEnd(page)
  await page.keyboard.type(' Jot three.')
  await expect(saveState(page)).toHaveText('Saved · v3')
  expect((await stored(o, jot.id)).content).toBe('Jot one. Jot two. Jot three.')
  expect(problems).toEqual([])
})

test('signing out or closing the tab right after typing saves what was typed first', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const tess = await join(o, playwright, baseURL!, { name: 'Tess Tabclose', email: 'tess.tabclose@example.com' })
  const parting = await made(o, { title: 'Parting words', content: 'Parting.' })
  const closing = await made(o, { title: 'Closing words', content: 'Closing.' })
  const away = await made(o, { title: 'Away words', content: 'Away.' })

  // Signing out: the text is saved, then the person is signed out.
  const first = await opened(browser, tess.email)
  await first.page.goto(`/w/acme/d/${parting.id}`)
  await toEnd(first.page)
  await first.page.keyboard.type(' Bye.')
  await first.page.getByRole('button', { name: 'Sign out', exact: true }).click()
  await expect(first.page.getByRole('heading', { name: 'Sign in' })).toBeVisible()
  expect((await stored(o, parting.id)).content).toBe('Parting. Bye.')
  expect(first.problems).toEqual([])

  // Closing the tab: the browser asks first; closed anyway, the text is still saved.
  const second = await opened(browser, tess.email)
  await second.page.goto(`/w/acme/d/${closing.id}`)
  await toEnd(second.page)
  const asked: string[] = []
  second.page.on('dialog', async (dialog) => {
    asked.push(dialog.type())
    await dialog.accept()
  })
  await second.page.keyboard.type(' Later.')
  await second.page.close({ runBeforeUnload: true })
  await expect.poll(() => asked).toEqual(['beforeunload'])
  await expect.poll(async () => (await stored(o, closing.id)).content).toBe('Closing. Later.')
  expect(second.problems).toEqual([])

  // Offline: signing out waits for the connection; once back, the text is saved, then the person is
  // signed out.
  const third = await opened(browser, tess.email)
  await third.page.goto(`/w/acme/d/${away.id}`)
  const saves = await heldSaves(third.page, away.id)
  saves.hold()
  await toEnd(third.page)
  await third.page.keyboard.type(' Offline.')
  await expect.poll(saves.seen).toBe(1)
  // The save on its way when the connection goes doesn't arrive: the text waits for it.
  await third.page.context().setOffline(true)
  saves.letGo()
  await third.page.getByRole('button', { name: 'Sign out', exact: true }).click()
  const waiting = third.page.getByRole('dialog', { name: 'Waiting for the connection' })
  await expect(waiting).toContainText("You're offline, so your last changes haven't reached the server")
  expect((await stored(o, away.id)).content).toBe('Away.')
  await third.page.context().setOffline(false)
  await expect(third.page.getByRole('heading', { name: 'Sign in' })).toBeVisible({ timeout: 15_000 })
  expect((await stored(o, away.id)).content).toBe('Away. Offline.')
  expect(third.problems).toEqual([])
})
