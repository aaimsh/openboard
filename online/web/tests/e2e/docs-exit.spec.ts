// M5's exit check in two browsers, as the plan has it for W4: what one person types in a page
// shows in the other person's browser within 2 s, each way, while one person edits it at a time;
// and a save that crossed someone else's keeps both texts, here after the connection dropped while
// editing. W7's, for the editor in place: what one person makes with its menus and keys shows
// formatted in the other's browser within 2 s, and the blocks nobody touched keep their Markdown.
import { expect, test, type Browser, type Page } from './fixtures.ts'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import { call, owner } from './owner.ts'
import { OWNER } from './people.ts'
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

const editor = (page: Page) => page.getByRole('textbox', { name: 'Page text' })
const banner = (page: Page) => page.getByRole('main').locator('.lease')
const saveState = (page: Page) => page.getByRole('main').locator('.head .save')
const tabs = (page: Page) => page.getByRole('group', { name: 'Edit or view' })
const text = (page: Page) => page.getByRole('main').locator('.md')

/** Types each of `words` at the caret in `from`'s editor, and gives how long each took after its
 * last key to show in `to`'s text, in ms (timed in `to`'s page, which looks each frame). */
async function seen(from: Page, to: Page, words: readonly string[]): Promise<number[]> {
  const times: number[] = []
  for (const word of words) {
    await from.keyboard.type(` ${word}`)
    const typed = Date.now()
    const shown = await to.evaluate(
      (word) =>
        new Promise<number>((done) => {
          const given = Date.now() + 5000
          const look = () => {
            if (document.querySelector('main .md')?.textContent?.includes(word)) done(Date.now())
            else if (Date.now() > given) done(Infinity)
            else requestAnimationFrame(look)
          }
          look()
        }),
      word,
    )
    times.push(shown - typed)
  }
  return times
}

/** How long after `act` (the keys or clicks that make something) `to`'s page shows it: an element
 * of its text matching `selector` that says `said`, in ms (timed in `to`'s page, which looks each
 * frame). */
async function shownAfter(to: Page, selector: string, said: string, act: () => Promise<void>): Promise<number> {
  await act()
  const done = Date.now()
  const shown = await to.evaluate(
    ([selector, said]) =>
      new Promise<number>((resolve) => {
        const given = Date.now() + 5000
        const look = () => {
          const all = document.querySelectorAll(`main .md ${selector}`)
          if ([...all].some((e) => e.textContent?.includes(said))) resolve(Date.now())
          else if (Date.now() > given) resolve(Infinity)
          else requestAnimationFrame(look)
        }
        look()
      }),
    [selector, said] as const,
  )
  return shown - done
}

/** What each block of the page is, as `page` shows it: its editor's, or the formatted text's (in
 * runs). */
const kinds = (page: Page) =>
  page.evaluate(() => {
    const blocks = document.querySelector('main .pm')?.children ?? document.querySelectorAll('main .md > .chunk > *')
    return [...blocks].map((block) => block.tagName)
  })

