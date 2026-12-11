// The plan's speed targets (docs/web-plan.md): a change someone else makes shows within 50 ms of
// reaching the browser, a board of 1,000 work items draws in under 150 ms, dragging on it keeps
// the display's frame rate, and so does a channel of 10,000 messages, scrolled through. Measured
// on the demo's projects (the sample file, imported as the demo does), on a project of 1,000 work
// items and on a channel of 10,000 messages made here. The numbers are attached to each test's
// report; a build that misses a target fails.
//
// "On screen" is after the frame that shows the change is drawn: a task queued from that frame's
// requestAnimationFrame runs once the frame's style, layout and paint are done.
import { readFileSync } from 'node:fs'
import { expect, test, type Browser, type Page, type PlaywrightWorkerArgs, type TestInfo } from '@playwright/test'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { PersonRecord } from '../../src/lib/types/PersonRecord.ts'
import type { ProjectBundle } from '../../src/lib/types/ProjectBundle.ts'
import type { ProjectRecord } from '../../src/lib/types/ProjectRecord.ts'
import { call, owner, type Owner } from './owner.ts'
import { OWNER, PASSWORD } from './people.ts'
import { connection, greeting, join, signIn } from './team.ts'
import { watch } from './watch.ts'

test.use({ viewport: { width: 1600, height: 900 } })

// Pages that earlier tests left open in this browser stay signed in and live, and would take the
// machine's time from the page measured here: they go first.
test.beforeAll(async ({ browser }) => {
  await Promise.all(browser.contexts().map((c) => c.close()))
})

const CHANGE_MS = 50
const DRAW_MS = 150
const LARGE = 1000
const MESSAGES = 10_000

type Export = Record<string, unknown> & { pins: unknown[]; history: unknown[] }

/** The demo's projects: the sample file the demo imports, without its pins (they would be the
 * owner's) and its history. */
function demo(): Export {
  const file = JSON.parse(readFileSync(new URL('../../../../samples/sample-data.json', import.meta.url), 'utf8'))
  return { ...(file as Export), pins: [], history: [] }
}

/** An id of the export file, `kind` telling projects, lanes, labels, modules and tasks apart. */
const fileId = (kind: number, n: number) =>
  `00000000-0000-4000-8${kind.toString(16).padStart(3, '0')}-${n.toString(16).padStart(12, '0')}`

const VERBS = ['Fix', 'Write', 'Review', 'Design', 'Test', 'Plan', 'Ship', 'Update', 'Measure', 'Tidy']
const THINGS = [
  'the sign-in page',
  'search results',
  'the billing email',
  'lane colors',
  'the settings screen',
  'invite links',
  'the release notes',
  'keyboard shortcuts',
  'the empty states',
  'error messages',
  'the onboarding tour',
]
const ARABIC = ['مراجعة صفحة الإعدادات', 'تحسين سرعة البحث', 'تصميم شاشة الترحيب', 'كتابة دليل المستخدم']

/** A project of `count` work items on four lanes, as a board in use has them: most waiting or
 * done, some in progress; titles of one line and of two, some in Arabic; labels, modules,
 * priorities, kinds, due dates and notes on some. */
function large(count: number): Export {
  const created = Date.UTC(2026, 10, 1)
  const project = fileId(1, 1)
  const lanes = ['backlog', 'todo', 'doing', 'done'].map((status, i) => ({
    id: fileId(2, i),
    project_id: project,
    name: ['Backlog', 'To Do', 'In Progress', 'Done'][i],
    status,
    sort_order: i,
  }))
  const labels = ['Bug', 'Design', 'Docs', 'Backend', 'Frontend', 'Urgent'].map((name, i) => ({
    id: fileId(3, i),
    project_id: project,
    name,
    color: ['red', 'purple', 'blue', 'green', 'orange', 'pink'][i],
    sort_order: i,
  }))
  const modules = ['Launch', 'Billing', 'Search', 'Settings'].map((name, i) => ({
    id: fileId(4, i),
    project_id: project,
    name,
    description: '',
    sort_order: i,
  }))
  const tasks = Array.from({ length: count }, (_, i) => {
    const lane = i % 10 < 3 ? 0 : i % 10 < 6 ? 1 : i % 10 < 7 ? 2 : 3
    const plain = `${VERBS[i % VERBS.length]} ${THINGS[i % THINGS.length]}`
    const title =
      i % 11 === 5
        ? ARABIC[i % ARABIC.length]
        : i % 7 === 3
          ? `${plain}, and check that it still reads well on a narrow window`
          : plain
    return {
      id: fileId(5, i),
      project_id: project,
      lane_id: lanes[lane]!.id,
      number: i + 1,
      title,
      notes: i % 4 === 1 ? 'Steps, links and what is left.' : '',
      status: lanes[lane]!.status,
      priority: ['none', 'low', 'medium', 'high', 'urgent'][i % 5],
      due_date: i % 5 === 2 ? `2026-12-${String(1 + (i % 28)).padStart(2, '0')}` : null,
      sort_order: i,
      created_at: created + i * 60_000,
      completed_at: lane === 3 ? created + i * 60_000 : null,
      label_ids: labels
        .filter((_, l) => (i % 3 === 0 && l === i % 6) || (i % 5 === 0 && l === (i + 2) % 6))
        .map((l) => l.id),
      kind: ['task', 'bug', 'feature', 'improvement'][i % 4],
      cycle_id: null,
      module_id: i % 4 === 0 ? null : modules[i % 4]!.id,
    }
  })
  const projects = [
    {
      id: project,
      name: 'Large board',
      notes: '',
      archived: false,
      sort_order: 99,
      created_at: created,
      key: 'BIG',
      icon: 'folder',
      color: 'teal',
      theme_intensity: 50,
      theme_grain: 0,
      theme_colors: [],
      theme_mode: 'auto',
    },
  ]
  const file = demo()
  return { ...file, projects, lanes, labels, cycles: [], modules, tasks, pins: [], history: [] }
}

