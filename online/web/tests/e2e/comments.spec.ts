// Comments on a work item, and files put in text: written in the same Notion-style box as a page
// (Markdown as it is typed, @ mentions), shown to others at once, changed or deleted by their author
// only; an image shows in the text and any other file is a link that downloads it. Chat's composer
// is that box too: Return sends, an image goes in with the clip.
import { readFileSync } from 'node:fs'
import { expect, test, type Page } from './fixtures.ts'
import type { CommentRecord } from '../../src/lib/types/CommentRecord.ts'
import { call, owner } from './owner.ts'
import { OWNER } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1400, height: 900 } })

/** A 1x1 PNG. */
const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
  'base64',
)

function comments(page: Page) {
  const sheet = page.getByRole('dialog')
  return {
    box: sheet.getByRole('textbox', { name: 'Write a comment', exact: true }),
    send: sheet.getByRole('button', { name: 'Comment', exact: true }),
    list: sheet.locator('.comment'),
    clip: sheet.locator('.new input[type=file]'),
  }
}

test('a comment is written as a page is, with a mention and an image, seen by others at once, and changed or deleted only by its author', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Comment room', 'CMT')
  const ln = await lanes(o, p)
  const item = await task(o, p, { title: 'Talk about me', lane_id: ln.todo })
  const iris = await join(o, playwright, baseURL!, {
    name: 'Iris Comment',
    email: 'iris.comment@example.com',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  const maya = await signedIn(browser, OWNER.email)
  const problems = await watch(maya)
  const other = await signedIn(browser, iris.email)
  await maya.goto('/w/acme/p/CMT?item=CMT-1')
  await other.goto('/w/acme/p/CMT?item=CMT-1')
  const mine = comments(maya)
  const theirs = comments(other)

  // Markdown as it is typed, a person picked with @, and an image added with the clip.
  await mine.box.click()
  await maya.keyboard.type('Looks **good**, @Iris')
  await maya.getByRole('option', { name: /Iris Comment/ }).click()
  await maya.keyboard.type('see ')
  await mine.clip.setInputFiles({ name: 'shot.png', mimeType: 'image/png', buffer: PNG })
  await expect(mine.box.locator('img[alt="shot.png"]')).toBeVisible()
  await mine.send.click()
  await expect(mine.list).toHaveCount(1)
  await expect(mine.box).toHaveText('')

  // As stored: the mention and the image as the app writes them.
  const stored = await call<CommentRecord[]>(o, 'GET', `/tasks/${item.id}/comments`)
  expect(stored).toHaveLength(1)
  expect(stored[0]!.body).toMatch(
    new RegExp(`^Looks \\*\\*good\\*\\*, @\\[Iris Comment\\]\\(user:${iris.id}\\) see\\s+@\\[shot\\.png\\]\\(image:[0-9a-f-]{36}\\)$`),
  )
  expect(stored[0]!.mentions).toEqual([iris.id])

  // The other person sees it at once, formatted, the image too; a viewer can comment, and can't
  // change what someone else wrote.
  const shown = theirs.list.first()
  await expect(shown.locator('strong')).toHaveText('good')
  await expect(shown.locator('.mention')).toHaveText('@Iris Comment')
  await expect(shown.locator('img[alt="shot.png"]')).toBeVisible()
  expect(await shown.locator('img').evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(1)
  await expect(shown.getByRole('button', { name: 'Edit comment' })).toHaveCount(0)
  await theirs.box.click()
  await other.keyboard.type('On it')
  await other.keyboard.press('Enter')
  await expect(mine.list).toHaveCount(2)
  await expect(mine.list.nth(1)).toContainText('On it')

  // Its author edits it in place (Return saves) and deletes it; others see both.
  const first = mine.list.first()
  await first.hover()
  await first.getByRole('button', { name: 'Edit comment' }).click()
  const edit = maya.getByRole('textbox', { name: 'Edit comment' })
  await expect(edit).toBeFocused()
  await maya.keyboard.press('Control+End')
  await maya.keyboard.type(' Done.')
  await maya.keyboard.press('Enter')
  await expect(shown).toContainText('Done.')
  await expect(shown).toContainText('(edited)')
  await first.hover()
  await first.getByRole('button', { name: 'Delete comment' }).click()
  await expect(shown).toContainText('This comment was deleted.')
  await expect(shown.locator('img')).toHaveCount(0)

  // An archived work item keeps its comments and takes no more.
  await call(o, 'POST', `/tasks/${item.id}/archive`)
  await expect(maya.getByRole('dialog').getByText('This work item is archived: its comments are read-only.')).toBeVisible()
  await expect(mine.box).toHaveCount(0)
  expect(problems).toEqual([])
})

test('a file in a message downloads by its name; an image shows in the message; only those who can see the channel get either', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const channel = await call(o, 'POST', `/workspaces/${o.ws}/channels`, { kind: 'private', name: 'files-room', topic: '' })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto(`/w/acme/c/${channel.id}`)
  const box = page.getByRole('textbox', { name: 'Message #files-room' })
  await box.click()
  await page.keyboard.type('The plan')
  await page.locator('.comp input[type=file]').setInputFiles([
    { name: 'shot.png', mimeType: 'image/png', buffer: PNG },
    { name: 'plan.txt', mimeType: 'text/plain', buffer: Buffer.from('step one\n') },
  ])
  await expect(box.locator('img[alt="shot.png"]')).toBeVisible()
  await expect(box.locator('.att')).toHaveText('plan.txt')
  await page.keyboard.press('Enter')
  const sent = page.locator('.msg').last()
  await expect(sent.locator('img[alt="shot.png"]')).toBeVisible()
  const link = sent.locator('a.att')
  await expect(link).toHaveText('plan.txt')
  const [download] = await Promise.all([page.waitForEvent('download'), link.click()])
  expect(download.suggestedFilename()).toBe('plan.txt')
  const path = await download.path()
  expect(readFileSync(path, 'utf8')).toBe('step one\n')

  // Someone outside the private channel can't fetch it.
  const href = await link.getAttribute('href')
  const zed = await join(o, playwright, baseURL!, { name: 'Zed Outside', email: 'zed.outside@example.com' })
  const refused = await zed.api.get(href!)
  expect(refused.status()).toBe(404)
  expect(problems).toEqual([])
})

test('a page takes an image from / Image or file, and a file pasted in it, kept with the page', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const doc = await call(o, 'POST', `/workspaces/${o.ws}/docs`, { title: 'Pictures page', content: 'Before' })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto(`/w/acme/d/${doc.id}`)
  const editor = page.getByRole('textbox', { name: 'Page text' })
  await editor.click()
  await page.keyboard.press('ControlOrMeta+End')
  await page.keyboard.press('Enter')
  await page.keyboard.type('/image')
  await expect(page.getByRole('listbox', { name: 'Blocks' }).getByRole('option').first()).toHaveAccessibleName(
    'Image or file',
  )
  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.keyboard.press('Enter')])
  await chooser.setFiles({ name: 'shot.png', mimeType: 'image/png', buffer: PNG })
  await expect(editor.locator('img[alt="shot.png"]')).toBeVisible()
  // Pasted, a file goes in where the caret is.
  await editor.evaluate((el) => {
    const data = new DataTransfer()
    data.items.add(new File(['a,b\n1,2\n'], 'sheet.csv', { type: 'text/csv' }))
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }))
  })
  await expect(editor.locator('.att')).toHaveText('sheet.csv')
  await expect
    .poll(async () => (await call<{ content: string }>(o, 'GET', `/docs/${doc.id}`)).content, { timeout: 10_000 })
    .toMatch(/^Before\n\n@\[shot\.png\]\(image:[0-9a-f-]{36}\) @\[sheet\.csv\]\(file:[0-9a-f-]{36}\)$/)
  expect(problems).toEqual([])
})
