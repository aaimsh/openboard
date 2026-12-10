// The audit log (M3): the owner and admins read who did what to accounts and access, newest first,
// 100 rows at a time; nobody else sees it. A page that doesn't come says why and comes on Try
// again.
import { expect, test, type Page } from '@playwright/test'
import type { AuditEntry } from '../../src/lib/types/AuditEntry.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER } from './people.ts'
import { project } from './projects.ts'
import { join, signedIn } from './team.ts'
import { watch } from './watch.ts'

const NOTE = "Owner and admins only. Rows can't be changed or deleted."
const UNREACHABLE = "Can't reach the server. Check the connection and try again."
/** A name in the log's words, isolated (FSI, PDI) so one in Arabic keeps what follows in place. */
const iso = (name: string) => `\u2068${name}\u2069`

const side = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })

/** The log's rows on the page, its button and its cells. */
function log(page: Page) {
  const rows = page.getByRole('main').getByRole('table').locator('tbody tr')
  return {
    rows,
    older: page.getByRole('button', { name: /^(Show older|Loading…)$/ }),
    retry: page.getByRole('button', { name: 'Try again' }),
    alert: page.getByRole('main').getByRole('alert'),
    cells: (i: number) => rows.nth(i).getByRole('cell'),
  }
}

async function openLog(page: Page) {
  await side(page).getByRole('link', { name: 'Audit log' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Audit log' })).toBeVisible()
  await expect(page).toHaveTitle('Audit log · Acme')
  await expect(page.getByText(NOTE)).toBeVisible()
}

/** Every row the server has for the workspace, newest first. */
async function everyRow(o: Owner): Promise<AuditEntry[]> {
  const all: AuditEntry[] = []
  for (;;) {
    const before = all.length === 0 ? '' : `&before=${all.at(-1)!.id}`
    const page = await call<AuditEntry[]>(o, 'GET', `/workspaces/${o.ws}/audit?limit=500${before}`)
    all.push(...page)
    if (page.length < 500) return all
  }
}

/** Rows enough for more than one page, written by making a private project open and private
 * again (it shows to nobody but the owner and admins after), once at least. */
async function moreThanAPage(o: Owner, name: string, key: string) {
  const p = await project(o, name, key, 'private')
  let have = (await everyRow(o)).length
  do {
    await call(o, 'PATCH', `/projects/${p.id}`, { visibility: 'open' })
    await call(o, 'PATCH', `/projects/${p.id}`, { visibility: 'private' })
    have += 2
  } while (have <= 100)
}

/** Rows until the log has `total`, one at a time by making a private project open and private
 * in turn. Returns the visibility the project was made last. */
async function topUp(o: Owner, name: string, key: string, total: number): Promise<string> {
  const p = await project(o, name, key, 'private')
  let visibility = 'private'
  for (let have = (await everyRow(o)).length; have < total; have++) {
    visibility = visibility === 'private' ? 'open' : 'private'
    await call(o, 'PATCH', `/projects/${p.id}`, { visibility })
  }
  return visibility
}

/** Requests for the log, or only for older pages. */
const AUDIT = /\/api\/v1\/workspaces\/[^/]+\/audit\?/
const OLDER = /\/api\/v1\/workspaces\/[^/]+\/audit\?.*\bbefore=/

test('the owner reads who did what, newest first, 100 rows at a time', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  const quinn = await join(o, playwright, baseURL!, { name: 'Quinn Audit', email: 'quinn.audit@example.com' })
  // Whole pages, two at least, so the last Show older reads an empty page.
  const target = Math.max(200, Math.ceil(((await everyRow(o)).length + 6) / 100) * 100)
  const last = await topUp(o, 'Audit trail', 'AUDT', target - 2)
  await call(o, 'PATCH', `/workspaces/${o.ws}/members/${quinn.id}`, { role: 'guest' })
  await call(o, 'POST', `/workspaces/${o.ws}/members/${quinn.id}/deactivate`)
  const all = await everyRow(o)
  expect(all.length).toBe(target)
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)
  await openLog(mine)
  await expect(side(mine).getByRole('link', { name: 'Audit log' }), 'reading the log takes no keyboard').toBeFocused()
  const l = log(mine)

  await expect(l.rows).toHaveCount(100)
  await expect(l.cells(0)).toHaveText([
    'just now',
    OWNER.name,
    `Deactivated ${iso('Quinn Audit')}; 0 open tasks unassigned`,
  ])
  await expect(l.cells(1)).toHaveText(['just now', OWNER.name, `Changed ${iso('Quinn Audit')} from member to guest`])
  const before = last === 'open' ? 'private' : 'open'
  await expect(l.cells(2)).toHaveText(['just now', OWNER.name, `Made ${iso('Audit trail')} ${last}`])
  await expect(l.cells(3)).toHaveText(['just now', OWNER.name, `Made ${iso('Audit trail')} ${before}`])
  await expect(l.rows.nth(0).locator('time')).toHaveAttribute('title', /\d{4}, \d{1,2}:\d{2}/)

  // Show older adds the page before, until none is left. The keyboard goes to the first older row
  // each time, or to the last row when an empty page ends the log.
  let shown = 100
  while ((await l.older.count()) > 0) {
    await expect(l.older).toHaveText('Show older')
    await l.older.click()
    const before = shown
    shown = Math.min(shown + 100, all.length)
    await expect(l.rows).toHaveCount(shown)
    await expect(l.rows.nth(shown > before ? before : shown - 1)).toBeFocused()
  }
  expect(shown).toBe(all.length)
  await expect(l.rows.last(), 'the empty page ended it').toBeFocused()
  await expect(l.rows.last().getByRole('cell').last()).toHaveText(/^(Set up the workspace|Imported .*)$/)
  // Quinn joined, then was deactivated: the row names them as they are now.
  const joined = l.rows
    .filter({ hasText: `Joined as member with invite from ${iso(OWNER.name)}` })
    .filter({ hasText: 'Quinn' })
  await expect(joined.getByRole('cell').nth(1)).toHaveText('Quinn Audit (deactivated)')
  expect(problems).toEqual([])
})

