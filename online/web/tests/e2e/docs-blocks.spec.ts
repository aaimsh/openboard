// A page's blocks in the browser, as in Notion (W7.3): `/` offers the kinds of block the words typed
// after it find, in English or Arabic, and turns the line into the one picked; the handle beside
// each block adds a block after it, drags it to another place, and opens its menu (turn into,
// duplicate, move, delete), as Cmd-/ does; a checklist's box ticks with a click; the bar over chosen
// text marks it bold, italic, struck through or code, and links it, as Cmd-K does while text is
// chosen. By mouse and by keyboard; what each makes is checked in the page as stored.
import { expect, test, type Browser, type Locator, type Page } from './fixtures.ts'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { connection, signIn } from './team.ts'
import { watch } from './watch.ts'

/** A browser of the person's own, live on Home, with what its page reports that it shouldn't. */
async function opened(browser: Browser, email: string) {
  const page = await (await browser.newContext()).newPage()
  const problems = await watch(page)
  await page.goto('/')
  await signIn(page, email)
  await expect(connection(page)).toContainText('Connected')
  return { page, problems }
}

async function made(o: Owner, body: { title: string; content?: string }): Promise<DocRecord> {
  return call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, body)
}

const stored = async (o: Owner, doc: string) => (await call<DocRecord>(o, 'GET', `/docs/${doc}`)).content

const editor = (page: Page) => page.getByRole('textbox', { name: 'Page text' })
/** The page's blocks, as its editor shows them. */
const blocks = (page: Page) => editor(page).locator(':scope > *')
/** What each block is (`H1`, `P`, `UL`…). */
const kinds = (page: Page) => blocks(page).evaluateAll((all) => all.map((block) => block.tagName))
const kindList = (page: Page) => page.getByRole('listbox', { name: 'Blocks' })
const options = (page: Page) => kindList(page).getByRole('option')
const mentions = (page: Page) => page.getByRole('listbox', { name: 'Mentions' })
const handle = (page: Page) => page.locator('.handle')
const add = (page: Page) => handle(page).getByRole('button', { name: 'Add a block' })
const grip = (page: Page) => handle(page).getByRole('button', { name: 'Block menu' })
const menu = (page: Page) => page.getByRole('menu', { name: 'Block' })
const kindItem = (page: Page, name: string) => menu(page).getByRole('menuitemradio', { name, exact: true })
const action = (page: Page, name: string) => menu(page).getByRole('menuitem', { name: new RegExp(`^${name}`) })
const bar = (page: Page) => page.getByRole('toolbar', { name: 'Format' })
const button = (page: Page, name: string) => bar(page).getByRole('button', { name, exact: true })

/** `part` drawn on the bar, all of it: once a style of the app's for another `.bar` squeezed the bar to
 * 6 px, its buttons spilling out under it, white on white, though still there to click. */
async function onTheBar(part: Locator) {
  // Both at once: the bar moves when its size changes (over the text or under it).
  const [at, on] = await part.evaluate((element) =>
    [element, element.closest('[role="toolbar"]')!].map((e) => e.getBoundingClientRect().toJSON() as DOMRect),
  )
  expect(at.x, 'from its start').toBeGreaterThanOrEqual(on.x)
  expect(at.y, 'from its top').toBeGreaterThanOrEqual(on.y)
  expect(at.x + at.width, 'to its end').toBeLessThanOrEqual(on.x + on.width)
  expect(at.y + at.height, 'to its bottom').toBeLessThanOrEqual(on.y + on.height)
}

async function named(rows: Locator, names: string[]) {
  await expect(rows).toHaveCount(names.length)
  for (const [n, name] of names.entries()) await expect(rows.nth(n)).toHaveAccessibleName(name)
}

/** The mouse over block `n`, so its handle shows beside it. */
async function over(page: Page, n: number) {
  await blocks(page)
    .nth(n)
    .hover({ position: { x: 4, y: 4 } })
  await expect(handle(page)).toHaveClass(/\bshow\b/)
}

/** Chooses `text` in block `n` with the mouse, from its start to its end. */
async function choose(page: Page, n: number, text: string) {
  await blocks(page)
    .nth(n)
    .evaluate((block, text) => {
      const walker = document.createTreeWalker(block, NodeFilter.SHOW_TEXT)
      for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
        const at = node.textContent!.indexOf(text)
        if (at < 0) continue
        const range = document.createRange()
        range.setStart(node, at)
        range.setEnd(node, at + text.length)
        getSelection()!.removeAllRanges()
        getSelection()!.addRange(range)
        return
      }
      throw new Error(`No ${text}`)
    }, text)
}

