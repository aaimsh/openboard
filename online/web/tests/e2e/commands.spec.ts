// Every action has its menu item, its shortcut and its place in Cmd-K: the table in
// src/lib/actions.ts makes all three, and the first test runs every action of it each way. Then
// Cmd-K's search, the keys' manners (not while writing, not over a dialog, offline, for viewers),
// and the menus by keyboard.
import { expect, test, type FileChooser, type Locator, type Page } from '@playwright/test'
import { ACTIONS, type ActionId } from '../../src/lib/actions.ts'
import { parseShortcut, shortcutText } from '../../src/lib/keys.ts'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import type { ProjectBundle } from '../../src/lib/types/ProjectBundle.ts'
import { call, owner } from './owner.ts'
import { OWNER, WORKSPACE } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { connection, greeting, join, signIn, signedIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1600, height: 900 } })

/** The page draws shortcuts for its own system: a Mac's ⌘K, Ctrl+K elsewhere. */
const MAC = process.platform === 'darwin'
const OFFLINE = 'Offline: nothing can be changed until the connection is back.'

/** A shortcut as Playwright presses it, one press at a time. */
function presses(keys: string): string[] {
  return parseShortcut(keys).map((c) =>
    [c.mod && 'ControlOrMeta', c.alt && 'Alt', c.shift && 'Shift', c.shift ? c.key.toUpperCase() : c.key]
      .filter(Boolean)
      .join('+'),
  )
}

async function press(page: Page, keys: string) {
  for (const p of presses(keys)) await page.keyboard.press(p)
}

const workspaceMenu = (page: Page) =>
  page.getByRole('navigation', { name: 'Workspace' }).getByRole('button', { name: WORKSPACE, exact: true })
const palette = (page: Page) => page.getByRole('combobox', { name: 'Search' })
const options = (page: Page) => page.getByRole('listbox', { name: 'Results' }).getByRole('option')
/** A menu item or a Cmd-K row by its name, whatever key it shows ("Members" is not "Members & Access"). */
const named = (items: Locator, name: string) => items.filter({ has: items.page().getByText(name, { exact: true }) })
const sheet = (page: Page) => page.getByRole('dialog', { name: /^CMDS-1 / })

/** Waits for the page to draw what the last event changed. */
const drawn = (page: Page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(done)))

/** Opens an address, and waits until the page can take keys there. */
async function at(page: Page, address: string) {
  const url = new URL(page.url())
  if (url.pathname + url.search !== address) {
    await page.goto(address)
    await expect(connection(page)).toContainText('Connected')
  }
  if (address.includes('?item=')) await expect(sheet(page)).toBeVisible()
  else await expect(page.getByRole('main')).not.toHaveAttribute('inert')
  // A channel's composer has the keyboard when the channel opens, and single keys wait while it
  // writes: they are pressed with the keyboard elsewhere.
  if (address.includes('/c/')) {
    await expect(page.getByRole('textbox', { name: /^Message / })).toBeEnabled()
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
  }
}