test('what one person types shows in the other’s browser within 2 s, and a save crossed after a dropped connection keeps both texts', async ({
  browser,
  playwright,
  baseURL,
}, info) => {
  test.slow()
  const o = await owner(playwright, baseURL!)
  const ezra = await join(o, playwright, baseURL!, { name: 'Ezra Endcheck', email: 'ezra.endcheck@example.com' })
  const doc = await call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, {
    title: 'Relay notes',
    content: 'Relay start.',
  })
  const maya = await opened(browser, OWNER.email, [401, 409])
  const other = await opened(browser, ezra.email)
  for (const { page } of [maya, other]) {
    await page.goto(`/w/acme/d/${doc.id}`)
    await expect(editor(page)).toBeVisible()
  }

  // Maya types: Ezra sees each word within 2 s, and can't edit meanwhile.
  await editor(maya.page).click()
  await maya.page.keyboard.press('Control+End')
  const toEzra = await seen(maya.page, other.page, ['alpha', 'bravo', 'charlie', 'delta', 'echo'])
  await expect(banner(other.page)).toContainText('Maya Chen is editing.')
  await expect(editor(other.page)).toHaveCount(0)
  await expect(saveState(maya.page)).toHaveText('Saved · v2')

  // Maya reads it now, which lets it go: Ezra edits, and Maya sees each word within 2 s.
  await tabs(maya.page).getByRole('button', { name: 'View' }).click()
  await expect(banner(other.page)).toHaveCount(0)
  await editor(other.page).click()
  await other.page.keyboard.press('Control+End')
  const toMaya = await seen(other.page, maya.page, ['foxtrot', 'golf', 'hotel', 'india', 'juliett'])
  await expect(banner(maya.page)).toContainText('Ezra Endcheck is editing.')
  await expect(saveState(other.page)).toHaveText('Saved · v3')
  const said = (times: number[]) => times.map((t) => `${t} ms`).join(', ')
  const line = `From a key to the other browser: Maya to Ezra ${said(toEzra)}; Ezra to Maya ${said(toMaya)}`
  info.annotations.push({ type: 'speed', description: line })
  console.log(line)
  for (const t of [...toEzra, ...toMaya]) expect(t, 'from the last key to the other browser').toBeLessThan(2000)
  const both = 'Relay start. alpha bravo charlie delta echo foxtrot golf hotel india juliett'
  expect((await call<DocRecord>(o, 'GET', `/docs/${doc.id}`)).content).toBe(both)

  // Ezra lets it go; Maya edits, and her connection drops before her text is saved.
  await tabs(other.page).getByRole('button', { name: 'View' }).click()
  await expect(banner(maya.page)).toHaveCount(0)
  await tabs(maya.page).getByRole('button', { name: 'Edit' }).click()
  await editor(maya.page).click()
  await maya.page.keyboard.press('Control+End')
  await maya.page.keyboard.type(' Maya, offline.')
  await maya.page.context().setOffline(true)
  await expect(saveState(maya.page)).toHaveText('Not saved yet: saves when back online')
  // Her page is let go when the server stops hearing from her: Ezra edits and saves meanwhile.
  await expect(banner(other.page)).toHaveCount(0, { timeout: 40_000 })
  await tabs(other.page).getByRole('button', { name: 'Edit' }).click()
  await editor(other.page).click()
  await other.page.keyboard.press('Control+End')
  await other.page.keyboard.type(' Ezra, meanwhile.')
  await expect(saveState(other.page)).toHaveText('Saved · v4')
  await tabs(other.page).getByRole('button', { name: 'View' }).click()

  // Maya is back: her save crossed Ezra's, so both texts are shown, and she keeps both.
  await maya.page.context().setOffline(false)
  const dialog = maya.page.getByRole('dialog', { name: 'Your save conflicted' })
  await expect(dialog).toBeVisible({ timeout: 15_000 })
  await expect(dialog).toContainText('Saved by Ezra Endcheck (current)')
  await expect(dialog.locator('.box')).toHaveText([`${both} Ezra, meanwhile.`, `${both} Maya, offline.`])
  await dialog.getByRole('button', { name: 'Keep both, mine below theirs' }).click()
  const kept = `${both} Ezra, meanwhile.\n\n${both} Maya, offline.`
  await expect(saveState(maya.page)).toHaveText('Saved · v5')
  expect((await call<DocRecord>(o, 'GET', `/docs/${doc.id}`)).content).toBe(kept)
  await expect(text(other.page)).toContainText(`${both} Maya, offline.`)
  expect(maya.problems).toEqual([])
  expect(other.problems).toEqual([])
})