test('/ offers the kinds of block the words after it find, in English or Arabic, and turns the line into the one picked', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const shelf = await made(o, { title: 'Slash shelf' })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.goto(`/w/acme/d/${shelf.id}`)
  await editor(page).click()

  // At a line's start, every kind, the first chosen, under the line by the caret.
  await page.keyboard.type('/')
  await named(options(page), [
    'Text',
    'Heading 1',
    'Heading 2',
    'Heading 3',
    'Bulleted list',
    'Numbered list',
    'Checklist',
    'Quote',
    'Code',
    'Table',
    'Divider',
    'Mention',
    'Image or file',
  ])
  await expect(editor(page)).toHaveAttribute('aria-activedescendant', /-blocks-0$/)
  const line = (await blocks(page).first().boundingBox())!
  const list = (await kindList(page).boundingBox())!
  expect(list.y).toBeGreaterThan(line.y + line.height - 2)
  expect(list.y).toBeLessThan(line.y + line.height + 12)
  // Up from the first goes round to the last, which the list scrolls into its sight; and back.
  await expect(options(page).last()).not.toBeInViewport()
  await page.keyboard.press('ArrowUp')
  await expect(options(page).last()).toHaveAttribute('aria-selected', 'true')
  await expect(options(page).last()).toBeInViewport({ ratio: 1 })
  await page.keyboard.press('ArrowDown')
  await expect(options(page).first()).toBeInViewport({ ratio: 1 })
  // The words after it find kinds by their names' words; Down chooses, Return picks.
  await page.keyboard.type('head')
  await named(options(page), ['Heading 1', 'Heading 2', 'Heading 3'])
  await page.keyboard.press('ArrowDown')
  await expect(options(page).nth(1)).toHaveAttribute('aria-selected', 'true')
  await expect(editor(page)).toHaveAttribute('aria-activedescendant', /-blocks-1$/)
  await page.keyboard.press('Enter')
  await expect(kindList(page)).toHaveCount(0)
  await expect(editor(page)).not.toHaveAttribute('aria-activedescendant')
  await page.keyboard.type('Plan')
  expect(await kinds(page)).toEqual(['H2'])

  // After words, the line keeps them; Tab picks too.
  await page.keyboard.press('Enter')
  await page.keyboard.type('Buy ink /quo')
  await named(options(page), ['Quote'])
  await page.keyboard.press('Tab')
  expect(await kinds(page)).toEqual(['H2', 'BLOCKQUOTE'])
  await expect(blocks(page).nth(1)).toHaveText('Buy ink')

  // In Arabic: a word finds all three lists, the next only the numbered one.
  await page.keyboard.press('Enter')
  await page.keyboard.press('Enter')
  await page.keyboard.type('/قائمة')
  await named(options(page), ['Bulleted list', 'Numbered list', 'Checklist'])
  await page.keyboard.type(' مرقمة')
  await named(options(page), ['Numbered list'])
  await page.keyboard.press('Enter')
  await page.keyboard.type('حبر')
  expect(await kinds(page)).toEqual(['H2', 'BLOCKQUOTE', 'OL'])
  await expect(blocks(page).nth(2).getByRole('listitem')).toHaveText('حبر')
  await expect(blocks(page).nth(2).getByRole('listitem')).toHaveAttribute('dir', 'rtl')

  // Escape closes it, and it stays closed for that `/`; words no kind has offer nothing.
  await page.keyboard.press('Enter')
  await page.keyboard.press('Enter')
  await page.keyboard.type('/co')
  await named(options(page), ['Code'])
  await page.keyboard.press('Escape')
  await expect(kindList(page)).toHaveCount(0)
  await expect(page).toHaveURL(`/w/acme/d/${shelf.id}`)
  await page.keyboard.type('d')
  await expect(kindList(page)).toHaveCount(0)
  for (let n = 0; n < 4; n++) await page.keyboard.press('Backspace')
  await page.keyboard.type('/zz')
  await expect(kindList(page)).toHaveCount(0)
  for (let n = 0; n < 3; n++) await page.keyboard.press('Backspace')
  // Inside a word, `/` is a letter.
  await page.keyboard.type('and/or')
  await expect(kindList(page)).toHaveCount(0)
  for (let n = 0; n < 6; n++) await page.keyboard.press('Backspace')

  // A click picks, and leaves the keyboard in the text: a divider, with a line after it.
  await page.keyboard.type('/div')
  await named(options(page), ['Divider'])
  await options(page).first().click()
  await expect(editor(page)).toBeFocused()
  await page.keyboard.type('The end.')
  expect(await kinds(page)).toEqual(['H2', 'BLOCKQUOTE', 'OL', 'HR', 'P'])

  // Mention writes `@`, which offers people, work items and pages.
  await page.keyboard.type(' /mention')
  await page.keyboard.press('Enter')
  await expect(mentions(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(mentions(page)).toHaveCount(0)
  await page.keyboard.press('Backspace')

  await expect.poll(() => stored(o, shelf.id)).toBe('## Plan\n\n> Buy ink\n\n1. حبر\n\n---\n\nThe end.')
  await expect(page.getByRole('main').locator('.head .save')).toHaveText(/^Saved · v/)

  // Not in a table's cell, nor in code: their lines can't become another kind of block.
  const pit = await made(o, { title: 'Slash table', content: '| Pit |\n|---|\n| gravel |\n\n```\nls\n```' })
  await page.goto(`/w/acme/d/${pit.id}`)
  await editor(page).getByRole('cell', { name: 'gravel' }).click()
  await page.keyboard.press('End')
  await page.keyboard.type(' /quo')
  await expect(editor(page).getByRole('cell', { name: 'gravel /quo' })).toBeVisible()
  await expect(kindList(page)).toHaveCount(0)
  await editor(page).locator('pre').click()
  await page.keyboard.press('End')
  await page.keyboard.type(' /quo')
  await expect(editor(page).locator('pre')).toHaveText('ls /quo')
  await expect(kindList(page)).toHaveCount(0)
  expect(problems).toEqual([])
})

test('the handle beside each block adds a block, drags it elsewhere, and opens its menu; a box ticks with a click', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const garden = await made(o, {
    title: 'Grip garden',
    content: '# Plan\n\nFirst\n\nSecond\n\n- [ ] seeds\n- [ ] water\n\nنص عربي في الحديقة',
  })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.goto(`/w/acme/d/${garden.id}`)
  await expect(blocks(page)).toHaveCount(5)

  // The mouse over a block shows its handle, beside its first line, before it.
  await over(page, 1)
  const first = (await blocks(page).nth(1).boundingBox())!
  const gripBox = (await grip(page).boundingBox())!
  expect(gripBox.x + gripBox.width).toBeLessThanOrEqual(first.x + 1)
  expect(Math.abs(gripBox.y + gripBox.height / 2 - (first.y + first.height / 2))).toBeLessThan(4)
  // Beside an Arabic block, after it, on its right.
  await over(page, 4)
  const arabic = (await blocks(page).nth(4).boundingBox())!
  expect((await grip(page).boundingBox())!.x).toBeGreaterThanOrEqual(arabic.x + arabic.width - 1)
  // Beside a list's item, at the list's edge.
  await blocks(page).nth(3).getByRole('listitem').nth(1).hover()
  await expect(handle(page)).toHaveClass(/\bshow\b/)
  const water = (await blocks(page).nth(3).getByRole('listitem').nth(1).boundingBox())!
  const itemGrip = (await grip(page).boundingBox())!
  expect(Math.abs(itemGrip.y + itemGrip.height / 2 - (water.y + water.height / 2))).toBeLessThan(4)
  expect(itemGrip.x + itemGrip.width).toBeLessThan(water.x)

  // + adds a line after the block, with `/` typed: what it becomes, picked by the keyboard.
  await over(page, 1)
  await add(page).click()
  await expect(kindList(page)).toBeVisible()
  await expect(editor(page)).toBeFocused()
  await page.keyboard.type('bul')
  await page.keyboard.press('Enter')
  await page.keyboard.type('stones')
  expect(await kinds(page)).toEqual(['H1', 'P', 'UL', 'P', 'UL', 'P'])
  // Typing hides the handle until the mouse moves; so does a key that only moves the caret.
  await expect(handle(page)).not.toHaveClass(/\bshow\b/)
  await over(page, 1)
  await page.keyboard.press('ArrowLeft')
  await expect(handle(page)).not.toHaveClass(/\bshow\b/)

  // The grip opens the block's menu under it: the kind it is checked, the keyboard on its first
  // item; the block shows as chosen while it is open.
  await over(page, 3)
  await grip(page).click()
  await expect(menu(page)).toBeVisible()
  const gripAt = (await grip(page).boundingBox())!
  const menuAt = (await menu(page).boundingBox())!
  expect(menuAt.y).toBeGreaterThanOrEqual(gripAt.y + gripAt.height)
  expect(menuAt.y).toBeLessThan(gripAt.y + gripAt.height + 12)
  expect(Math.abs(menuAt.x - gripAt.x)).toBeLessThan(2)
  await expect(kindItem(page, 'Text')).toBeFocused()
  await expect(kindItem(page, 'Text')).toHaveAttribute('aria-checked', 'true')
  await expect(kindItem(page, 'Heading 3')).toHaveAttribute('aria-checked', 'false')
  await expect(blocks(page).nth(3)).toHaveClass(/\bpicked\b/)
  await expect(action(page, 'Move up')).not.toHaveAttribute('aria-disabled')
  // Turned into a heading, the keyboard back in its text, at its end.
  await kindItem(page, 'Heading 3').click()
  await expect(menu(page)).toHaveCount(0)
  await expect(editor(page)).toBeFocused()
  await expect(blocks(page).nth(3)).not.toHaveClass(/\bpicked\b/)
  await page.keyboard.type('!')
  expect(await kinds(page)).toEqual(['H1', 'P', 'UL', 'H3', 'UL', 'P'])
  await expect(blocks(page).nth(3)).toHaveText('Second!')

  // Cmd-/ opens the menu of the block the caret is in; its keys go round it; Move up moves it.
  await page.keyboard.press('Control+/')
  await expect(menu(page)).toBeVisible()
  await expect(kindItem(page, 'Heading 3')).toHaveAttribute('aria-checked', 'true')
  await page.keyboard.press('End')
  await expect(action(page, 'Delete')).toBeFocused()
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('ArrowUp')
  await expect(action(page, 'Move up')).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(menu(page)).toHaveCount(0)
  expect(await kinds(page)).toEqual(['H1', 'P', 'H3', 'UL', 'UL', 'P'])
  // Escape closes it, the keyboard back in the text; so does a click elsewhere.
  await page.keyboard.press('Control+/')
  await expect(menu(page)).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(menu(page)).toHaveCount(0)
  await expect(editor(page)).toBeFocused()
  await over(page, 0)
  await grip(page).click()
  await expect(action(page, 'Move up'), 'the first block').toHaveAttribute('aria-disabled', 'true')
  await page.keyboard.press('End')
  await page.keyboard.press('ArrowUp')
  await page.keyboard.press('ArrowUp')
  await expect(action(page, 'Move up')).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(menu(page), 'what can’t be done does nothing').toBeVisible()
  expect(await kinds(page)).toEqual(['H1', 'P', 'H3', 'UL', 'UL', 'P'])
  await page.mouse.click(5, 5)
  await expect(menu(page)).toHaveCount(0)

  // Duplicate and Delete, on a list's item.
  await blocks(page).nth(3).getByRole('listitem').hover()
  await grip(page).click()
  await action(page, 'Duplicate').click()
  await expect(blocks(page).nth(3).getByRole('listitem')).toHaveText(['stones', 'stones'])
  await blocks(page).nth(3).getByRole('listitem').nth(1).hover()
  await grip(page).click()
  await action(page, 'Delete').click()
  await expect(blocks(page).nth(3).getByRole('listitem')).toHaveText(['stones'])

  // The grip drags a block beside another of its level, a line showing where it would go; the page
  // lets it be dropped there (a browser drops only where the page says it may). The browser here
  // tells the page where the mouse is now and then while dragging, so the test tells it once more.
  await over(page, 0)
  const last = blocks(page).last()
  const lastBox = (await last.boundingBox())!
  const dragged = (await grip(page).boundingBox())!
  await page.mouse.move(dragged.x + dragged.width / 2, dragged.y + dragged.height / 2)
  await page.mouse.down()
  await page.mouse.move(lastBox.x + 10, lastBox.y + lastBox.height - 3, { steps: 6 })
  const allowed = await last.evaluate((block) => {
    const box = block.getBoundingClientRect()
    const over = { bubbles: true, cancelable: true, clientX: box.left + 10, clientY: box.bottom - 3 }
    const e = new DragEvent('dragover', over)
    block.dispatchEvent(e)
    return e.defaultPrevented
  })
  expect(allowed).toBe(true)
  await expect(page.locator('.drop-line')).toHaveClass(/\bshow\b/)
  const lineAt = (await page.locator('.drop-line').boundingBox())!
  expect(Math.abs(lineAt.y + lineAt.height / 2 - (lastBox.y + lastBox.height))).toBeLessThan(3)
  expect(Math.abs(lineAt.x - lastBox.x)).toBeLessThan(2)
  expect(Math.abs(lineAt.width - lastBox.width)).toBeLessThan(2)
  await page.mouse.up()
  await expect.poll(() => kinds(page)).toEqual(['P', 'H3', 'UL', 'UL', 'P', 'H1'])
  await expect(blocks(page).last()).toHaveText('Plan')
  await expect(page.locator('.drop-line')).not.toHaveClass(/\bshow\b/)
  // The last block can't go down.
  await over(page, 5)
  await grip(page).click()
  await expect(action(page, 'Move down')).toHaveAttribute('aria-disabled', 'true')
  await expect(action(page, 'Move up')).not.toHaveAttribute('aria-disabled')
  await page.keyboard.press('Escape')
  await expect(menu(page)).toHaveCount(0)
  // A list's item among a list's items.
  const items = blocks(page).nth(3).getByRole('listitem')
  await items.nth(1).hover()
  await grip(page).dragTo(items.nth(0), { targetPosition: { x: 30, y: 2 } })
  await expect(blocks(page).nth(3).getByRole('listitem')).toHaveText(['☐water', '☐seeds'])

  // A checklist's box ticks with a click, the caret staying where it was.
  await editor(page).focus()
  await page.keyboard.press('Control+End')
  await blocks(page).nth(3).getByRole('checkbox', { name: 'Done' }).first().click()
  await expect(blocks(page).nth(3).getByRole('checkbox', { name: 'Done' }).first()).toBeChecked()
  await page.keyboard.type(' 🌱')
  await expect(blocks(page).last()).toHaveText('Plan 🌱')

  await expect
    .poll(() => stored(o, garden.id))
    .toBe(
      // Lists side by side, apart: their bullets differ.
      'First\n\n### Second!\n\n- stones\n\n* [x] water\n* [ ] seeds\n\nنص عربي في الحديقة\n\n# Plan 🌱',
    )
  expect(problems).toEqual([])
})

