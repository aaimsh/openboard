// M6's Import: an OpenBoard export file, picked in the browser's own file picker from Settings' Data
// or File > Import… (the owner's and admins'), merged into the workspace or replacing every project in
// it (asked twice), with who sees the projects it makes. Everyone's workspace reloads once it is in;
// the dialog says what came in, or why the server refused it, and a toast says so once it is closed.
import { expect, test, type FileChooser, type Page, type Route } from '@playwright/test'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import type { ImportSummary } from '../../src/lib/types/ImportSummary.ts'
import { isolated } from '../../src/lib/state/text.ts'
import type { ProjectRecord } from '../../src/lib/types/ProjectRecord.ts'
import { call, owner } from './owner.ts'
import { OWNER } from './people.ts'
import { connection, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1400, height: 900 } })

const OFFLINE = 'Offline: nothing can be changed until the connection is back.'
const EXPORTED = Date.UTC(2026, 10, 30, 9)

/** A project as an OpenBoard export file: its lanes and a work item to do. */
function harbor(version = 8) {
  const p = 'hrbr-project'
  const lane = (id: string, name: string, status: string, sort_order: number) => ({
    id,
    project_id: p,
    name,
    status,
    sort_order,
  })
  return {
    format: 'openboard',
    version,
    exported_at: EXPORTED,
    projects: [{ id: p, name: 'Harbor freight', key: 'HRBR' }],
    lanes: [
      lane('hrbr-backlog', 'Backlog', 'backlog', 0),
      lane('hrbr-todo', 'To Do', 'todo', 1),
      lane('hrbr-doing', 'In Progress', 'doing', 2),
      lane('hrbr-done', 'Done', 'done', 3),
    ],
    labels: [],
    modules: [],
    tasks: [
      {
        id: 'hrbr-task-1',
        project_id: p,
        lane_id: 'hrbr-todo',
        number: 1,
        title: 'Unload crates',
        status: 'todo',
        sort_order: 1,
        created_at: EXPORTED,
      },
    ],
  }
}

/** A small file to pick, as the browser's file picker gives it. */
const json = (name: string, file: unknown) => ({
  name,
  mimeType: 'application/json',
  buffer: Buffer.from(JSON.stringify(file)),
})

/** Opens the browser's file picker by `opening`, and picks `file` there. */
async function pick(page: Page, opening: () => Promise<void>, file: Parameters<FileChooser['setFiles']>[0]) {
  const chooser = page.waitForEvent('filechooser')
  await opening()
  await (await chooser).setFiles(file)
}

/** An import's answer, made up: nothing else came in. */
function summary(counts: Partial<ImportSummary>): ImportSummary {
  return {
    projects: 0,
    lanes: 0,
    labels: 0,
    modules: 0,
    tasks: 0,
    history: 0,
    pins: 0,
    skipped_cycles: 0,
    skipped_pins: 0,
    renumbered: 0,
    ...counts,
  }
}

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const toast = (page: Page, text: string) => page.locator('#toasts').getByRole('button', { name: text, exact: true })
const dataHeading = (page: Page) => page.getByRole('heading', { level: 2, name: 'Data' })
const importButton = (page: Page) => page.getByRole('main').getByRole('button', { name: 'Import…' })