test('every action has its menu item, which shows its shortcut, its shortcut, and its place in Cmd-K', async ({
  browser,
  playwright,
  baseURL,
}) => {
  test.setTimeout(240_000)
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Commands', 'CMDS')
  const ln = await lanes(o, p)
  await task(o, p, { title: 'Ship it', lane_id: ln.todo })
  const room = await call<ChannelRecord>(o, 'POST', `/workspaces/${o.ws}/channels`, {
    kind: 'private',
    name: 'cmds-room',
  })
  const notes = await call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, {
    project_id: p.id,
    title: 'Command notes',
    content: 'What each command does.',
  })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  // Import… opens the browser's own file picker, which the test answers.
  const choosers: FileChooser[] = []
  page.on('filechooser', (chooser) => choosers.push(chooser))

  const board = '/w/acme/p/CMDS'
  const item = `${board}?item=CMDS-1`
  const channel = `/w/acme/c/${room.id}`
  const doc = `/w/acme/d/${notes.id}`
  const url = (path: string) => new RegExp(`${path}$`)
  const main = (page: Page) => page.getByRole('main')

  // Where each action is tried, and what shows that it ran (and puts the page back as it was).
  let pinned = false
  let archived = false
  let viewing = false
  let shelved = false
  let listed = false
  const CHECKS: Record<ActionId, { from: string; ran: (page: Page) => Promise<void> }> = {
    'new-task': {
      from: board,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'New work item in Commands' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    'new-project': {
      from: board,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'New project' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    // A new page in the project, open with its title chosen to type over.
    'new-page': {
      from: board,
      ran: async (page) => {
        await expect(page).toHaveURL(/\/w\/acme\/d\/[0-9a-f-]{36}$/)
        const title = main(page).getByRole('textbox', { name: 'Page title' })
        await expect(title).toBeFocused()
        await expect(title).toHaveValue('Untitled')
        expect(await title.evaluate((t: HTMLInputElement) => [t.selectionStart, t.selectionEnd])).toEqual([0, 8])
        await expect(main(page).locator('.place')).toHaveText('Commands ›')
      },
    },
    'new-channel': {
      from: board,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'New channel' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    'new-dm': {
      from: board,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'New message' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    invite: {
      from: board,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'Invite people' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    // The browser's file picker opens; nothing picked, nothing happens.
    import: {
      from: board,
      ran: async (page) => {
        await expect.poll(() => choosers.length).toBe(1)
        await choosers.shift()!.setFiles([])
        await drawn(page)
        await expect(page.getByRole('dialog')).toHaveCount(0)
      },
    },
    search: {
      from: board,
      ran: async (page) => {
        await expect(palette(page)).toBeFocused()
        await page.keyboard.press('Escape')
        await expect(palette(page)).toHaveCount(0)
      },
    },
    home: { from: board, ran: (page) => expect(page).toHaveURL(url('/w/acme')) },
    assigned: { from: board, ran: (page) => expect(page).toHaveURL(url('/w/acme/assigned')) },
    pinned: { from: board, ran: (page) => expect(page).toHaveURL(url('/w/acme/pinned')) },
    members: { from: board, ran: (page) => expect(page).toHaveURL(url('/w/acme/members')) },
    invites: { from: board, ran: (page) => expect(page).toHaveURL(url('/w/acme/invites')) },
    audit: { from: board, ran: (page) => expect(page).toHaveURL(url('/w/acme/audit')) },
    board: { from: `${board}/archive`, ran: (page) => expect(page).toHaveURL(url(board)) },
    overview: { from: board, ran: (page) => expect(page).toHaveURL(url(`${board}/overview`)) },
    docs: { from: board, ran: (page) => expect(page).toHaveURL(url(`${board}/docs`)) },
    archive: { from: board, ran: (page) => expect(page).toHaveURL(url(`${board}/archive`)) },
    labels: { from: board, ran: (page) => expect(page).toHaveURL(url(`${board}/labels`)) },
    access: { from: board, ran: (page) => expect(page).toHaveURL(url(`${board}/access`)) },
    // The board shows the other way: the List, a section per lane, or Kanban again.
    layout: {
      from: board,
      ran: async (page) => {
        listed = !listed
        await expect(main(page).locator('.list')).toHaveCount(listed ? 1 : 0)
        await expect(main(page).locator('.board')).toHaveCount(listed ? 0 : 1)
      },
    },
    'project-settings': {
      from: board,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'Project Settings' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    // From one of the project's pages, on its board: the picker opens under its icon.
    'change-icon': {
      from: doc,
      ran: async (page) => {
        await expect(page).toHaveURL(url(board))
        await expect(page.getByRole('dialog', { name: 'Change Icon' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    'edit-theme': {
      from: board,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'Edit Theme' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    'manage-projects': {
      from: board,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'Manage Projects' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    // Archived, as its header says, once the server has it; then restored for what follows.
    'archive-project': {
      from: board,
      ran: async (page) => {
        const chip = main(page).getByText('Archived: read-only', { exact: true })
        await expect(chip).toBeVisible()
        const archivedAt = async () =>
          (await call<ProjectBundle>(o, 'GET', `/projects/${p.id}/snapshot`)).project.archived_at
        await expect.poll(archivedAt).not.toBeNull()
        await call(o, 'POST', `/projects/${p.id}/unarchive`)
        await expect(chip).toHaveCount(0)
      },
    },
    // Asked first; Cancel keeps it.
    'delete-project': {
      from: board,
      ran: async (page) => {
        const asked = page.getByRole('dialog', { name: 'Delete “Commands”?' })
        await expect(asked).toBeVisible()
        await asked.getByRole('button', { name: 'Cancel' }).click()
        await expect(asked).toHaveCount(0)
      },
    },
    pin: {
      from: item,
      ran: async (page) => {
        pinned = !pinned
        const button = sheet(page).getByRole('button', { name: pinned ? 'Unpin' : 'Pin', exact: true })
        // Enabled once the server has made the pin, so it can be taken away again.
        await expect(button).toBeEnabled()
        await expect.poll(() => call<unknown[]>(o, 'GET', `/projects/${p.id}/pins`)).toHaveLength(pinned ? 1 : 0)
      },
    },
    'archive-task': {
      from: item,
      ran: async (page) => {
        archived = !archived
        // The sheet's top bar says it, not its History (which keeps the word once it was archived).
        await expect(sheet(page).locator('.sh').getByText('Archived', { exact: true })).toHaveCount(archived ? 1 : 0)
        const button = archived ? 'Restore' : 'Archive'
        await expect(sheet(page).getByRole('button', { name: button, exact: true })).toBeEnabled()
      },
    },
    'channel-members': {
      from: channel,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'Members of #cmds-room' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    'edit-channel': {
      from: channel,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'Edit channel' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    'edit-page': {
      from: doc,
      ran: async (page) => {
        viewing = !viewing
        const view = main(page).getByRole('button', { name: 'View', exact: true })
        await expect(view).toHaveAttribute('aria-pressed', String(viewing))
        await expect(main(page).getByRole('textbox', { name: 'Page title' })).toHaveCount(viewing ? 0 : 1)
      },
    },
    'page-history': {
      from: doc,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'History of Command notes' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    'move-page': {
      from: doc,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'Move Command notes' })).toBeVisible()
        await page.keyboard.press('Escape')
      },
    },
    'archive-page': {
      from: doc,
      ran: async (page) => {
        shelved = !shelved
        await expect(main(page).getByText('Archived: read-only', { exact: true })).toHaveCount(shelved ? 1 : 0)
        const button = shelved ? 'Restore' : 'Archive'
        await expect(main(page).getByRole('button', { name: button, exact: true })).toBeEnabled()
      },
    },
    // From Home: on a project's tabs and pages, its managers' Project Settings… has the words too, and
    // comes first (the Project menu is before the Account menu).
    settings: { from: '/w/acme', ran: (page) => expect(page).toHaveURL(url('/w/acme/settings')) },
    account: { from: board, ran: (page) => expect(page).toHaveURL(url('/w/acme/account')) },
    // Over Account, which lists the tokens.
    'new-api-token': {
      from: board,
      ran: async (page) => {
        await expect(page.getByRole('dialog', { name: 'New API Token' })).toBeVisible()
        await expect(page).toHaveURL(url('/w/acme/account'))
        await page.keyboard.press('Escape')
      },
    },
    'sign-out': {
      from: '/w/acme',
      ran: async (page) => {
        await expect(page.getByRole('heading', { level: 1, name: 'Sign in' })).toBeVisible()
        await signIn(page, OWNER.email)
        await expect(connection(page)).toContainText('Connected')
      },
    },
  }
  expect(Object.keys(CHECKS).sort(), 'every action is tried').toEqual(ACTIONS.map((a) => a.id).sort())

  for (const a of ACTIONS) {
    const check = CHECKS[a.id]
    await test.step(`${a.name}: its menu item`, async () => {
      await at(page, check.from)
      let entry
      if (a.menu === 'Work Item') {
        await sheet(page).getByRole('button', { name: 'Work item actions' }).click()
        entry = page.getByRole('menuitem').filter({ hasText: a.id === 'pin' ? /^(Pin|Unpin)/ : /^(Archive|Restore)/ })
      } else {
        await workspaceMenu(page).click()
        // The Page menu's says what it does now.
        const now =
          a.id === 'edit-page'
            ? /^(Edit|View) Page/
            : a.id === 'archive-page'
              ? /^(Archive|Restore) Page/
              : a.id === 'layout'
                ? /^Show as (List|Kanban)/
                : a.id === 'archive-project'
                  ? /^(Archive|Restore) Project/
                  : null
        entry =
          now === null ? named(page.getByRole('menuitem'), a.name) : page.getByRole('menuitem').filter({ hasText: now })
      }
      for (const cap of shortcutText(a.keys[0]!, MAC)) {
        await expect(entry.locator('kbd', { hasText: cap })).toHaveCount(1)
      }
      await entry.click()
      await expect(page.getByRole('menu')).toHaveCount(0)
      await check.ran(page)
    })
    for (const keys of a.keys) {
      await test.step(`${a.name}: ${keys}`, async () => {
        await at(page, check.from)
        await press(page, keys)
        await check.ran(page)
      })
    }
    await test.step(`${a.name}: Cmd-K`, async () => {
      await at(page, check.from)
      await page.keyboard.press('ControlOrMeta+k')
      await expect(palette(page)).toBeFocused()
      if (!a.palette) {
        await page.keyboard.type(a.name.replace('…', ''))
        await expect(options(page).filter({ hasText: a.name }), 'Search is Cmd-K itself').toHaveCount(0)
        await page.keyboard.press('Escape')
        return
      }
      // What Cmd-K says where the page behind it can't be seen.
      const said: Partial<Record<ActionId, string>> = {
        'new-task': 'New Work Item in Commands',
        'new-page': 'New Page in Commands',
        'edit-page': `${viewing ? 'Edit' : 'View'} Page`,
        'archive-page': `${shelved ? 'Restore' : 'Archive'} Page`,
        layout: `Show as ${listed ? 'Kanban' : 'List'}`,
        'project-settings': 'Project Settings for Commands',
        'change-icon': 'Change Icon of Commands',
        'edit-theme': 'Edit Theme of Commands',
        'archive-project': 'Archive Commands',
        'delete-project': 'Delete Commands',
        pin: `${pinned ? 'Unpin' : 'Pin'} CMDS-1`,
        'archive-task': `${archived ? 'Restore' : 'Archive'} CMDS-1`,
        'channel-members': 'Members of #cmds-room',
        'edit-channel': 'Edit #cmds-room',
      }
      const words = said[a.id] ?? a.name
      await page.keyboard.type(words)
      await expect(options(page).first()).toContainText(words)
      await page.keyboard.press('Enter')
      await check.ran(page)
    })
  }
  expect(problems).toEqual([])
})

test('Cmd-K finds the work items, projects and modules the person can see, in any script, and opens them', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Palette Place', 'PALT')
  const ln = await lanes(o, p)
  await task(o, p, { title: 'إطلاق النسخة الأولى', lane_id: ln.todo })
  await task(o, p, { title: 'Quiet second item', lane_id: ln.todo })
  await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'Liftoff' })
  const hidden = await project(o, 'Palette Hidden', 'PHID', 'private')
  await task(o, hidden, { title: 'Quiet hidden item', lane_id: (await lanes(o, hidden)).todo })
  await join(o, playwright, baseURL!, {
    name: 'Pia Palette',
    email: 'pia.palette@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'editor' }],
  })
  const page = await signedIn(browser, 'pia.palette@example.com')
  const problems = await watch(page)
  await at(page, '/w/acme/p/PALT')

  // From the board: the field has the keyboard, and the commands that make sense here are listed.
  const newItem = page.getByRole('button', { name: 'New work item' })
  await newItem.focus()
  await page.keyboard.press('ControlOrMeta+k')
  await expect(palette(page)).toBeFocused()
  await expect(options(page)).toHaveText([
    /^\s*New Work Item in Palette Place…/,
    /^\s*New Page in Palette Place/,
    /^\s*New Direct Message…/,
    /^\s*Go to Home/,
    /^\s*Show Work Assigned to Me/,
    /^\s*Show Pinned/,
    /^\s*Board/,
    /^\s*Overview/,
    /^\s*Docs/,
    /^\s*Archive/,
    /^\s*Labels and Modules/,
    /^\s*Members & Access/,
    /^\s*Show as List/,
    /^\s*Settings…/,
    /^\s*Account…/,
    /^\s*New API Token…/,
    /^\s*Sign Out/,
  ])
  await page.keyboard.press('Escape')
  await expect(palette(page)).toHaveCount(0)
  await expect(newItem, 'Esc gives the keyboard back').toBeFocused()

  // Words in any case; nothing from a project the guest can't see.
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('QUIET')
  await expect(options(page)).toHaveCount(1)
  await expect(options(page).first()).toContainText('PALT-2')
  await expect(options(page).first()).toContainText('Quiet second item')
  // Arabic without its hamza and with ه for ة; an id in Arabic-Indic digits.
  await palette(page).fill('اطلاق النسخه')
  await expect(options(page)).toHaveCount(1)
  await expect(options(page).first()).toContainText('إطلاق النسخة الأولى')
  await palette(page).fill('palt-١')
  await expect(options(page)).toHaveCount(1)
  await expect(options(page).first()).toContainText('PALT-1')
  await palette(page).fill('palette hidden')
  await expect(options(page)).toHaveCount(0)
  await expect(page.getByText('Nothing you can see matches.')).toBeVisible()

  // ↑↓ go round, and the chosen row stays in sight when the list is taller than its box; typing
  // starts again at the top.
  await page.setViewportSize({ width: 1600, height: 400 })
  await palette(page).fill('e')
  expect(await options(page).count()).toBeGreaterThan(2)
  await expect(options(page).first()).toHaveAttribute('aria-selected', 'true')
  await expect(options(page).last()).not.toBeInViewport()
  await page.keyboard.press('ArrowUp')
  await expect(options(page).last()).toHaveAttribute('aria-selected', 'true')
  await expect(options(page).last()).toBeInViewport()
  await expect(palette(page)).toHaveAttribute('aria-activedescendant', (await options(page).last().getAttribute('id'))!)
  await page.keyboard.press('ArrowDown')
  await expect(options(page).first()).toBeInViewport()
  await page.keyboard.press('ArrowDown')
  await expect(options(page).nth(1)).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.type('x')
  await page.keyboard.press('Backspace')
  await expect(options(page).first()).toHaveAttribute('aria-selected', 'true')
  await page.setViewportSize({ width: 1600, height: 900 })

  // Enter opens the chosen row, here a work item over the page; not the Enter that ends writing
  // with an input method (Japanese, Chinese…).
  await palette(page).fill('item')
  await expect(options(page)).toHaveText([/^\s*New Work Item in Palette Place…/, /PALT-2\s*Quiet second item/])
  await page.keyboard.press('ArrowDown')
  await palette(page).evaluate((input) =>
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true })),
  )
  await drawn(page)
  await expect(palette(page)).toBeVisible()
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/\/w\/acme\/p\/PALT\?item=PALT-2$/)
  await expect(page.getByRole('dialog', { name: /^PALT-2 / })).toBeVisible()
  await expect(palette(page)).toHaveCount(0)
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // A module opens its project's Labels and modules; a click on a project opens its board.
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('liftoff')
  await expect(options(page)).toHaveCount(1)
  await expect(page.getByRole('group', { name: 'Modules' })).toContainText('Liftoff')
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/\/w\/acme\/p\/PALT\/labels$/)
  await page.keyboard.press('ControlOrMeta+k')
  await page.keyboard.type('palette place')
  await page.getByRole('group', { name: 'Projects' }).getByRole('option', { name: 'Palette Place' }).click()
  await expect(page).toHaveURL(/\/w\/acme\/p\/PALT$/)
  await expect(palette(page)).toHaveCount(0)

  // Cmd-K again closes it, and so does a click beside it. The sidebar's Search opens it, and / does
  // too, except in a field, where / is written.
  await page.keyboard.press('ControlOrMeta+k')
  await expect(palette(page)).toBeFocused()
  await page.keyboard.press('ControlOrMeta+k')
  await expect(palette(page)).toHaveCount(0)
  await page.getByRole('button', { name: 'Search' }).click()
  await expect(palette(page)).toBeFocused()
  await page.mouse.click(1500, 860)
  await expect(palette(page)).toHaveCount(0)
  await page.keyboard.press('/')
  await expect(palette(page)).toBeFocused()
  await expect(palette(page), 'the / opens, and is not written').toHaveValue('')
  await page.keyboard.press('Escape')
  await page.goto('/w/acme/p/PALT/labels')
  const newLabel = page.getByRole('textbox', { name: 'New label' })
  await newLabel.click()
  await page.keyboard.type('a/b')
  await expect(newLabel).toHaveValue('a/b')
  await expect(palette(page)).toHaveCount(0)
  expect(problems).toEqual([])
})

test("keys wait for the keyboard, a dialog and the connection, and do nothing a person can't", async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Keyed', 'KEYS')
  await join(o, playwright, baseURL!, { name: 'Kai Keys', email: 'kai.keys@example.com' })
  await join(o, playwright, baseURL!, {
    name: 'Vic Viewer',
    email: 'vic.keys@example.com',
    projects: [{ project_id: p.id, role: 'viewer' }],
  })
  await join(o, playwright, baseURL!, {
    name: 'Gwen Guest',
    email: 'gwen.keys@example.com',
    role: 'guest',
    projects: [{ project_id: p.id, role: 'editor' }],
  })
  const page = await signedIn(browser, 'kai.keys@example.com')
  const problems = await watch(page)
  await at(page, '/w/acme/p/KEYS')

  // C opens New work item; what is typed in it stays there, and Cmd-K waits until it closes.
  await page.keyboard.press('c')
  const dialog = page.getByRole('dialog', { name: 'New work item in Keyed' })
  await expect(dialog).toBeVisible()
  const title = dialog.getByRole('textbox').first()
  await expect(title).toBeFocused()
  await page.keyboard.type('cg')
  await page.keyboard.press('ControlOrMeta+k')
  await expect(palette(page)).toHaveCount(0)
  await expect(dialog).toBeVisible()
  await expect(title).toHaveValue('cg')
  await dialog.getByRole('button', { name: 'Cancel' }).focus()
  await page.keyboard.press('g')
  await page.keyboard.press('h')
  await expect(page).toHaveURL(/\/w\/acme\/p\/KEYS$/)
  await expect(dialog).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)

  // A key held down does what it does once, and a key pressed while an input method (Japanese,
  // Chinese…) writes does nothing.
  const c = async (init: { repeat?: boolean; isComposing?: boolean }) => {
    await page.evaluate((init) => {
      document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'c', code: 'KeyC', bubbles: true, ...init }))
    }, init)
    await drawn(page)
  }
  await c({ repeat: true })
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await c({ isComposing: true })
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await c({})
  await expect(dialog).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)

  // Letters pick a list's choices there, not actions.
  await page.getByRole('combobox', { name: 'Assignee' }).focus()
  await page.keyboard.press('c')
  await expect(page.getByRole('dialog')).toHaveCount(0)

  // Two presses in a row, and Shift for a capital.
  await page.getByRole('heading', { level: 1, name: 'Keyed' }).click()
  await page.keyboard.press('g')
  await page.keyboard.press('a')
  await expect(page).toHaveURL(/\/w\/acme\/assigned$/)
  await page.keyboard.press('Shift+C')
  await expect(page.getByRole('dialog', { name: 'New project' })).toBeVisible()
  await page.keyboard.press('Escape')

  // The owner's and admins' actions aren't a member's: their keys do nothing (no file picker either),
  // their menu items are off, and Cmd-K leaves them out. Account is everyone's.
  const choosers: FileChooser[] = []
  page.on('filechooser', (chooser) => choosers.push(chooser))
  for (const keys of ['Shift+I', 'Alt+Shift+O', 'g m', 'g i', 'g l']) {
    for (const key of keys.split(' ')) await page.keyboard.press(key)
    await drawn(page)
    await expect(page.getByRole('dialog'), keys).toHaveCount(0)
    await expect(page, keys).toHaveURL(/\/w\/acme\/assigned$/)
  }
  expect(choosers).toHaveLength(0)
  await workspaceMenu(page).click()
  for (const name of ['Invite People…', 'Import…', 'Members', 'Invites', 'Audit Log']) {
    await expect(named(page.getByRole('menuitem'), name)).toHaveAttribute('aria-disabled', 'true')
  }
  await expect(named(page.getByRole('menuitem'), 'Account…')).not.toHaveAttribute('aria-disabled')
  await page.keyboard.press('Escape')
  await page.keyboard.press('ControlOrMeta+k')
  await expect(named(options(page), 'Account…')).toHaveCount(1)
  for (const name of ['Invite People…', 'Import…', 'Members', 'Invites', 'Audit Log']) {
    await expect(named(options(page), name)).toHaveCount(0)
  }
  await page.keyboard.press('Escape')
  await page.keyboard.press('g')
  await page.keyboard.press('u')
  await expect(page).toHaveURL(/\/w\/acme\/account$/)
  await page.goBack()

  // Offline, what would change something says so; going somewhere doesn't wait.
  await at(page, '/w/acme/p/KEYS')
  await page.context().setOffline(true)
  await expect(connection(page)).not.toContainText('Connected')
  await page.keyboard.press('c')
  const refusals = page.locator('#toasts').getByRole('button', { name: OFFLINE })
  await expect(refusals).toHaveCount(1)
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await refusals.click()
  await expect(refusals).toHaveCount(0)
  await workspaceMenu(page).click()
  const newItem = page.getByRole('menuitem', { name: /^New Work Item…/ })
  await expect(newItem).toHaveAttribute('aria-disabled', 'true')
  await expect(newItem).toHaveAttribute('title', OFFLINE)
  await newItem.click({ force: true })
  await expect(page.getByRole('menu'), 'an item that is off does nothing').toBeVisible()
  await page.keyboard.press('Escape')
  await page.keyboard.press('ControlOrMeta+k')
  await expect(options(page).first()).toContainText('New Work Item in Keyed…')
  await expect(options(page).first()).toContainText('Offline')
  await expect(refusals, 'an item that is off in the menu says nothing').toHaveCount(0)
  await page.keyboard.press('Enter')
  await expect(palette(page)).toHaveCount(0)
  await expect(refusals).toHaveCount(1)
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await page.keyboard.press('g')
  await page.keyboard.press('p')
  await expect(page).toHaveURL(/\/w\/acme\/pinned$/)
  await page.context().setOffline(false)
  await expect(connection(page)).toContainText('Connected')
  expect(problems).toEqual([])

  // A viewer's C does nothing, and their menu says New Work Item is off; a guest's Shift-C too.
  for (const [email, off, keys] of [
    ['vic.keys@example.com', /^New Work Item…/, 'c'],
    ['gwen.keys@example.com', /^New Project…/, 'Shift+C'],
  ] as const) {
    const other = await signedIn(browser, email)
    await at(other, '/w/acme/p/KEYS')
    await other.keyboard.press(keys)
    await expect(other.getByRole('dialog')).toHaveCount(0)
    await workspaceMenu(other).click()
    await expect(other.getByRole('menuitem', { name: off })).toHaveAttribute('aria-disabled', 'true')
    await other.keyboard.press('Escape')
    await other.keyboard.press('ControlOrMeta+k')
    await expect(options(other)).not.toContainText([off])
    await other.close()
  }
})