test('only the owner and admins see the log', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  // Names no other test uses: tests share the workspace, and find rows by name.
  const ada = await join(o, playwright, baseURL!, {
    name: 'Abby Auditor',
    email: 'abby.auditor@example.com',
    role: 'admin',
  })
  const mel = await join(o, playwright, baseURL!, { name: 'Mel Logless', email: 'mel.logless@example.com' })
  const adas = await signedIn(browser, ada.email)
  await openLog(adas)
  await expect(log(adas).cells(0)).toHaveText([
    'just now',
    'Mel Logless',
    `Joined as member with invite from ${iso(OWNER.name)}`,
  ])

  const mels = await signedIn(browser, mel.email)
  const problems = await watch(mels)
  await expect(side(mels).getByRole('link', { name: 'Audit log' })).toHaveCount(0)
  await mels.goto('/w/acme/audit')
  await expect(mels.getByRole('heading', { name: '404 · Not found' })).toBeVisible()
  expect((await mel.api.get(`/api/v1/workspaces/${mel.ws}/audit`)).status()).toBe(403)
  expect(problems).toEqual([])
})

test('a page that didn’t come says why, and comes on Try again', async ({ browser, playwright, baseURL }) => {
  const o = await owner(playwright, baseURL!)
  await moreThanAPage(o, 'Audit retry', 'AUDR')
  const mine = await signedIn(browser, OWNER.email)
  const problems = await watch(mine)
  const l = log(mine)

  // The newest page.
  await mine.route(AUDIT, (route) => route.abort())
  await openLog(mine)
  await expect(l.alert).toHaveText(UNREACHABLE)
  await expect(l.rows).toHaveCount(0)
  await expect(l.older).toHaveCount(0)
  await mine.unroute(AUDIT)
  await l.retry.click()
  await expect(l.rows).toHaveCount(100)
  await expect(l.alert).toHaveCount(0)
  await expect(l.rows.first()).toBeFocused()

  // An older page: the rows read stay, and the keyboard goes to Try again.
  await mine.route(OLDER, (route) => route.abort())
  await l.older.click()
  await expect(l.alert).toHaveText(UNREACHABLE)
  await expect(l.retry).toBeFocused()
  await expect(l.rows).toHaveCount(100)
  await mine.unroute(OLDER)
  await l.retry.click()
  await expect(l.rows.nth(100)).toBeFocused()
  await expect(l.alert).toHaveCount(0)
  expect(problems.filter((p) => !p.includes('net::ERR_FAILED'))).toEqual([])
})