/** Runs `work` on every item, `width` at a time. */
async function inTurn<T>(items: T[], width: number, work: (item: T) => Promise<unknown>) {
  let next = 0
  await Promise.all(
    Array.from({ length: width }, async () => {
      while (next < items.length) await work(items[next++]!)
    }),
  )
}

type Boards = { demo: { key: string; count: number }; large: { key: string; count: number }; other: string }

let boards: Promise<Boards> | null = null

/** The demo's projects and the large one, made once for these tests. A third of the large one's
 * work items are assigned, to three people, so its cards show avatars as a team's do. */
function made(o: Owner, playwright: PlaywrightWorkerArgs['playwright'], baseURL: string): Promise<Boards> {
  boards ??= (async () => {
    for (const file of [demo(), large(LARGE)]) {
      const r = await o.api.post(`/api/v1/workspaces/${o.ws}/import?mode=merge&visibility=open`, {
        data: JSON.stringify(file),
        headers: { 'content-type': 'application/json' },
      })
      expect(r.ok(), await r.text()).toBe(true)
    }
    // Made once per run; a worker started again after a failure finds them made.
    const members = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
    const people: { id: string; email: string }[] = []
    for (const name of ['Sam Speed', 'Rana Rapid', 'Kofi Quick']) {
      const email = `${name.toLowerCase().replace(' ', '.')}@example.com`
      people.push(members.find((m) => m.email === email) ?? (await join(o, playwright, baseURL, { name, email })))
    }
    const projects = await call<ProjectRecord[]>(o, 'GET', `/workspaces/${o.ws}/projects`)
    const big = projects.find((p) => p.key === 'BIG')!
    const bundle = await call<ProjectBundle>(o, 'GET', `/projects/${big.id}/snapshot`)
    const assigned = bundle.tasks.filter((t) => t.number % 3 === 0 && t.assignee_id === null)
    await inTurn(assigned, 8, (t) =>
      call(o, 'PATCH', `/tasks/${t.id}`, { assignee_id: people[t.number % people.length]!.id }),
    )
    const sample = projects.find((p) => p.key === 'OB')!
    const demoBundle = await call<ProjectBundle>(o, 'GET', `/projects/${sample.id}/snapshot`)
    const open = (b: ProjectBundle) => b.tasks.filter((t) => t.archived_at === null).length
    return {
      demo: { key: 'OB', count: open(demoBundle) },
      large: { key: 'BIG', count: open(bundle) },
      other: people[0]!.email,
    }
  })()
  return boards
}

/** Someone's own sign-in for the API. */
async function apiOf(playwright: PlaywrightWorkerArgs['playwright'], baseURL: string, email: string): Promise<Owner> {
  const anon = await playwright.request.newContext({ baseURL })
  const signed = await anon.post('/api/v1/auth/login', {
    data: { email, password: PASSWORD, device: 'speed tests', cookie: false },
  })
  expect(signed.ok()).toBe(true)
  const { token, workspaces } = (await signed.json()) as { token: string; workspaces: { id: string }[] }
  await anon.dispose()
  const api = await playwright.request.newContext({ baseURL, extraHTTPHeaders: { authorization: `Bearer ${token}` } })
  return { api, ws: workspaces[0]!.id }
}

/** What the page notes for these tests: when each live frame reached it, before the app saw it. */
type Clock = { frames: { at: number; data: string }[] }

/** The owner's browser, signed in and live, noting when live frames arrive, and what it reports
 * that it shouldn't. */
