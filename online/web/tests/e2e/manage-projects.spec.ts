// M6's Manage Projects: every project the person can see, the active ones first. Anyone but a guest
// drags the active ones into a new order (or moves one with Alt and the arrow keys), which is the
// workspace's: everyone's sidebar follows. Each project's managers archive, restore and delete it,
// asked first; from the Project menu too, and a project deleted while on screen gives way to Home.
import { expect, test, type Page } from '@playwright/test'
import { compareAscii } from '../../src/lib/state/text.ts'
import type { ProjectRecord } from '../../src/lib/types/ProjectRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { project } from './projects.ts'
import { copyUnder, frames, halfOf, lift } from './rows.ts'
import { connection, greeting, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1400, height: 900 } })

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'
const MOVE_NOTE = "Drag projects to change their order. The order is the workspace's: everyone sees it."
const DELETE_NOTE =
  "Its lanes, labels, modules, work items, pages and channel are deleted too, for everyone. You can't undo this. Archive it instead to keep it, read-only."

type Moved = { project: string; body: { after: string | null; before: string | null } }

/** The projects the page moves, as it asks the server. */
function moves(page: Page): Moved[] {
  const sent: Moved[] = []
  page.on('request', (r) => {
    const move = /^\/api\/v1\/projects\/([^/]+)\/move$/.exec(new URL(r.url()).pathname)
    if (r.method() === 'POST' && move !== null) sent.push({ project: move[1]!, body: r.postDataJSON() })
  })
  return sent
}

const manage = (page: Page) => page.getByRole('dialog', { name: 'Manage Projects' })
const active = (page: Page) => manage(page).getByRole('list', { name: 'Active' }).getByRole('listitem')
const archived = (page: Page) => manage(page).getByRole('list', { name: 'Archived' }).getByRole('listitem')
/** A test's projects among the rows (their names start with its word, which no other spec's
 * names hold), which earlier tests' projects share the workspace with. */
const ours = (rows: ReturnType<typeof active>, word: string) => rows.filter({ hasText: `${word} ` })
const row = (page: Page, name: string) => active(page).filter({ hasText: name })
const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const sidebarOrder = (page: Page) => sidebar(page).getByRole('link', { name: /^Brook / })

/** The workspace's order of the first test's projects on the server. */
async function stored(o: Owner): Promise<string[]> {
  const all = await call<ProjectRecord[]>(o, 'GET', `/workspaces/${o.ws}/projects`)
  all.sort((a, b) => compareAscii(a.position, b.position) || compareAscii(a.id, b.id))
  return all.filter((p) => p.name.startsWith('Brook ') && p.archived_at === null).map((p) => p.name)
}

/** Scrolls the list so that `row` is in its middle, away from the edges that scroll it during a
 * drag. */
async function centered(row: ReturnType<typeof active>) {
  await row.evaluate((e) => e.scrollIntoView({ block: 'center' }))
}