test('the bar over chosen text marks it, and links it; Cmd-K links chosen text, and searches otherwise', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const bench = await made(o, {
    title: 'Bar bench',
    content: '# Bench\n\nSome ink here, and more ink there.\n\nحبر أسود',
  })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.goto(`/w/acme/d/${bench.id}`)
  await expect(blocks(page)).toHaveCount(3)

  // Chosen with the mouse, the bar shows over the text once the button is up, nothing pressed;
  // under it where there is no room over it.
  const top = blocks(page).first()
  await top.click()
  await choose(page, 0, 'Bench')
  await expect(bar(page)).toBeVisible()
  const heading = (await top.boundingBox())!
  expect((await bar(page).boundingBox())!.y).toBeGreaterThanOrEqual(heading.y + heading.height - 1)
  const word = blocks(page).nth(1)
  await word.click()
  await expect(bar(page)).toHaveCount(0)
  // Not while the button is still down, choosing.
  const sentence = (await word.boundingBox())!
  await page.mouse.move(sentence.x + 2, sentence.y + sentence.height / 2)
  await page.mouse.down()
  await page.mouse.move(sentence.x + 90, sentence.y + sentence.height / 2, { steps: 4 })
  await expect.poll(() => page.evaluate(() => getSelection()!.toString().length)).toBeGreaterThan(4)
  await expect(bar(page)).toHaveCount(0)
  await page.mouse.up()
  await expect(bar(page)).toBeVisible()
  await choose(page, 1, 'ink here')
  await expect(bar(page)).toBeVisible()
  const text = (await word.boundingBox())!
  const barBox = (await bar(page).boundingBox())!
  expect(barBox.y + barBox.height).toBeLessThanOrEqual(text.y + 1)
  for (const name of ['Bold', 'Italic', 'Strikethrough', 'Code', 'Link']) {
    await expect(button(page, name)).toHaveAttribute('aria-pressed', 'false')
    await onTheBar(button(page, name))
  }
  await expect(button(page, 'Bold')).toHaveAttribute('title', 'Bold (Ctrl+B)')
  // A click marks it, the text still chosen; again, it goes.
  await button(page, 'Bold').click()
  await expect(word.locator('strong')).toHaveText('ink here')
  await expect(button(page, 'Bold')).toHaveAttribute('aria-pressed', 'true')
  await expect(editor(page)).toBeFocused()
  await button(page, 'Italic').click()
  await expect(word.locator('em')).toHaveText('ink here')
  await button(page, 'Bold').click()
  await expect(word.locator('strong')).toHaveCount(0)
  await button(page, 'Strikethrough').click()
  await expect(word.locator('s, del')).toHaveText('ink here')
  await button(page, 'Strikethrough').click()
  await button(page, 'Italic').click()
  await button(page, 'Code').click()
  await expect(word.locator('code')).toHaveText('ink here')
  await button(page, 'Code').click()
  await expect(word.locator('code')).toHaveCount(0)

  // Cmd-K with text chosen: the link's field, which takes a web address without its scheme.
  await page.keyboard.press('Control+k')
  const field = bar(page).getByRole('textbox', { name: 'Link address' })
  await expect(field).toBeFocused()
  await onTheBar(field)
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await field.fill('not a link')
  await field.press('Enter')
  await expect(bar(page).getByRole('alert')).toHaveText('Type a web or email address')
  // Under the field, the bar as wide as the field: what it says wraps there.
  await onTheBar(bar(page).getByRole('alert'))
  expect((await bar(page).boundingBox())!.width).toBeLessThanOrEqual((await field.boundingBox())!.width + 8)
  await expect(field).toHaveAttribute('aria-invalid', 'true')
  await field.fill('ink.example/pens')
  await field.press('Enter')
  await expect(word.getByRole('link', { name: 'ink here' })).toHaveAttribute('href', 'https://ink.example/pens')
  await expect(editor(page)).toBeFocused()
  await expect(button(page, 'Link')).toHaveAttribute('aria-pressed', 'true')
  // The Link button opens it with the address, to change or remove; Escape goes back to the text.
  await button(page, 'Link').click()
  await expect(field).toHaveValue('https://ink.example/pens')
  await page.keyboard.press('Escape')
  await expect(editor(page)).toBeFocused()
  await expect(bar(page)).toBeVisible()
  // Emptied, the field takes the link away; an email address is linked as one; Remove link.
  await button(page, 'Link').click()
  await field.fill('')
  await field.press('Enter')
  await expect(word.getByRole('link')).toHaveCount(0)
  await page.keyboard.press('Control+k')
  await field.fill('pens@ink.example')
  await field.press('Enter')
  await expect(word.getByRole('link', { name: 'ink here' })).toHaveAttribute('href', 'mailto:pens@ink.example')
  await button(page, 'Link').click()
  await bar(page).getByRole('button', { name: 'Remove link' }).click()
  await expect(word.getByRole('link')).toHaveCount(0)

  // By the keyboard: Shift and the arrows choose (in Arabic, Right goes back), the bar shows at
  // once; the keys mark it too.
  await page.keyboard.press('Control+End')
  for (let n = 0; n < 4; n++) await page.keyboard.press('Shift+ArrowRight')
  await expect(bar(page)).toBeVisible()
  await page.keyboard.press('Control+b')
  await expect(blocks(page).nth(2).locator('strong')).toHaveText('أسود')
  await expect(button(page, 'Bold')).toHaveAttribute('aria-pressed', 'true')
  // Nothing chosen, no bar; Cmd-K searches, as everywhere.
  await page.keyboard.press('ArrowRight')
  await expect(bar(page)).toHaveCount(0)
  await page.keyboard.press('Control+k')
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.keyboard.press('Escape')

  await expect.poll(() => stored(o, bench.id)).toBe('# Bench\n\nSome ink here, and more ink there.\n\nحبر **أسود**')
  expect(problems).toEqual([])
})