async function live(browser: Browser): Promise<{ page: Page; problems: string[] }> {
  const page = await (await browser.newContext()).newPage()
  const problems = await watch(page)
  await page.addInitScript(() => {
    const clock: Clock = { frames: [] }
    ;(window as unknown as { clock: Clock }).clock = clock
    const Native = window.WebSocket
    window.WebSocket = class extends Native {
      constructor(url: string | URL, protocols?: string | string[]) {
        super(url, protocols)
        // Added before the app's own listener, so it runs first.
        this.addEventListener('message', (e) => clock.frames.push({ at: performance.now(), data: String(e.data) }))
      }
    }
  })
  await page.goto('/')
  await signIn(page, OWNER.email)
  return { page, problems }
}

/** Notes a line in the test's report and on the console. */
function note(info: TestInfo, line: string) {
  info.annotations.push({ type: 'speed', description: line })
  console.log(line)
}

/** Notes measured times, with their median and the slowest. */
function report(info: TestInfo, what: string, times: number[]) {
  const sorted = [...times].sort((a, b) => a - b)
  const median = sorted[Math.floor(sorted.length / 2)]!
  const each = times.map((t) => t.toFixed(1)).join(', ')
  note(info, `${what}: ${each} ms (median ${median.toFixed(1)}, slowest ${sorted.at(-1)!.toFixed(1)})`)
}

/** Opens a board and waits until it shows all its cards and is live. */
async function openBoard(page: Page, key: string, count: number) {
  await page.goto(`/w/acme/p/${key}`)
  await expect(connection(page)).toContainText('Connected')
  await expect(page.locator('.board .card')).toHaveCount(count)
}

test('a change someone else makes shows within 50 ms of reaching the browser, on the demo’s board and on 1,000 items', async ({
  browser,
  playwright,
  baseURL,
}, info) => {
  const o = await owner(playwright, baseURL!)
  const { demo: sample, large: big, other } = await made(o, playwright, baseURL!)
  const them = await apiOf(playwright, baseURL!, other)
  const { page, problems } = await live(browser)
  for (const board of [sample, big]) {
    await openBoard(page, board.key, board.count)
    // Cards at the top of the first lane, on screen.
    const ids = await page
      .locator('.board .lane')
      .first()
      .locator('.card')
      .evaluateAll((cards) => cards.slice(0, 5).map((c) => (c as HTMLElement).dataset.task!))
    expect(ids.length).toBeGreaterThan(0)
    const times: number[] = []
    for (let n = 0; n < 10; n++) {
      const id = ids[n % ids.length]!
      const title = `Changed elsewhere ${board.key} ${n}`
      await page.evaluate(
        ({ id, title }) => {
          const w = window as unknown as { clock: Clock; shown: Promise<number> }
          w.shown = new Promise<number>((done) => {
            const observer = new MutationObserver(() => {
              if (document.querySelector(`.board [data-task="${id}"] .ttl`)?.textContent !== title) return
              observer.disconnect()
              requestAnimationFrame(() =>
                setTimeout(() => {
                  const frame = w.clock.frames.find((f) => f.data.includes(title))
                  done(frame === undefined ? NaN : performance.now() - frame.at)
                }),
              )
            })
            observer.observe(document.querySelector('.board')!, { subtree: true, childList: true, characterData: true })
          })
        },
        { id, title },
      )
      await call(them, 'PATCH', `/tasks/${id}`, { title })
      times.push(await page.evaluate(() => (window as unknown as { shown: Promise<number> }).shown))
    }
    report(info, `${board.key} (${board.count} work items), a change from arrival to on screen`, times)
    for (const t of times) {
      expect(t, `${board.key}: from the frame's arrival to on screen`).toBeLessThanOrEqual(CHANGE_MS)
    }
  }
  expect(problems).toEqual([])
})