test('the workspace’s order of projects, dragged or moved with Alt and the arrows; everyone’s sidebar follows', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const WORD = 'Brook'
  const mill = await project(o, 'Brook mill', 'BRKM')
  const dam = await project(o, 'Brook dam', 'BRKD')
  const weir = await project(o, 'Brook weir', 'BRKW')
  const rory = await join(o, playwright, baseURL!, { name: 'Rory Reorder', email: 'rory.reorder@example.com' })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const sent = moves(page)
  const other = await signedIn(browser, rory.email)
  await expect(sidebarOrder(other)).toHaveText(['Brook mill', 'Brook dam', 'Brook weir'])

  // Shift+P from anywhere; the list takes the keyboard on its first row.
  await page.keyboard.press('Shift+P')
  await expect(manage(page)).toBeVisible()
  await expect(active(page).first()).toBeFocused()
  await expect(ours(active(page), WORD)).toHaveText([/Brook mill\s*BRKM/, /Brook dam\s*BRKD/, /Brook weir\s*BRKW/])
  await expect(manage(page).getByText(MOVE_NOTE)).toBeVisible()

  // Dragged with the mouse: a line shows where it would land; let go, it moves there at once, and
  // everyone's sidebar follows.
  await centered(row(page, 'Brook weir'))
  await lift(page, row(page, 'Brook weir'))
  await expect(page.locator('.lifted')).toHaveText('Brook weir')
  const above = await halfOf(row(page, 'Brook mill'), 'upper')
  await page.mouse.move(above.x, above.y, { steps: 6 })
  await expect(row(page, 'Brook mill').locator('.dropline.above')).toBeVisible()
  await copyUnder(page, above)
  await page.mouse.up()
  await expect(page.locator('.lifted')).toHaveCount(0)
  await expect(ours(active(page), WORD)).toHaveText([/Brook weir/, /Brook mill/, /Brook dam/])
  await expect(manage(page), 'letting go closes nothing').toBeVisible()
  await expect.poll(() => sent.length).toBe(1)
  expect(sent[0]).toMatchObject({ project: weir.id, body: { before: mill.id } })
  await expect(sidebarOrder(other)).toHaveText(['Brook weir', 'Brook mill', 'Brook dam'])
  await expect(sidebarOrder(page)).toHaveText(['Brook weir', 'Brook mill', 'Brook dam'])
  await expect.poll(() => stored(o)).toEqual(['Brook weir', 'Brook mill', 'Brook dam'])

  // Escape ends a drag, not the dialog; nothing moves.
  await lift(page, row(page, 'Brook dam'))
  const top = await halfOf(row(page, 'Brook weir'), 'upper')
  await page.mouse.move(top.x, top.y, { steps: 4 })
  await expect(row(page, 'Brook weir').locator('.dropline.above')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.locator('.lifted, .dropline')).toHaveCount(0)
  await expect(manage(page)).toBeVisible()
  await page.mouse.up()
  await frames(page)
  await expect(ours(active(page), WORD)).toHaveText([/Brook weir/, /Brook mill/, /Brook dam/])
  expect(sent).toHaveLength(1)

  // A row takes the keyboard, and Alt and the arrows move it; the keyboard stays with it.
  const millRow = row(page, 'Brook mill')
  await millRow.focus()
  await expect(millRow).toHaveAttribute('aria-keyshortcuts', 'Alt+ArrowUp Alt+ArrowDown')
  await page.keyboard.press('Alt+ArrowDown')
  await expect(ours(active(page), WORD)).toHaveText([/Brook weir/, /Brook dam/, /Brook mill/])
  await expect(millRow).toBeFocused()
  await expect.poll(() => sent.length).toBe(2)
  expect(sent[1]).toMatchObject({ project: mill.id, body: { after: dam.id } })
  await expect(sidebarOrder(other)).toHaveText(['Brook weir', 'Brook dam', 'Brook mill'])

  // Not a manager, Rory moves them too, and sees no Archive or Delete.
  await other.keyboard.press('Shift+P')
  await expect(manage(other)).toBeVisible()
  await expect(manage(other).getByRole('button', { name: /^(Archive|Restore|Delete) Brook/ })).toHaveCount(0)
  await centered(row(other, 'Brook mill'))
  await lift(other, row(other, 'Brook mill'))
  const first = await halfOf(row(other, 'Brook weir'), 'upper')
  await other.mouse.move(first.x, first.y, { steps: 6 })
  await other.mouse.up()
  await expect(ours(active(other), WORD)).toHaveText([/Brook mill/, /Brook weir/, /Brook dam/])
  await expect(ours(active(page), WORD), 'the open dialog follows').toHaveText([
    /Brook mill/,
    /Brook weir/,
    /Brook dam/,
  ])
  await expect.poll(() => stored(o)).toEqual(['Brook mill', 'Brook weir', 'Brook dam'])
  await manage(other).getByRole('button', { name: 'Done' }).click()
  await expect(manage(other)).toHaveCount(0)

  // Offline, the order stays: a drag ends, rows can't be dragged or take the keyboard, and the note
  // says why.
  await centered(row(page, 'Brook mill'))
  await lift(page, row(page, 'Brook mill'))
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await expect(page.locator('.lifted')).toHaveCount(0)
  await page.mouse.up()
  await expect(manage(page).getByText(OFFLINE)).toBeVisible()
  await expect(manage(page).getByText(MOVE_NOTE)).toHaveCount(0)
  await expect(row(page, 'Brook mill')).not.toHaveAttribute('data-drag')
  await expect(row(page, 'Brook mill')).not.toHaveAttribute('tabindex')
  await expect(manage(page).getByRole('button', { name: 'Archive Brook mill' })).toBeDisabled()
  await expect(manage(page).getByRole('button', { name: 'Archive Brook mill' })).toHaveAttribute('title', OFFLINE)
  await expect(manage(page).getByRole('button', { name: 'Delete Brook mill…' })).toHaveAttribute('title', OFFLINE)
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await expect(manage(page).getByText(MOVE_NOTE)).toBeVisible()
  await expect(row(page, 'Brook mill')).toHaveAttribute('data-drag', '')
  expect(sent).toHaveLength(2)
  expect(problems).toEqual([])
})

