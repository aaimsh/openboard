// A page's tables in the browser (W7.4): `/` makes one; Tab and Shift-Tab go from cell to cell,
// Return to the cell under and Shift-Return over (a cell holds one line), and a row more comes
// after the last; the table's menu (its grip, or Cmd-/) adds rows and columns beside the cell it is
// for and deletes that cell's row or column, a column by the side it goes on as the table runs; its
// direction is its first letter's; Markdown's tables pasted are tables, what is pasted in a cell is
// a line there, and what is copied is Markdown. What each makes is checked in the page as stored.
import { expect, test, type Browser, type Page } from './fixtures.ts'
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
/** What each block is (`P`, `DIV` for a table in its box…). */
const kinds = (page: Page) => blocks(page).evaluateAll((all) => all.map((block) => block.tagName))
/** The text of the cells of the table that is block `n`, row by row. */
const grid = (page: Page, n: number) =>
  blocks(page)
    .nth(n)
    .locator('tr')
    .evaluateAll((rows) => rows.map((row) => [...row.children].map((cell) => cell.textContent)))
/** The cell at `row` and `column` of the table that is block `n`. */
const cell = (page: Page, n: number, row: number, column: number) =>
  blocks(page).nth(n).locator('tr').nth(row).locator('th, td').nth(column)
const kindList = (page: Page) => page.getByRole('listbox', { name: 'Blocks' })
const handle = (page: Page) => page.locator('.handle')
const grip = (page: Page) => handle(page).getByRole('button', { name: 'Block menu' })
const menu = (page: Page) => page.getByRole('menu', { name: 'Block' })
const action = (page: Page, name: string) => menu(page).getByRole('menuitem', { name: new RegExp(`^${name}`) })

/** The mouse over block `n`, so its handle shows beside it. */
async function over(page: Page, n: number) {
  await blocks(page)
    .nth(n)
    .hover({ position: { x: 4, y: 4 } })
  await expect(handle(page)).toHaveClass(/\bshow\b/)
}

/** The caret at the end of a cell's text, by a click in it. */
async function into(page: Page, n: number, row: number, column: number) {
  await cell(page, n, row, column).click()
  await page.keyboard.press('End')
}

/** The menu of the table the caret is in, by Cmd-/, for the caret's cell. */
async function tableMenu(page: Page) {
  await page.keyboard.press('Control+/')
  await expect(menu(page)).toBeVisible()
}

test('/ makes a table to fill in by keys: Tab and Shift-Tab from cell to cell, Return under, Shift-Return over, a row more at its end', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const room = await made(o, { title: 'Stock room' })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.goto(`/w/acme/d/${room.id}`)
  await editor(page).click()
  await page.keyboard.type('Stock')
  await page.keyboard.press('Enter')
  await page.keyboard.type('/table')
  await expect(kindList(page).getByRole('option')).toHaveCount(1)
  await expect(kindList(page).getByRole('option')).toHaveAccessibleName('Table')
  await page.keyboard.press('Enter')

  // Three columns, the header's row and two rows, empty, each cell room to click in; the caret in
  // its first cell, and a line after it to go on with, as it ends the page.
  expect(await kinds(page)).toEqual(['P', 'DIV', 'P'])
  expect(await grid(page, 1)).toEqual([
    ['', '', ''],
    ['', '', ''],
    ['', '', ''],
  ])
  await expect(blocks(page).nth(1).locator('tr').first().locator('th')).toHaveCount(3)
  expect((await cell(page, 1, 1, 1).boundingBox())!.width).toBeGreaterThan(40)
  for (const text of ['Item', 'Count', 'Where', 'ink', '3', 'shelf', 'pens', '12', 'desk']) {
    await page.keyboard.type(text)
    await page.keyboard.press('Tab')
  }
  // Tab in the last cell: a row more, the caret in its first cell.
  await page.keyboard.type('tape')
  expect(await grid(page, 1)).toEqual([
    ['Item', 'Count', 'Where'],
    ['ink', '3', 'shelf'],
    ['pens', '12', 'desk'],
    ['tape', '', ''],
  ])
  // Shift-Tab: back to the cell before, the caret at its text's end.
  await page.keyboard.press('Shift+Tab')
  await page.keyboard.type(' drawer')
  // Return: the cell under; under the last row, a row more. Shift-Return: the cell over.
  await page.keyboard.press('Enter')
  await page.keyboard.type('box')
  await page.keyboard.press('Enter')
  await page.keyboard.type('bin')
  await page.keyboard.press('Shift+Enter')
  await page.keyboard.type('es')
  // Cmd-Return: a row under the caret's, the caret in it, in its column.
  await page.keyboard.press('Control+Enter')
  await page.keyboard.type('tin')
  expect(await grid(page, 1)).toEqual([
    ['Item', 'Count', 'Where'],
    ['ink', '3', 'shelf'],
    ['pens', '12', 'desk drawer'],
    ['tape', '', 'boxes'],
    ['', '', 'tin'],
    ['', '', 'bin'],
  ])
  // Shift-Tab in the first cell keeps the caret there (and the keyboard in the page); Shift-Return
  // in the header's row too: a cell holds one line.
  await into(page, 1, 0, 0)
  await page.keyboard.press('Shift+Tab')
  await expect(editor(page)).toBeFocused()
  await page.keyboard.type('s')
  await into(page, 1, 0, 1)
  await page.keyboard.press('Shift+Enter')
  await page.keyboard.type('s')
  await expect(cell(page, 1, 0, 0)).toHaveText('Items')
  await expect(cell(page, 1, 0, 1)).toHaveText('Counts')
  // (An empty line holds a break of the editor's own, to have a height.)
  await expect(blocks(page).nth(1).locator('br:not(.ProseMirror-trailingBreak)')).toHaveCount(0)
  // The line after it takes text.
  await blocks(page).nth(2).click()
  await page.keyboard.type('Count again in May.')

  await expect
    .poll(() => stored(o, room.id))
    .toBe(
      'Stock\n\n| Items | Counts | Where |\n| --- | --- | --- |\n| ink | 3 | shelf |\n| pens | 12 | desk drawer |\n' +
        '| tape |  | boxes |\n|  |  | tin |\n|  |  | bin |\n\nCount again in May.',
    )
  expect(problems).toEqual([])
})