test('a board of 1,000 work items draws in under 150 ms', async ({ browser, playwright, baseURL }, info) => {
  const o = await owner(playwright, baseURL!)
  const { large: big } = await made(o, playwright, baseURL!)
  const { page, problems } = await live(browser)
  // As information: loading the page at the board, which fetches every work item first.
  await page.goto(`/w/acme/p/${big.key}`, { waitUntil: 'commit' })
  const load = await page.evaluate(async (count) => {
    const frame = () => new Promise((done) => requestAnimationFrame(() => setTimeout(done)))
    do await frame()
    while (document.querySelectorAll('.board .card').length < count)
    return performance.now()
  }, big.count)
  note(info, `Loading the page at a board of ${big.count} work items, until it shows them all: ${load.toFixed(0)} ms`)

  // Going to the board from Home, as people do. The board is drawn when every lane shows cards to
  // the bottom of its box, or all of its cards; a long lane draws the rest over the next frames
  // (board.ts), which is noted too: until every card is in the page, and the longest frame meanwhile.
  const shown: number[] = []
  const filled: number[] = []
  const longest: number[] = []
  for (let n = 0; n < 6; n++) {
    await page.getByRole('navigation', { name: 'Workspace' }).getByRole('link', { name: 'Home', exact: true }).click()
    await expect(greeting(page)).toBeVisible()
    const r = await page.evaluate(
      async ({ key, count }) => {
        let last = 0
        let slowest = 0
        const frame = () =>
          new Promise<void>((done) =>
            requestAnimationFrame(() =>
              setTimeout(() => {
                const now = performance.now()
                if (last > 0) slowest = Math.max(slowest, now - last)
                last = now
                done()
              }),
            ),
          )
        const drawn = () => {
          const lanes = [...document.querySelectorAll<HTMLElement>('.board .lane')]
          return (
            lanes.length > 0 &&
            lanes.every((lane) => {
              const cards = lane.querySelectorAll('.cards > .card')
              if (cards.length >= Number(lane.querySelector('.cnt')!.textContent)) return true
              const bottom = lane.querySelector('.cards')!.getBoundingClientRect().bottom
              return cards.length > 0 && cards[cards.length - 1]!.getBoundingClientRect().bottom >= bottom
            })
          )
        }
        await frame()
        const link = document.querySelector<HTMLAnchorElement>(`nav a[href="/w/acme/p/${key}"]`)!
        const start = performance.now()
        last = 0
        link.click()
        do await frame()
        while (!drawn())
        const shown = performance.now() - start
        while (document.querySelectorAll('.board .card').length < count) await frame()
        return { shown, filled: performance.now() - start, slowest }
      },
      { key: big.key, count: big.count },
    )
    shown.push(r.shown)
    filled.push(r.filled)
    longest.push(r.slowest)
  }
  report(info, `A board of ${big.count} work items, from the click on it to drawn`, shown)
  report(info, '...until every card is in the page', filled)
  report(info, '...the longest frame meanwhile', longest)
  for (const t of shown) expect(t, 'from the click to the board drawn').toBeLessThan(DRAW_MS)
  expect(problems).toEqual([])
})

test('a board of 1,000 work items in the List layout draws in under 150 ms', async ({
  browser,
  playwright,
  baseURL,
}, info) => {
  const o = await owner(playwright, baseURL!)
  const { large: big } = await made(o, playwright, baseURL!)
  const { page, problems } = await live(browser)
  await openBoard(page, big.key, big.count)
  await page.keyboard.press('Shift+L')
  await expect(page.locator('.list .rows > li')).toHaveCount(big.count)

  // As the board: drawn when the rows fill the screen (or all are drawn); a long section draws the
  // rest over the next frames, which is noted too, with the longest frame meanwhile.
  const shown: number[] = []
  const filled: number[] = []
  const longest: number[] = []
  for (let n = 0; n < 6; n++) {
    await page.getByRole('navigation', { name: 'Workspace' }).getByRole('link', { name: 'Home', exact: true }).click()
    await expect(greeting(page)).toBeVisible()
    const r = await page.evaluate(
      async ({ key, count }) => {
        let last = 0
        let slowest = 0
        const frame = () =>
          new Promise<void>((done) =>
            requestAnimationFrame(() =>
              setTimeout(() => {
                const now = performance.now()
                if (last > 0) slowest = Math.max(slowest, now - last)
                last = now
                done()
              }),
            ),
          )
        const rows = () => document.querySelectorAll('.list .rows > li').length
        const drawn = () => {
          const list = document.querySelector('.list')
          const box = list?.parentElement
          return (
            !!list &&
            !!box &&
            (rows() >= count || list.getBoundingClientRect().bottom >= box.getBoundingClientRect().bottom)
          )
        }
        await frame()
        const link = document.querySelector<HTMLAnchorElement>(`nav a[href="/w/acme/p/${key}"]`)!
        const start = performance.now()
        last = 0
        link.click()
        do await frame()
        while (!drawn())
        const shown = performance.now() - start
        while (rows() < count) await frame()
        return { shown, filled: performance.now() - start, slowest }
      },
      { key: big.key, count: big.count },
    )
    shown.push(r.shown)
    filled.push(r.filled)
    longest.push(r.slowest)
  }
  report(info, `The List of ${big.count} work items, from the click on it to drawn`, shown)
  report(info, '...until every row is in the page', filled)
  report(info, '...the longest frame meanwhile', longest)
  for (const t of shown) expect(t, 'from the click to the List drawn').toBeLessThan(DRAW_MS)
  expect(problems).toEqual([])
})