test('what one person makes in place, with `/`, a table, a block’s menu and the bar, shows formatted in the other’s browser within 2 s; blocks nobody touched keep their Markdown', async ({
  browser,
  playwright,
  baseURL,
}, info) => {
  test.slow()
  const o = await owner(playwright, baseURL!)
  const iris = await join(o, playwright, baseURL!, { name: 'Iris Inplace', email: 'iris.inplace@example.com' })
  // Markdown written as people write it, not as the editor writes it.
  const written =
    'Garden plan\n===========\n\n* tomatoes\n* basil\n\nSome __bold__ words.\n\n1) dig\n2) sow\n\n' +
    '| Bed | Rows |\n|:--|--:|\n| north | 4 |'
  const doc = await call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, { title: 'Garden plan', content: written })
  const maya = await opened(browser, OWNER.email)
  const other = await opened(browser, iris.email)
  for (const { page } of [maya, other]) {
    await page.goto(`/w/acme/d/${doc.id}`)
    await expect(editor(page)).toBeVisible()
  }
  const blocks = editor(maya.page).locator(':scope > *')
  const keys = maya.page.keyboard
  const times: [string, number][] = []
  const timed = async (what: string, selector: string, said: string, act: () => Promise<void>) => {
    times.push([what, await shownAfter(other.page, selector, said, act)])
  }

  // Typed in a paragraph; then, after it, a heading and a checklist picked from `/`, and a table.
  await blocks.nth(2).click()
  await keys.press('End')
  await timed('typed', 'p', 'words. More', () => keys.type(' More'))
  await expect(banner(other.page)).toContainText('Maya Chen is editing.')
  await keys.press('Enter')
  await keys.type('/subtitle')
  await keys.press('Enter')
  await timed('a heading from /', 'h2', 'Tasks', () => keys.type('Tasks'))
  await keys.press('Enter')
  await keys.type('/check')
  await keys.press('Enter')
  await timed('a checklist from /', 'li.task', 'water', () => keys.type('water'))
  await keys.press('Enter')
  await keys.press('Enter')
  await keys.type('/table')
  await keys.press('Enter')
  await timed('a table from /', 'th', 'Plant', () => keys.type('Plant'))
  await keys.press('Tab')
  await timed('the next cell by Tab', 'th', 'Day', () => keys.type('Day'))
  // A list's item moved down by its menu; a word made bold by the bar.
  await blocks.nth(1).getByRole('listitem').first().click()
  await keys.press('Control+/')
  const down = maya.page.getByRole('menu', { name: 'Block' }).getByRole('menuitem', { name: /^Move down/ })
  await timed('an item moved by its menu', 'ul > li:last-child', 'tomatoes', () => down.click())
  await blocks.nth(2).getByText('More').click()
  await keys.press('End')
  await keys.press('Shift+Control+ArrowLeft')
  const bar = maya.page.getByRole('toolbar', { name: 'Format' })
  await expect(bar).toBeVisible()
  await timed('bold from the bar', 'strong', 'More', () =>
    bar.getByRole('button', { name: 'Bold', exact: true }).click(),
  )

  const said = times.map(([what, ms]) => `${what} ${ms} ms`).join(', ')
  info.annotations.push({ type: 'speed', description: `From Maya's change to Iris's page: ${said}` })
  console.log(`From Maya's change to Iris's page: ${said}`)
  for (const [what, ms] of times) expect(ms, what).toBeLessThan(2000)
  // Both pages show the same blocks.
  const shown = ['H1', 'UL', 'P', 'H2', 'UL', 'DIV', 'OL', 'DIV']
  expect(await kinds(maya.page)).toEqual(shown)
  await expect.poll(() => kinds(other.page)).toEqual(shown)

  // Saved: the blocks Maya changed or made written afresh (a list with its own bullets), the others
  // as they were written.
  await expect(saveState(maya.page)).toHaveText(/^Saved · v/)
  expect((await call<DocRecord>(o, 'GET', `/docs/${doc.id}`)).content).toBe(
    'Garden plan\n===========\n\n* basil\n* tomatoes\n\nSome **bold** words. **More**\n\n## Tasks\n\n- [ ] water\n\n' +
      '| Plant | Day |  |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |\n\n1) dig\n2) sow\n\n' +
      '| Bed | Rows |\n|:--|--:|\n| north | 4 |',
  )
  expect(maya.problems).toEqual([])
  expect(other.problems).toEqual([])
})