test('a table’s menu adds rows and columns beside the cell it is for, and deletes its row or column', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const shed = await made(o, {
    title: 'Tool shed',
    content:
      'Shed list\n\n| Tool | Count |\n| --- | ---: |\n| saw | 2 |\n| rake | 5 |\n\n| Solo |\n| --- |\n\nEnd of list',
  })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.goto(`/w/acme/d/${shed.id}`)
  await expect(blocks(page)).toHaveCount(4)

  // Its grip opens its menu: its rows and columns instead of kinds to turn it into, for its first
  // cell (the caret isn't in it), which shows as chosen, the menu under it.
  await over(page, 1)
  await grip(page).click()
  await expect(menu(page).getByRole('menuitem')).toHaveText([
    'Add row above',
    'Add row below' + 'Ctrl+Enter',
    'Add column left',
    'Add column right',
    'Delete row',
    'Delete column',
    'Duplicate' + 'Ctrl+D',
    'Move up' + 'Ctrl+Shift+↑',
    'Move down' + 'Ctrl+Shift+↓',
    'Delete table',
  ])
  await expect(menu(page).getByRole('menuitemradio')).toHaveCount(0)
  await expect(action(page, 'Add row above')).toBeFocused()
  await expect(blocks(page).nth(1)).toHaveClass(/\bpicked\b/)
  await expect(cell(page, 1, 0, 0)).toHaveClass(/\bpicked-cell\b/)
  await expect(blocks(page).nth(1).locator('.picked-cell')).toHaveCount(1)
  const tool = (await cell(page, 1, 0, 0).boundingBox())!
  const menuAt = (await menu(page).boundingBox())!
  expect(menuAt.y).toBeGreaterThanOrEqual(tool.y + tool.height)
  expect(menuAt.y).toBeLessThan(tool.y + tool.height + 12)
  expect(Math.abs(menuAt.x - tool.x)).toBeLessThan(2)
  // A row under the header's: the caret in it; its cells lined up as their columns.
  await action(page, 'Add row below').click()
  await expect(menu(page)).toHaveCount(0)
  await expect(editor(page)).toBeFocused()
  await page.keyboard.type('axe')
  await page.keyboard.press('Tab')
  await page.keyboard.type('1')
  expect(await grid(page, 1)).toEqual([
    ['Tool', 'Count'],
    ['axe', '1'],
    ['saw', '2'],
    ['rake', '5'],
  ])
  await expect(cell(page, 1, 1, 1)).toHaveCSS('text-align', 'right')

  // Cmd-/ in a cell: the menu for that cell, under it; its row deleted.
  await into(page, 1, 3, 0)
  await tableMenu(page)
  await expect(cell(page, 1, 3, 0)).toHaveClass(/\bpicked-cell\b/)
  const rake = (await cell(page, 1, 3, 0).boundingBox())!
  expect((await menu(page).boundingBox())!.y).toBeGreaterThanOrEqual(rake.y + rake.height)
  await action(page, 'Delete row').click()
  expect(await grid(page, 1)).toEqual([
    ['Tool', 'Count'],
    ['axe', '1'],
    ['saw', '2'],
  ])
  // Columns, each side of the cell; the new one's first cell is the header's.
  await into(page, 1, 0, 0)
  await tableMenu(page)
  await action(page, 'Add column right').click()
  await page.keyboard.type('Kind')
  await into(page, 1, 0, 0)
  await tableMenu(page)
  await action(page, 'Add column left').click()
  await page.keyboard.type('No')
  expect(await grid(page, 1)).toEqual([
    ['No', 'Tool', 'Kind', 'Count'],
    ['', 'axe', '', '1'],
    ['', 'saw', '', '2'],
  ])
  await expect(blocks(page).nth(1).locator('tr').first().locator('th')).toHaveCount(4)
  await into(page, 1, 0, 2)
  await tableMenu(page)
  await action(page, 'Delete column').click()
  // A row over the header's: it is the header's now, the one that was a row like the others.
  await into(page, 1, 0, 0)
  await tableMenu(page)
  await action(page, 'Add row above').click()
  await page.keyboard.type('Shed')
  expect(await grid(page, 1)).toEqual([
    ['Shed', '', ''],
    ['No', 'Tool', 'Count'],
    ['', 'axe', '1'],
    ['', 'saw', '2'],
  ])
  await expect(blocks(page).nth(1).locator('th')).toHaveText(['Shed', '', ''])
  await expect(cell(page, 1, 0, 2)).toHaveCSS('text-align', 'right')

  // A table of one cell: neither its row nor its column can go, but the table can.
  await over(page, 2)
  await grip(page).click()
  await expect(action(page, 'Delete row')).toHaveAttribute('aria-disabled', 'true')
  await expect(action(page, 'Delete column')).toHaveAttribute('aria-disabled', 'true')
  await expect(action(page, 'Add row above')).not.toHaveAttribute('aria-disabled')
  await action(page, 'Delete table').click()
  expect(await kinds(page)).toEqual(['P', 'DIV', 'P'])

  await expect
    .poll(() => stored(o, shed.id))
    .toBe(
      'Shed list\n\n| Shed |  |  |\n| --- | --- | ---: |\n| No | Tool | Count |\n|  | axe | 1 |\n|  | saw | 2 |\n\nEnd of list',
    )
  expect(problems).toEqual([])
})