test('dragging a card across a board of 1,000 work items keeps the display’s frame rate', async ({
  browser,
  playwright,
  baseURL,
}, info) => {
  const o = await owner(playwright, baseURL!)
  const { large: big } = await made(o, playwright, baseURL!)
  const { page, problems } = await live(browser)
  await openBoard(page, big.key, big.count)
  const lane = (name: string) => page.getByRole('region', { name, exact: true })
  const lanes = await Promise.all(
    ['Backlog', 'In Progress', 'Done', 'To Do'].map(async (n) => (await lane(n).boundingBox())!),
  )

  /** Carries the first card of To Do over every lane, one pointer move a frame, and puts it back
   * (Escape cancels the drag): how far apart the frames drawn meanwhile came. */
  const carry = async () => {
    const from = (await lane('To Do').locator('.card').first().boundingBox())!
    await page.evaluate(() => {
      const w = window as unknown as { frameTimes: number[]; carrying: boolean }
      w.frameTimes = []
      w.carrying = true
      const tick = (t: number) => {
        w.frameTimes.push(t)
        if (w.carrying) requestAnimationFrame(tick)
      }
      requestAnimationFrame(tick)
    })
    await page.mouse.move(from.x + from.width / 2, from.y + 20)
    await page.mouse.down()
    await page.mouse.move(from.x + from.width / 2 + 8, from.y + 28, { steps: 2 })
    await expect(page.locator('.lifted')).toBeVisible()
    let at = { x: from.x + from.width / 2 + 8, y: from.y + 28 }
    for (const box of lanes) {
      const to = { x: box.x + box.width / 2, y: box.y + Math.min(box.height - 40, 400) }
      for (let step = 1; step <= 30; step++) {
        await page.mouse.move(at.x + ((to.x - at.x) * step) / 30, at.y + ((to.y - at.y) * step) / 30)
        await page.evaluate(() => new Promise((done) => requestAnimationFrame(done)))
      }
      at = to
    }
    const frameTimes = await page.evaluate(() => {
      const w = window as unknown as { frameTimes: number[]; carrying: boolean }
      w.carrying = false
      return w.frameTimes
    })
    await page.keyboard.press('Escape')
    await expect(page.locator('.lifted')).toHaveCount(0)
    await page.mouse.up()
    const gaps = frameTimes.slice(1).map((t, i) => t - frameTimes[i]!)
    const interval = [...gaps].sort((a, b) => a - b)[Math.floor(gaps.length / 2)]!
    return { gaps, interval, late: gaps.filter((g) => g > interval * 1.5) }
  }

  // The machine running the tests can show a frame late on its own: traced, the page's work stayed
  // under 6 ms a frame around such gaps. So a drag with a late frame is done again, up to three
  // times; a page too slow for the frame rate is late every time.
  const drags = [await carry()]
  while (drags.length < 3 && drags.at(-1)!.late.length > 0) drags.push(await carry())
  note(
    info,
    `Dragging on ${big.count} work items: ` +
      drags
        .map(
          ({ gaps, interval, late }) =>
            `${gaps.length} frames, ${interval.toFixed(1)} ms apart, ${late.length} late` +
            (late.length > 0 ? ` (${late.map((g) => g.toFixed(1)).join(', ')} ms)` : ''),
        )
        .join('; then '),
  )
  for (const { gaps } of drags) expect(gaps.length, 'frames drawn during a drag').toBeGreaterThan(100)
  expect(drags.at(-1)!.late, 'frames that came late in every drag').toEqual([])
  expect(problems).toEqual([])
})

/** What a busy channel's people say: mostly a line, some a paragraph, a list or code, some in
 * Arabic, some mentioning someone and a work item, so rows differ in height as a team's do. */
function said(n: number, team: { id: string; name: string }[]): string {
  const verb = VERBS[n % VERBS.length]!
  const thing = THINGS[(n * 7) % THINGS.length]!
  if (n % 23 === 0) return `Steps for ${thing}:\n\n1. ${verb} it\n2. Check it on a phone\n3. Ask for a review`
  if (n % 19 === 0) return 'Run this first:\n\n```\nnpm run build && npm test\n```'
  if (n % 11 === 0) return `${ARABIC[n % ARABIC.length]}: ${verb.toLowerCase()} ${thing} قبل الخميس`
  if (n % 7 === 0) {
    const who = team[n % team.length]!
    return `@[${who.name}](user:${who.id}) can you ${verb.toLowerCase()} ${thing}? See @BIG-${(n % LARGE) + 1}.`
  }
  if (n % 5 === 0) {
    const more = 'It touches more than it looks: the copy, the layout on narrow screens, the way errors read. '
    return `${verb} ${thing} once the **release** is out. ${more.repeat(1 + (n % 3)).trim()}`
  }
  return `${verb} ${thing} (${n})`
}

let busy: Promise<ChannelRecord> | null = null