test('the owner merges an export file from Settings, its projects private: everyone’s workspace reloads, and members don’t see them', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const opal = await join(o, playwright, baseURL!, { name: 'Opal Oarsman', email: 'opal.oarsman@example.com' })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const mine = await signedIn(browser, OWNER.email)
  const theirs = await signedIn(browser, opal.email)
  const sent: string[] = []
  page.on('request', (r) => {
    if (/\/import$/.test(new URL(r.url()).pathname)) sent.push(new URL(r.url()).search)
  })

  // Settings' Data: Import… opens the browser's file picker; the file picked opens its dialog.
  await page.goto('/w/acme/settings')
  await expect(dataHeading(page)).toBeVisible()
  await expect(
    page.getByText(
      'An export file from OpenBoard for Mac or another workspace: merged into this workspace, or replacing every project in it, for everyone.',
    ),
  ).toBeVisible()
  await pick(page, () => importButton(page).click(), json('harbor.json', harbor()))
  const asked = page.getByRole('dialog', { name: 'Import “harbor.json”?' })
  await expect(asked).toContainText(
    "Merge adds the file's projects and work items to this workspace, and updates the ones an earlier import of this file brought in. Replace All deletes every project in the workspace first.",
  )
  const choice = asked.getByRole('radiogroup', { name: 'New projects are' })
  const open = choice.getByRole('radio', { name: 'Open: every member' })
  const closed = choice.getByRole('radio', { name: 'Private: only people you add' })
  await expect(open).toBeChecked()
  await expect(open, 'the keyboard starts on who sees them').toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(closed).toBeChecked()
  await expect(asked.getByRole('alert')).toHaveCount(0)

  // Merge: the dialog says what came in, and everyone's workspace reloads, the owner's other
  // browser's too; a member reloads without it.
  const reloaded = theirs.waitForResponse((r) => r.url().endsWith(`/api/v1/workspaces/${o.ws}/snapshot`))
  await asked.getByRole('button', { name: 'Merge' }).click()
  const done = page.getByRole('dialog', { name: 'Import complete' })
  await expect(done).toContainText('Imported 1 project and 1 work item.')
  await expect(done).toContainText('The workspace reloads for everyone who has it open.')
  await expect(done.getByRole('button', { name: 'Done' })).toBeFocused()
  expect(sent).toEqual(['?mode=merge&visibility=private'])
  const made = (await call<ProjectRecord[]>(o, 'GET', `/workspaces/${o.ws}/projects`)).find(
    (p) => p.name === 'Harbor freight',
  )
  expect(made?.visibility).toBe('private')
  for (const p of [page, mine]) {
    await expect(sidebar(p).getByRole('link', { name: /^Harbor freight/ })).toBeVisible()
  }
  await reloaded
  await expect(sidebar(theirs).getByRole('link', { name: /^Harbor freight/ })).toHaveCount(0)
  await sidebar(mine)
    .getByRole('link', { name: /^Harbor freight/ })
    .click()
  await expect(mine.getByRole('heading', { level: 1, name: 'Harbor freight' })).toBeVisible()
  await expect(mine.getByRole('main').getByText('Unload crates', { exact: true })).toBeVisible()

  // Done gives the keyboard back to Import….
  await page.keyboard.press('Enter')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(importButton(page)).toBeFocused()

  // Offline, Import… says why it can't, and opens no picker.
  let pickers = 0
  page.on('filechooser', () => pickers++)
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await importButton(page).click()
  await expect(toast(page, OFFLINE)).toBeVisible()
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  expect(pickers).toBe(0)

  // A member has no Data.
  await theirs.goto('/w/acme/settings')
  await expect(theirs.getByRole('heading', { level: 1, name: 'Settings' })).toBeVisible()
  await expect(theirs.getByRole('heading', { level: 2, name: 'Appearance' })).toBeVisible()
  await expect(dataHeading(theirs)).toHaveCount(0)

  expect(problems).toEqual([])
})