test('a table reads from its first letter’s side; Markdown’s tables pasted are tables, and copied ones Markdown', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const wide = Array.from({ length: 12 }, (_, i) => `Bed${i}seedlings`)
  const tray = await made(o, {
    title: 'Seed tray',
    content:
      '| النبتة | الكمية |\n| --- | --- |\n| نعناع | 4 |\n\n' +
      `| ${wide.join(' | ')} |\n|${' --- |'.repeat(12)}\n|${' x |'.repeat(12)}\n\nEnd`,
  })
  const { page, problems } = await opened(browser, OWNER.email)
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: baseURL! })
  await page.goto(`/w/acme/d/${tray.id}`)
  await expect(blocks(page)).toHaveCount(3)

  // An Arabic table reads from the right: its first column there, its handle on that side, its
  // menu along it.
  const arabic = blocks(page).first()
  await expect(arabic).toHaveAttribute('dir', 'rtl')
  expect((await cell(page, 0, 0, 0).boundingBox())!.x).toBeGreaterThan((await cell(page, 0, 0, 1).boundingBox())!.x)
  await over(page, 0)
  const box = (await arabic.boundingBox())!
  expect((await grip(page).boundingBox())!.x).toBeGreaterThanOrEqual(box.x + box.width - 1)
  await into(page, 0, 1, 0)
  await tableMenu(page)
  const mint = (await cell(page, 0, 1, 0).boundingBox())!
  const menuAt = (await menu(page).boundingBox())!
  expect(Math.abs(menuAt.x + menuAt.width - (mint.x + mint.width))).toBeLessThan(2)
  // Left, as it runs: after the cell in the page's order.
  await action(page, 'Add column left').click()
  await page.keyboard.type('ظل')
  expect(await grid(page, 0)).toEqual([
    ['النبتة', '', 'الكمية'],
    ['نعناع', 'ظل', '4'],
  ])
  expect((await cell(page, 0, 1, 1).boundingBox())!.x).toBeLessThan((await cell(page, 0, 1, 0).boundingBox())!.x)
  // A wide table scrolls in its box; the page doesn't.
  const scroll = await blocks(page)
    .nth(1)
    .evaluate((wrap) => [
      wrap.scrollWidth > wrap.clientWidth,
      wrap.closest('.pv')!.scrollWidth - wrap.closest('.pv')!.clientWidth,
    ])
  expect(scroll).toEqual([true, 0])

  // A table made with its first letter Arabic reads from the right.
  await editor(page).getByText('End', { exact: true }).click()
  await page.keyboard.press('End')
  await page.keyboard.press('Enter')
  await page.keyboard.type('/table')
  await page.keyboard.press('Enter')
  await expect(blocks(page).nth(3)).not.toHaveAttribute('dir', 'rtl')
  await page.keyboard.type('اسم')
  await page.keyboard.press('Tab')
  await page.keyboard.type('Name')
  await expect(blocks(page).nth(3)).toHaveAttribute('dir', 'rtl')

  // Markdown's table pasted on a line of its own is a table.
  await blocks(page).nth(4).click()
  const plants = '| Plant | Pots |\n| --- | ---: |\n| mint | 4 |\n| sage | 2 |'
  await page.evaluate((text) => navigator.clipboard.writeText(text), plants)
  await page.keyboard.press('Control+v')
  await expect(blocks(page)).toHaveCount(5)
  expect(await grid(page, 4)).toEqual([
    ['Plant', 'Pots'],
    ['mint', '4'],
    ['sage', '2'],
  ])
  await expect(cell(page, 4, 1, 1)).toHaveCSS('text-align', 'right')
  // Pasted in a cell, cells go over the table's from there.
  await page.evaluate((text) => navigator.clipboard.writeText(text), '| a | b |\n| - | - |\n| c | d |')
  await cell(page, 4, 1, 0).click()
  await page.keyboard.press('Control+v')
  expect(await grid(page, 4)).toEqual([
    ['Plant', 'Pots'],
    ['a', 'b'],
    ['c', 'd'],
  ])
  // Anything else pasted in a cell is a line there: the table stays whole.
  await page.evaluate((text) => navigator.clipboard.writeText(text), '**dry** soil\n\n- full sun')
  await into(page, 4, 2, 1)
  await page.keyboard.type(' ')
  await page.keyboard.press('Control+v')
  await expect(cell(page, 4, 2, 1)).toHaveText('d dry soil full sun')
  await expect(cell(page, 4, 2, 1).locator('strong')).toHaveText('dry')
  expect(await kinds(page)).toEqual(['DIV', 'DIV', 'P', 'DIV', 'DIV'])

  // Cells chosen with the mouse are copied as a table of them; the page, with its tables.
  const from = (await cell(page, 4, 1, 0).boundingBox())!
  const to = (await cell(page, 4, 2, 1).boundingBox())!
  await page.mouse.move(from.x + 4, from.y + from.height / 2)
  await page.mouse.down()
  await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 4 })
  await page.mouse.up()
  await expect(blocks(page).nth(4).locator('.selectedCell')).toHaveCount(4)
  await page.keyboard.press('Control+c')
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(
    '| a | b |\n| --- | ---: |\n| c | d **dry** soil full sun |',
  )
  const page1 =
    '| النبتة |  | الكمية |\n| --- | --- | --- |\n| نعناع | ظل | 4 |\n\n' +
    `| ${wide.join(' | ')} |\n|${' --- |'.repeat(12)}\n|${' x |'.repeat(12)}\n\nEnd\n\n` +
    '| اسم | Name |  |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |\n\n' +
    '| Plant | Pots |\n| --- | ---: |\n| a | b |\n| c | d **dry** soil full sun |'
  await expect.poll(() => stored(o, tray.id)).toBe(page1)
  await editor(page).focus()
  await page.keyboard.press('Control+a')
  await page.keyboard.press('Control+c')
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(page1)
  expect(problems).toEqual([])
})