/** A public channel of 10,000 messages, made once for these tests: the owner and three others
 * taking turns, posted through the API a few at a time. */
function busyChannel(o: Owner, playwright: PlaywrightWorkerArgs['playwright'], baseURL: string) {
  busy ??= (async () => {
    await made(o, playwright, baseURL)
    const members = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
    const team = members.filter((m) => ['Sam Speed', 'Rana Rapid', 'Kofi Quick', OWNER.name].includes(m.name))
    const apis = new Map<string, Owner>()
    for (const who of team) {
      apis.set(who.id, who.email === OWNER.email ? o : await apiOf(playwright, baseURL, who.email))
    }
    const c = await call<ChannelRecord>(o, 'POST', `/workspaces/${o.ws}/channels`, {
      kind: 'public',
      name: 'busy',
      topic: 'Ten thousand messages',
    })
    const all = Array.from({ length: MESSAGES }, (_, n) => n + 1)
    await inTurn(all, 16, (n) =>
      call(apis.get(team[Math.floor(n / 3) % team.length]!.id)!, 'POST', `/channels/${c.id}/messages`, {
        body: said(n, team),
      }),
    )
    return c
  })()
  return busy
}

test('a channel of 10,000 messages keeps the display’s frame rate, scrolled through', async ({
  browser,
  playwright,
  baseURL,
}, info) => {
  test.setTimeout(600_000)
  const o = await owner(playwright, baseURL!)
  const began = Date.now()
  const busy = await busyChannel(o, playwright, baseURL!)
  note(info, `Posting ${MESSAGES} messages through the API: ${((Date.now() - began) / 1000).toFixed(1)} s`)
  const { page, problems } = await live(browser)
  await expect(connection(page)).toContainText('Connected')
  const list = page.getByRole('region', { name: 'Messages' })

  // As information: opened from Home, as people do, from the click to its newest messages drawn,
  // the server's answer included (the first time, chat's code too).
  const opened: number[] = []
  for (let n = 0; n < 4; n++) {
    await page.getByRole('navigation', { name: 'Workspace' }).getByRole('link', { name: 'Home', exact: true }).click()
    await expect(greeting(page)).toBeVisible()
    opened.push(
      await page.evaluate(async (id) => {
        const frame = () => new Promise((done) => requestAnimationFrame(() => setTimeout(done)))
        const start = performance.now()
        document.querySelector<HTMLAnchorElement>(`nav a[href="/w/acme/c/${id}"]`)!.click()
        do await frame()
        while (document.querySelectorAll('.msgs .msg').length === 0)
        return performance.now() - start
      }, busy.id),
    )
  }
  report(info, `A channel of ${MESSAGES} messages, from the click on it to its newest drawn`, opened)

  // Scrolled up to its start, the pages before coming in as the top comes near (50 messages each,
  // so 199 of them): no frame meanwhile is a long one (50 ms, as browsers count them).
  const loading = await list.evaluate(async (e) => {
    const times: number[] = []
    const frame = () => new Promise<void>((done) => requestAnimationFrame((t) => done(void times.push(t))))
    const start = performance.now()
    while (e.querySelector('.top .faint') === null) {
      e.scrollTop = 0
      await frame()
    }
    const gaps = times.slice(1).map((t, i) => t - times[i]!)
    return { ms: performance.now() - start, gaps, height: e.scrollHeight }
  })
  const longest = Math.max(...loading.gaps)
  note(
    info,
    `Scrolled up through ${MESSAGES} messages, a page at a time: ${(loading.ms / 1000).toFixed(1)} s, ` +
      `${loading.gaps.length} frames, the longest ${longest.toFixed(1)} ms`,
  )
  await expect(page.getByText('This is the start of #busy.')).toBeVisible()
  expect(loading.height, 'every message in the list').toBeGreaterThan(MESSAGES * 30)
  expect(longest, 'the longest frame while pages came in').toBeLessThan(50)

  /** From its start to near its end, `step` px a frame, and from its end back up as far: how far
   * apart the frames came, and the most messages in the page meanwhile. */
  const through = (step: number) =>
    list.evaluate(async (e, step) => {
      const gaps: number[] = []
      let most = 0
      const frame = () => new Promise<number>((done) => requestAnimationFrame(done))
      for (const way of [1, -1]) {
        e.scrollTop = way === 1 ? 0 : e.scrollHeight
        await new Promise((done) => setTimeout(done, 300))
        let last = await frame()
        for (let i = 0; i < 400; i++) {
          e.scrollTop += way * step
          const t = await frame()
          gaps.push(t - last)
          last = t
          most = Math.max(most, e.querySelectorAll('.msg').length)
        }
      }
      const interval = [...gaps].sort((a, b) => a - b)[Math.floor(gaps.length / 2)]!
      return { gaps, interval, late: gaps.filter((g) => g > interval * 1.5), most }
    }, step)

  // As fast as a wheel or a trackpad flings it, and as a scroll bar dragged, which skips over
  // messages never drawn. The machine running the tests can show a frame late on its own (see the
  // drag above), so a pass with a late frame is done again, up to three times.
  for (const step of [240, 1200]) {
    const passes = [await through(step)]
    while (passes.length < 3 && passes.at(-1)!.late.length > 0) passes.push(await through(step))
    note(
      info,
      `Scrolling ${step} px a frame: ` +
        passes
          .map(
            ({ gaps, interval, late, most }) =>
              `${gaps.length} frames, ${interval.toFixed(1)} ms apart, ${late.length} late` +
              (late.length > 0 ? ` (${late.map((g) => g.toFixed(1)).join(', ')} ms)` : '') +
              `, at most ${most} messages in the page`,
          )
          .join('; then '),
    )
    expect(passes.at(-1)!.late, `frames that came late in every pass, ${step} px a frame`).toEqual([])
    for (const { most } of passes) expect(most, 'messages in the page: only those in sight').toBeLessThan(40)
  }
  expect(problems).toEqual([])
})