test('managers archive, restore and delete projects there, asked first; guests can’t open it', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const WORD = 'Canal'
  const lock = await project(o, 'Canal lock', 'CNLL')
  const pond = await project(o, 'Canal pond', 'CNLP')
  const ford = await project(o, 'Canal ford', 'CNLF')
  await call(o, 'POST', `/projects/${ford.id}/archive`)
  const bea = await join(o, playwright, baseURL!, {
    name: 'Bea Bystander',
    email: 'bea.bystander@example.com',
    role: 'guest',
    projects: [{ project_id: lock.id, role: 'editor' }],
  })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.keyboard.press('Shift+P')
  await expect(manage(page)).toBeVisible()
  await expect(ours(archived(page), WORD)).toHaveText([/Canal ford\s*CNLF/])
  await expect(manage(page).getByText('Archived projects show here.')).toHaveCount(0)

  // Archived, a project moves to the Archived list, and the keyboard goes to Restore, which brings
  // it back to its place.
  await manage(page).getByRole('button', { name: 'Archive Canal lock' }).click()
  await expect(ours(active(page), WORD)).toHaveText([/Canal pond/])
  await expect(ours(archived(page), WORD)).toHaveText([/Canal lock/, /Canal ford/])
  const restore = manage(page).getByRole('button', { name: 'Restore Canal lock' })
  await expect(restore).toBeFocused()
  await expect(sidebar(page).getByRole('link', { name: /^Canal lock/ })).toContainText('archived')
  await expect
    .poll(
      async () =>
        (await call<ProjectRecord[]>(o, 'GET', `/workspaces/${o.ws}/projects`)).find((p) => p.id === lock.id)
          ?.archived_at,
    )
    .not.toBeNull()
  await restore.press('Enter')
  await expect(ours(active(page), WORD)).toHaveText([/Canal lock/, /Canal pond/])
  await expect(manage(page).getByRole('button', { name: 'Archive Canal lock' })).toBeFocused()
  await expect(sidebar(page).getByRole('link', { name: /^Canal lock/ })).not.toContainText('archived')

  // Delete asks first, in place of the list; Cancel goes back to it, the keyboard on the same
  // button.
  const trash = manage(page).getByRole('button', { name: 'Delete Canal ford…' })
  await expect(trash).toHaveAttribute('title', 'Delete…')
  await trash.click()
  const ask = page.getByRole('dialog', { name: 'Delete “Canal ford”?' })
  await expect(ask).toBeVisible()
  await expect(ask).toContainText(DELETE_NOTE)
  await expect(manage(page)).toHaveCount(0)
  await ask.getByRole('button', { name: 'Cancel' }).click()
  await expect(manage(page)).toBeVisible()
  await expect(trash).toBeFocused()
  // Escape too.
  await trash.press('Enter')
  await expect(ask).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(manage(page)).toBeVisible()
  await expect(trash).toBeFocused()
  // Delete Project deletes it, for everyone, and the list shows again.
  await trash.click()
  await ask.getByRole('button', { name: 'Delete Project' }).click()
  await expect(manage(page)).toBeVisible()
  await expect(ours(archived(page), WORD)).toHaveCount(0)
  await expect.poll(async () => (await o.api.get(`/api/v1/projects/${ford.id}/snapshot`)).status()).toBe(404)
  await expect(sidebar(page).getByRole('link', { name: /^Canal ford/ })).toHaveCount(0)

  // Someone else deletes the project being asked about: the question goes, and the list shows.
  await manage(page).getByRole('button', { name: 'Delete Canal pond…' }).click()
  await expect(page.getByRole('dialog', { name: 'Delete “Canal pond”?' })).toBeVisible()
  await call(o, 'DELETE', `/projects/${pond.id}`)
  await expect(manage(page)).toBeVisible()
  await expect(ours(active(page), WORD)).toHaveText([/Canal lock/])
  await manage(page).getByRole('button', { name: 'Done' }).click()
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // A guest has no order of projects to change: the key does nothing, the menu item is off, and
  // Cmd-K leaves it out.
  const guest = await signedIn(browser, bea.email)
  await guest.keyboard.press('Shift+P')
  await frames(guest)
  await expect(guest.getByRole('dialog')).toHaveCount(0)
  await sidebar(guest).getByRole('button', { name: 'Acme', exact: true }).click()
  await expect(guest.getByRole('menuitem', { name: /^Manage Projects…/ })).toHaveAttribute('aria-disabled', 'true')
  await guest.keyboard.press('Escape')
  await guest.keyboard.press('ControlOrMeta+k')
  await guest.keyboard.type('manage')
  await expect(guest.getByRole('listbox', { name: 'Results' }).getByRole('option')).toHaveCount(0)
  expect(problems).toEqual([])
})