test('File > Import… by its key: the server’s refusal shows in the dialog, Replace All asks again, and an answer after it closed comes as a toast', async ({
  browser,
}) => {
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page, [401, 422])
  const importKey = () => page.keyboard.press('Alt+Shift+O')

  // A file the server won't take: why shows in the dialog, and Merge has the keyboard again.
  await pick(page, importKey, json('newer.json', harbor(99)))
  const newer = page.getByRole('dialog', { name: 'Import “newer.json”?' })
  await newer.getByRole('button', { name: 'Merge' }).click()
  await expect(newer.getByRole('alert')).toHaveText('This file was exported by a newer OpenBoard (format version 99).')
  await expect(newer.getByRole('button', { name: 'Merge' })).toBeFocused()
  await newer.getByRole('button', { name: 'Cancel' }).click()
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // From here on the server is never asked (Replace All would delete every project the other tests
  // made): the page gets made-up answers.
  const asks: { search: string; file: unknown }[] = []
  let answer = (route: Route) =>
    route.fulfill({
      json: summary({ projects: 1, tasks: 1, skipped_cycles: 2, skipped_pins: 1, renumbered: 3 }),
    })
  await page.route(/\/api\/v1\/workspaces\/[^/]+\/import\?/, (route) => {
    asks.push({ search: new URL(route.request().url()).search, file: route.request().postDataJSON() })
    return answer(route)
  })

  // Replace All asks again, the keyboard on Go Back; back, it is on Replace All….
  await pick(page, importKey, json('harbor.json', harbor()))
  const asked = page.getByRole('dialog', { name: 'Import “harbor.json”?' })
  await expect(asked.getByRole('alert'), 'an earlier file’s refusal is gone').toHaveCount(0)
  await asked.getByRole('button', { name: 'Replace All…' }).click()
  const replace = page.getByRole('dialog', { name: 'Replace every project in Acme?' })
  await expect(replace).toContainText(
    "Replace All deletes every project in the workspace, with its work items, pages and channel, for everyone, and then imports the file. You can't undo this.",
  )
  await expect(replace.getByRole('button', { name: 'Go Back' })).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(asked.getByRole('button', { name: 'Replace All…' })).toBeFocused()
  expect(asks).toEqual([])
  await page.keyboard.press('Enter')
  await replace.getByRole('button', { name: 'Delete All and Import' }).click()
  const done = page.getByRole('dialog', { name: 'Import complete' })
  await expect(done.getByText(/^Imported/)).toHaveText(
    "Imported 1 project and 1 work item. Cycles aren't part of OpenBoard Online: 2 were left out. 1 pin was left out. 3 work items got new numbers: theirs were taken.",
  )
  expect(asks).toEqual([{ search: '?mode=replace&visibility=open', file: harbor() }])
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // While it is on its way, the dialog says so and sends nothing more; closed then, the answer
  // comes as a toast.
  let release!: () => void
  const held = new Promise<void>((resolve) => (release = resolve))
  answer = async (route) => {
    await held
    await route.fulfill({ json: summary({ projects: 1, tasks: 1 }) })
  }
  await pick(page, importKey, json('harbor.json', harbor()))
  await asked.getByRole('button', { name: 'Merge' }).click()
  const working = asked.getByRole('status')
  await expect(working).toHaveText('Importing… The workspace reloads for everyone when it is done.')
  await expect(working).toBeFocused()
  await expect(asked.getByRole('radio', { name: 'Open: every member' })).toBeDisabled()
  await expect(asked.getByRole('radio', { name: 'Private: only people you add' })).toBeDisabled()
  for (const name of ['Cancel', 'Replace All…', 'Merge']) {
    await expect(asked.getByRole('button', { name })).toHaveCount(0)
  }
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  release()
  await expect(toast(page, 'Imported 1 project and 1 work item.')).toBeVisible()
  expect(asks).toHaveLength(2)
  expect(asks[1]!.search).toBe('?mode=merge&visibility=open')

  // What isn't an export file, or is more than the server takes, is refused before any dialog.
  await pick(page, importKey, { name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('Milk, eggs') })
  await expect(toast(page, `“${isolated('notes.txt')}” isn't an OpenBoard export file.`)).toBeVisible()
  // (Large files are picked from disk: Chromium picks nothing from a path with the test's title in
  // it, which has letters beyond ASCII.)
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ob-import-'))
  try {
    const big = path.join(dir, 'big.json')
    fs.writeFileSync(big, JSON.stringify({ ...harbor(), padding: 'x'.repeat(20 * 2 ** 20) }))
    await pick(page, importKey, big)
    const tooLarge = (name: string) =>
      `“${isolated(name)}” is too large to import: the server takes files of up to 20 MB.`
    await expect(toast(page, tooLarge('big.json'))).toBeVisible()
    // One five times that isn't even read (read, its zeros wouldn't be an export file either).
    const huge = path.join(dir, 'huge.json')
    fs.closeSync(fs.openSync(huge, 'w'))
    fs.truncateSync(huge, 5 * 20 * 2 ** 20 + 1)
    await pick(page, importKey, huge)
    await expect(toast(page, tooLarge('huge.json'))).toBeVisible()
  } finally {
    fs.rmSync(dir, { recursive: true, force: true })
  }
  await expect(page.getByRole('dialog')).toHaveCount(0)
  expect(asks).toHaveLength(2)

  // Offline, nothing is sent, and Import… opens no picker.
  answer = (route) => route.fulfill({ json: summary({ projects: 1 }) })
  await pick(page, importKey, json('harbor.json', harbor()))
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  for (const name of ['Replace All…', 'Merge']) {
    await expect(asked.getByRole('button', { name })).toBeDisabled()
    await expect(asked.getByRole('button', { name })).toHaveAttribute('title', OFFLINE)
  }
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  await asked.getByRole('button', { name: 'Replace All…' }).click()
  await page.context().setOffline(true)
  await expect(replace.getByRole('button', { name: 'Delete All and Import' })).toBeDisabled()
  await expect(replace.getByRole('button', { name: 'Delete All and Import' })).toHaveAttribute('title', OFFLINE)
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  let pickers = 0
  page.on('filechooser', () => pickers++)
  await importKey()
  await expect(toast(page, OFFLINE)).toBeVisible()
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  expect(pickers).toBe(0)
  expect(asks).toHaveLength(2)

  expect(problems).toEqual([])
})

test('an admin imports too, until the owner makes them a member while they pick a file', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const wade = await join(o, playwright, baseURL!, {
    name: 'Wade Wharfman',
    email: 'wade.wharfman@example.com',
    role: 'admin',
  })
  const page = await signedIn(browser, wade.email)
  const problems = await watch(page)
  let sent = 0
  page.on('request', (r) => {
    if (/\/import$/.test(new URL(r.url()).pathname)) sent++
  })
  await page.goto('/w/acme/settings')
  await expect(dataHeading(page)).toBeVisible()
  await pick(
    page,
    async () => {
      await importButton(page).click()
      await call(o, 'PATCH', `/workspaces/${o.ws}/members/${wade.id}`, { role: 'member' })
      await expect(dataHeading(page)).toHaveCount(0)
    },
    json('harbor.json', harbor()),
  )
  await expect(toast(page, "Only the workspace's owner and admins can import.")).toBeVisible()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  expect(sent).toBe(0)

  expect(problems).toEqual([])
})