/** A long page of at most `bytes` of UTF-8, as a big handbook has it: sections with a heading,
 * paragraphs, lists, a checklist, quotes, tables and code, some in Arabic. */
function longPage(bytes: number): string {
  const size = (s: string) => new TextEncoder().encode(s).length
  const sections: string[] = []
  let total = 0
  for (let n = 1; ; n++) {
    const thing = THINGS[n % THINGS.length]!
    const section = [
      `## ${n}. ${VERBS[n % VERBS.length]} ${thing}`,
      `Why ${thing} matter: people meet them every day, so **small** changes add up. See WEB-${n} and ` +
        `https://example.com/notes/${n} for the _long_ story, and \`ob sync --since ${n}\` for the data.`,
      n % 3 === 0
        ? `${ARABIC[n % ARABIC.length]}: هذه الفقرة رقم ${n} تشرح ما تغيّر ولماذا، ومن يراجعه قبل الإصدار.`
        : `What changed in step ${n}: the old way is gone, and the new one is written down below.`,
      `- Ask who uses ${thing}\n- Write down what they need\n- Check it with WEB-${n + 1}`,
      `- [x] Draft ${n}\n- [ ] Review ${n}`,
      n % 4 === 0 ? `| Step | Owner |\n|---|---|\n| ${n} | Maya |\n| ${n + 1} | Omar |` : `> Keep it short.`,
      n % 5 === 0 ? '```\nconst step = ' + n + '\nship(step)\n```' : '',
    ]
      .filter((part) => part !== '')
      .join('\n\n')
    if (total + size(section) + 2 > bytes) break
    sections.push(section)
    total += size(section) + 2
  }
  return sections.join('\n\n')
}

/** Starts noting the frames a page draws, and the tasks on its main thread longer than 50 ms. */
async function frames(page: Page) {
  await page.evaluate(() => {
    const w = window as unknown as { frameTimes: number[]; longTasks: number[]; noting: () => void }
    w.frameTimes = []
    w.longTasks = []
    let on = true
    const observer = new PerformanceObserver((list) => {
      for (const e of list.getEntries()) w.longTasks.push(e.duration)
    })
    observer.observe({ type: 'longtask' })
    const tick = (t: number) => {
      w.frameTimes.push(t)
      if (on) requestAnimationFrame(tick)
    }
    requestAnimationFrame(tick)
    w.noting = () => {
      on = false
      observer.disconnect()
    }
  })
  return async () => {
    const { frameTimes, longTasks } = await page.evaluate(() => {
      const w = window as unknown as { frameTimes: number[]; longTasks: number[]; noting: () => void }
      w.noting()
      return { frameTimes: w.frameTimes, longTasks: w.longTasks }
    })
    const gaps = frameTimes.slice(1).map((t, i) => t - frameTimes[i]!)
    const interval = [...gaps].sort((a, b) => a - b)[Math.floor(gaps.length / 2)]!
    return { gaps, interval, late: gaps.filter((g) => g > interval * 1.5), longTasks }
  }
}

type Frames = Awaited<ReturnType<Awaited<ReturnType<typeof frames>>>>

function framesSaid({ gaps, interval, late, longTasks }: Frames): string {
  return (
    `${gaps.length} frames, ${interval.toFixed(1)} ms apart, ${late.length} late` +
    (late.length > 0 ? ` (${late.map((g) => g.toFixed(1)).join(', ')} ms)` : '') +
    (longTasks.length > 0 ? `, tasks over 50 ms: ${longTasks.map((d) => d.toFixed(0)).join(', ')} ms` : '')
  )
}