test('a project deleted from the Project menu while on screen gives way to Home; others see it gone', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  await project(o, 'Delta spring', 'DLTS')
  const sally = await join(o, playwright, baseURL!, { name: 'Sally Springer', email: 'sally.springer@example.com' })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const other = await signedIn(browser, sally.email)
  for (const p of [page, other]) {
    await p.goto('/w/acme/p/DLTS')
    await expect(p.getByRole('heading', { level: 1, name: 'Delta spring' })).toBeVisible()
  }

  // Archive Project and Restore Project, by their keys, say what they do in the menu.
  await page.keyboard.press('Alt+Shift+A')
  await expect(page.getByRole('main').getByText('Archived: read-only', { exact: true })).toBeVisible()
  await expect(other.getByRole('main').getByText('Archived: read-only', { exact: true })).toBeVisible()
  await sidebar(page).getByRole('button', { name: 'Acme', exact: true }).click()
  await expect(page.getByRole('menuitem', { name: /^Restore Project/ })).toBeVisible()
  await page.getByRole('menuitem', { name: /^Restore Project/ }).click()
  await expect(page.getByRole('main').getByText('Archived: read-only', { exact: true })).toHaveCount(0)

  // Offline, Delete Project waits; online, it deletes the project and the page goes Home.
  await page.keyboard.press('Alt+Shift+D')
  const ask = page.getByRole('dialog', { name: 'Delete “Delta spring”?' })
  await expect(ask).toBeVisible()
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await expect(ask.getByRole('button', { name: 'Delete Project' })).toBeDisabled()
  await expect(ask.getByRole('button', { name: 'Delete Project' })).toHaveAttribute('title', OFFLINE)
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await ask.getByRole('button', { name: 'Delete Project' }).click()
  await expect(page).toHaveURL('/w/acme')
  await expect(greeting(page)).toBeVisible()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(sidebar(page).getByRole('link', { name: /^Delta spring/ })).toHaveCount(0)
  // Sally had it open: it isn't there any more.
  await expect(other.getByRole('heading', { level: 1, name: 'Not found' })).toBeVisible()
  await expect(sidebar(other).getByRole('link', { name: /^Delta spring/ })).toHaveCount(0)
  expect(problems).toEqual([])
})
