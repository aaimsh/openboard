// M5's exit check in two browsers, as the plan has it for W4: what one person types in a page
// shows in the other person's browser within 2 s, each way, while one person edits it at a time;
// and a save that crossed someone else's keeps both texts, here after the connection dropped while
// editing.
import { expect, test, type Browser, type Page } from '@playwright/test'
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