test('the menus work by keyboard, keep keys to themselves, and the work item menu leaves its sheet open', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, 'Menus', 'MENU')
  await task(o, p, { title: 'Menu item', lane_id: (await lanes(o, p)).todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await at(page, '/w/acme/p/MENU')

  // Enter opens it on its first item; the arrows go round, Home and End go to the ends.
  const button = workspaceMenu(page)
  await expect(button).toHaveAttribute('aria-haspopup', 'menu')
  await button.focus()
  await page.keyboard.press('Enter')
  await expect(button).toHaveAttribute('aria-expanded', 'true')
  const items = page.getByRole('menuitem')
  await expect(items.first()).toBeFocused()
  await expect(items.first()).toHaveText(/^New Work Item…/)
  await page.keyboard.press('ArrowUp')
  await expect(items.last()).toBeFocused()
  await expect(items.last()).toHaveText(/^Sign Out/)
  await page.keyboard.press('ArrowDown')
  await expect(items.first()).toBeFocused()
  await page.keyboard.press('End')
  await expect(items.last()).toBeFocused()
  await page.keyboard.press('Home')
  await page.keyboard.press('ArrowDown')
  await expect(items.nth(1)).toHaveText(/^New Project…/)
  await expect(items.nth(1)).toBeFocused()
  // Its groups are the Mac app's menus.
  await expect(page.getByRole('menu').getByRole('group')).toHaveText([
    /^File/,
    /^Go/,
    /^View/,
    /^Project/,
    /^Channel/,
    /^Page/,
    /^Account/,
  ])
  // Keys in a menu are the menu's: G then H goes nowhere.
  await page.keyboard.press('g')
  await page.keyboard.press('h')
  await expect(page).toHaveURL(/\/w\/acme\/p\/MENU$/)
  await expect(page.getByRole('menu')).toBeVisible()
  // Esc gives the keyboard back to the button; ↓ on it opens the menu again; Tab leaves.
  await page.keyboard.press('Escape')
  await expect(page.getByRole('menu')).toHaveCount(0)
  await expect(button).toBeFocused()
  await expect(button).toHaveAttribute('aria-expanded', 'false')
  await page.keyboard.press('ArrowDown')
  await expect(items.first()).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(page.getByRole('menu')).toHaveCount(0)
  await button.focus()
  await page.keyboard.press('ArrowUp')
  await expect(items.last()).toBeFocused()
  // It opens under its button, along its start edge.
  const b = (await button.boundingBox())!
  const m = (await page.getByRole('menu').boundingBox())!
  expect(m.y).toBeGreaterThanOrEqual(b.y + b.height)
  expect(Math.abs(m.x - b.x)).toBeLessThan(1)
  await page.keyboard.press('Escape')

  // What an item opens gives the keyboard back to the menu's button when it closes.
  await page.keyboard.press('Enter')
  await expect(items.first()).toHaveText(/^New Work Item…/)
  await page.keyboard.press('Enter')
  const dialog = page.getByRole('dialog', { name: 'New work item in Menus' })
  await expect(dialog).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(button).toBeFocused()
  // The window changing size closes it.
  await page.keyboard.press('Enter')
  await expect(page.getByRole('menu')).toBeVisible()
  await page.setViewportSize({ width: 1500, height: 900 })
  await expect(page.getByRole('menu')).toHaveCount(0)
  await page.setViewportSize({ width: 1600, height: 900 })

  // A press anywhere else closes it, even one that moves no keyboard; so does the keyboard going
  // anywhere else.
  await button.click()
  await page.getByRole('main').dispatchEvent('pointerdown')
  await expect(page.getByRole('menu')).toHaveCount(0)
  await button.click()
  await expect(items.first()).toBeFocused()
  await page.getByRole('button', { name: 'Search' }).focus()
  await expect(page.getByRole('menu')).toHaveCount(0)

  // What makes no sense where the page is stays in the menu, off; a click beside the menu closes it.
  await page.getByRole('link', { name: 'Home' }).click()
  await expect(greeting(page)).toBeVisible()
  await button.click()
  const board = page.getByRole('menuitem', { name: /^Board/ })
  await expect(board).toHaveAttribute('aria-disabled', 'true')
  await board.click({ force: true })
  await expect(page).toHaveURL(/\/w\/acme$/)
  await page.mouse.click(1000, 600)
  await expect(page.getByRole('menu')).toHaveCount(0)

  // The work item's menu: Esc closes it, and the sheet stays; the sheet's buttons say their keys.
  await page.goto('/w/acme/p/MENU?item=MENU-1')
  const sheet = page.getByRole('dialog', { name: /^MENU-1 / })
  await expect(sheet).toBeVisible()
  const pin = sheet.getByRole('button', { name: 'Pin', exact: true })
  await expect(pin).toHaveAttribute('aria-keyshortcuts', 'P')
  await expect(pin).toHaveAttribute('title', 'Pin (P)')
  const archive = sheet.getByRole('button', { name: 'Archive', exact: true })
  await expect(archive).toHaveAttribute('aria-keyshortcuts', 'E')
  await expect(archive).toHaveAttribute('title', 'Archive (E)')
  const more = sheet.getByRole('button', { name: 'Work item actions' })
  await more.click()
  await expect(page.getByRole('menuitem')).toHaveText([/^Pin/, /^Archive/])
  await expect(page.getByRole('menuitem').first()).toBeFocused()
  // It opens under its button, ending at its end edge.
  const mb = (await more.boundingBox())!
  const mm = (await page.getByRole('menu').boundingBox())!
  expect(mm.y).toBeGreaterThanOrEqual(mb.y + mb.height)
  expect(Math.abs(mm.x + mm.width - (mb.x + mb.width))).toBeLessThan(1)
  await page.keyboard.press('Escape')
  await expect(page.getByRole('menu')).toHaveCount(0)
  await expect(sheet).toBeVisible()
  await expect(more).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(sheet).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Search' })).toHaveAttribute(
    'aria-keyshortcuts',
    MAC ? 'Meta+K /' : 'Control+K /',
  )
  expect(problems).toEqual([])
})