test('a page of 256 KB edits without dropped frames, and someone reading it sees the text as it is typed', async ({
  browser,
  playwright,
  baseURL,
}, info) => {
  test.slow()
  const o = await owner(playwright, baseURL!)
  const reader = await join(o, playwright, baseURL!, { name: 'Lena Longread', email: 'lena.longread@example.com' })
  const content = longPage(250_000)
  const doc = await call<{ id: string }>(o, 'POST', `/workspaces/${o.ws}/docs`, { title: 'Long handbook', content })
  note(info, `The page: ${new TextEncoder().encode(content).length} bytes, ${content.split('\n').length} lines`)

  const { page, problems } = await live(browser)
  // Timed in the page, from its address on, by looking for the editor and the text each frame (a
  // locator would read the whole page, and hold it up).
  await page.goto(`/w/acme/d/${doc.id}`)
  const shown = await page.evaluate(
    () =>
      new Promise<number>((done) => {
        const look = () => {
          if (document.querySelector('main .cm-content') === null || document.querySelector('main .md h2') === null) {
            requestAnimationFrame(look)
          } else requestAnimationFrame(() => done(performance.now()))
        }
        look()
      }),
  )
  note(info, `Opening it to edit, until the editor and the text are on screen: ${shown.toFixed(0)} ms`)
  const editor = page.getByRole('textbox', { name: 'Page text' })
  await expect(editor).toBeVisible()
  const other = await (await browser.newContext()).newPage()
  const otherProblems = await watch(other)
  await other.goto('/')
  await signIn(other, reader.email)
  await other.goto(`/w/acme/d/${doc.id}`)
  await expect(connection(other)).toContainText('Connected')
  await expect(other.getByRole('textbox', { name: 'Page text' })).toBeVisible()

  /** Types `keys` at the caret one a frame, as fast as anyone types and faster, noting the frames
   * the page drew meanwhile, and those the reader's drew until it showed them in the `where` block
   * of the text. (Only there: reading the whole text of the page would hold it up longer than any
   * frame.) */
  const typeAlong = async (keys: string, where: 'first' | 'last') => {
    const mine = await frames(page)
    const theirs = await frames(other)
    for (const key of keys) {
      await page.keyboard.type(key)
      await page.evaluate(() => new Promise((done) => requestAnimationFrame(done)))
    }
    await other.evaluate(
      ([typed, where]) =>
        new Promise<void>((done) => {
          const look = () => {
            const block = document.querySelector(`main .md > :${where}-child > :${where}-child`)
            if (block?.textContent?.includes(typed)) done()
            else requestAnimationFrame(look)
          }
          look()
        }),
      [keys.trim(), where] as const,
    )
    return { mine: await mine(), theirs: await theirs() }
  }

  // Someone starting to edit: the reader's page leaves its editor, so the text, wider now, is laid
  // out again, once.
  await editor.click()
  await page.keyboard.press('Control+End')
  const starting = await frames(other)
  await page.keyboard.type('\n')
  await other.evaluate(
    () =>
      new Promise<void>((done) => {
        // Then half a second more, for the text laid out again.
        let after = 30
        const look = () => {
          if (!document.querySelector('.lease')?.textContent?.includes('is editing.') || --after > 0) {
            requestAnimationFrame(look)
          } else done()
        }
        look()
      }),
  )
  note(info, `Starting to edit: the reader's page: ${framesSaid(await starting())}`)

  // Typing, at the end and at the top. The machine running the tests can show a frame late on its
  // own (see the drag above), so a pass with a late frame is done again, up to three times.
  for (const [where, words] of [
    ['last', (pass: number) => `\n\nAnd a paragraph typed at the end, pass ${pass}.`],
    ['first', (pass: number) => `Typed at the top, pass ${pass}. `],
  ] as const) {
    if (where === 'first') await page.keyboard.press('Control+Home')
    const passes = [await typeAlong(words(1), where)]
    const late = () => passes.at(-1)!.mine.late.length + passes.at(-1)!.theirs.late.length > 0
    while (passes.length < 3 && late()) passes.push(await typeAlong(words(passes.length + 1), where))
    note(
      info,
      `Typing at the ${where === 'last' ? 'end' : 'top'}: ` +
        passes
          .map(({ mine, theirs }) => `${framesSaid(mine)}; the reader's page: ${framesSaid(theirs)}`)
          .join('; then '),
    )
    expect(passes.at(-1)!.mine.late, `frames late in every pass, typing at the ${where} block`).toEqual([])
    expect(passes.at(-1)!.theirs.late, `the reader's frames late in every pass, at the ${where} block`).toEqual([])
  }
  expect(problems).toEqual([])
  expect(otherProblems).toEqual([])
})
