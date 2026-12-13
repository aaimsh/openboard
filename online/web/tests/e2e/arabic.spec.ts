// Arabic on every screen. A name, title or note in Arabic reads right to left wherever it shows,
// next to English without either jumbling the other. On one line in a list (the sidebar, rows,
// labels, Cmd-K) it lines up with the list, as M2's did, so the names start in one column, and
// cut short it keeps its beginning. What takes several lines (a card's title, notes) and what is
// typed line up on the side they start from. The browser shapes the letters and places the
// harakat itself, in the app's own font.
import { expect, test, type Locator, type Page } from './fixtures.ts'
import type { ChannelRecord } from '../../src/lib/types/ChannelRecord.ts'
import type { DocRecord } from '../../src/lib/types/DocRecord.ts'
import type { PersonRecord } from '../../src/lib/types/PersonRecord.ts'
import { call, owner } from './owner.ts'
import { OWNER, PASSWORD, WORKSPACE } from './people.ts'
import { lanes, project, task } from './projects.ts'
import { client, stopSessions } from './sessions.ts'
import { greeting, join, signedIn } from './team.ts'
import { watch } from './watch.ts'

// Wide enough for a project's four lanes side by side.
test.use({ viewport: { width: 1600, height: 900 } })
test.afterEach(stopSessions)

const PROJECT = 'خطة الإطلاق'
const MIXED = 'راجع WEB-12 اليوم'
const LONG = 'مراجعة شاملة لصفحة الهبوط وتحسين سرعة التحميل على الهواتف المحمولة قبل موعد الإطلاق النهائي'
const HARAKAT = 'مُحَمَّد يُرَاجِعُ التَّصْمِيمَ وَالْأَلْوَانَ'
const ENGLISH = 'Check the English copy'
const GARDEN = 'حديقة المجتمع'
const SALMA = 'سلمى الحربي'
const LAYLA = 'ليلى القحطاني'
const HIND = 'هند العلي'
const REEM = 'ريم الشمري'
const KHALID = 'خالد الزهراني'
const FATIMA = 'فاطمة الدوسري'
const LIBRARY = 'مكتبة الفريق'
const MINUTES = 'محضر الاجتماع الأسبوعي'
/** An Arabic name with a Latin part: in a sentence, only an isolated name keeps its order. */
const PLAN = 'خطة النشر v2'
const AISHA = 'عائشة المالكي'
// W6's: API tokens.
const NOUF = 'نوف السبيعي'
const REPORTS = 'وكيل التقارير v2'
const HELPER = 'مساعد Claude الليلي'
/** Around a name in a sentence (FSI, PDI), so the words after it keep their place. */
const FSI = '\u2068'
const PDI = '\u2069'

type Span = { left: number; right: number }

/** Where an element's text is drawn: its content box, all its text (what overflows included), and
 * its first and last letters as written; and the direction it reads in. */
type Drawn = { direction: string; box: Span; text: Span; first: Span; last: Span }

function drawn(target: Locator): Promise<Drawn> {
  return target.evaluate(async (element) => {
    // Laying the page out starts loading the fonts its text needs: measure once they are in.
    element.getBoundingClientRect()
    await document.fonts.ready
    const style = getComputedStyle(element)
    const outer = element.getBoundingClientRect()
    const box = {
      left: outer.left + parseFloat(style.borderLeftWidth) + parseFloat(style.paddingLeft),
      right: outer.right - parseFloat(style.borderRightWidth) - parseFloat(style.paddingRight),
    }
    const letters: { node: Text; at: number }[] = []
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT)
    for (let node = walker.nextNode() as Text | null; node !== null; node = walker.nextNode() as Text | null) {
      for (let at = 0; at < node.data.length; at++) {
        if (/[\p{L}\p{N}]/u.test(node.data[at]!)) letters.push({ node, at })
      }
    }
    const span = (from: { node: Text; at: number }, to: { node: Text; at: number }) => {
      const range = document.createRange()
      range.setStart(from.node, from.at)
      range.setEnd(to.node, to.at + 1)
      const { left, right } = range.getBoundingClientRect()
      return { left, right }
    }
    const first = letters[0]!
    const last = letters.at(-1)!
    const text = span(first, last)
    return { direction: style.direction, box, text, first: span(first, first), last: span(last, last) }
  })
}

/** One line of Arabic in a list: it reads right to left and starts at the list's left edge, where
 * English names start. */
async function linesUp(target: Locator) {
  const d = await drawn(target)
  expect(d.direction, 'reads right to left').toBe('rtl')
  expect(d.first.left, 'its first letter on the right').toBeGreaterThan(d.last.left)
  expect(Math.abs(d.text.left - d.box.left), 'starts at the left edge, as the list does').toBeLessThan(1)
  return d
}

/** One line of Arabic too long for its place: its beginning shows, and its end is cut. */
async function cutAtItsEnd(target: Locator) {
  const d = await drawn(target)
  expect(d.direction, 'reads right to left').toBe('rtl')
  expect(Math.abs(d.first.right - d.box.right), 'its first letter at the right edge').toBeLessThan(1)
  expect(d.last.right, 'its end is cut, on the left').toBeLessThan(d.box.left)
}

/** Arabic over several lines, or on its own: it reads right to left from the right edge. */
async function fromTheRight(target: Locator) {
  const d = await drawn(target)
  expect(d.direction, 'reads right to left').toBe('rtl')
  expect(d.first.left, 'its first letter on the right').toBeGreaterThan(d.last.left)
  expect(Math.abs(d.text.right - d.box.right), 'starts at the right edge').toBeLessThan(1)
}

/** English: it reads left to right from the left edge. */
async function fromTheLeft(target: Locator) {
  const d = await drawn(target)
  expect(d.direction).toBe('ltr')
  expect(Math.abs(d.text.left - d.box.left), 'starts at the left edge').toBeLessThan(1)
  return d
}

/** Asserts that two names start in one column (layout places boxes at fractions of a pixel). */
function oneColumn(a: number, b: number, what = 'names start in one column') {
  expect(Math.abs(a - b), what).toBeLessThan(0.5)
}

/** Asserts that these parts of an element's text are drawn in this order from left to right. */
async function leftToRight(target: Locator, parts: string[]) {
  const centers = await target.evaluate(async (element, parts) => {
    // Laying the page out starts loading the fonts its text needs: measure once they are in.
    element.getBoundingClientRect()
    await document.fonts.ready
    const nodes: Text[] = []
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT)
    for (let node = walker.nextNode() as Text | null; node !== null; node = walker.nextNode() as Text | null) {
      nodes.push(node)
    }
    return parts.map((part) => {
      const node = nodes.find((n) => n.data.includes(part))
      if (node === undefined) throw new Error(`"${part}" isn't in "${element.textContent}"`)
      const range = document.createRange()
      range.setStart(node, node.data.indexOf(part))
      range.setEnd(node, node.data.indexOf(part) + part.length)
      const { left, right } = range.getBoundingClientRect()
      return (left + right) / 2
    })
  }, parts)
  expect(centers, `${parts.join(' | ')}, from left to right`).toEqual([...centers].sort((a, b) => a - b))
}

/** The direction a field takes from what is typed in it. */
function typedDirection(field: Locator): Promise<string> {
  return field.evaluate((e) => `${getComputedStyle(e).direction} ${getComputedStyle(e).textAlign}`)
}

/** The fonts Chromium drew an element's own text with: [family, whether it is a web font]. */
async function fontsOf(page: Page, selector: string): Promise<[string, boolean][]> {
  await expect(page.locator(selector)).toBeVisible()
  await page.locator(selector).evaluate(async (e) => {
    e.getBoundingClientRect()
    await document.fonts.ready
  })
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('DOM.enable')
  await cdp.send('CSS.enable')
  const { root } = await cdp.send('DOM.getDocument', { depth: -1 })
  const { nodeId } = await cdp.send('DOM.querySelector', { nodeId: root.nodeId, selector })
  const used = await cdp.send('CSS.getPlatformFontsForNode', { nodeId })
  await cdp.detach()
  return used.fonts.map((f) => [f.familyName, f.isCustomFont] as [string, boolean]).sort()
}

const sidebar = (page: Page) => page.getByRole('navigation', { name: 'Workspace' })
const row = (within: Locator, title: string) => within.locator('a.li').filter({ hasText: title }).locator('.t')
const card = (page: Page, title: string) =>
  page.locator('.board .card').filter({ has: page.getByText(title, { exact: true }) })

test('joining with an Arabic name, then the sidebar, Home, Assigned to me and Pinned, in an Arabic workspace', async ({
  page,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const workspace = 'استوديو أكمي'
  await call(o, 'PATCH', `/workspaces/${o.ws}`, { name: workspace })
  try {
    const p = await project(o, PROJECT, 'RTLH')
    const ln = await lanes(o, p)
    const { token } = await call<{ token: string }>(o, 'POST', `/workspaces/${o.ws}/invites`, {
      role: 'member',
      projects: [{ project_id: p.id, role: 'editor' }],
    })
    const problems = await watch(page)

    // The invite: who invites to which workspace, and the project, each in its own direction.
    await page.goto(`/join#${token}`)
    const from = page.getByText(`${OWNER.name} invited you to ${workspace}`, { exact: true })
    await expect(from).toBeVisible()
    await leftToRight(from, ['Maya', 'to', 'أكمي', 'استوديو'])
    await leftToRight(page.getByRole('list', { name: 'Projects' }).getByRole('listitem'), [
      'الإطلاق',
      'خطة',
      'editor',
    ])
    const name = page.getByLabel('Your name')
    await name.fill('نورة العتيبي')
    expect(await typedDirection(name)).toBe('rtl start')
    await page.getByLabel('Email').fill('noura.rtl@example.com')
    await page.getByLabel(/^Password/).fill(PASSWORD)
    await page.getByRole('button', { name: `Join ${workspace}` }).click()

    // Home greets her by her first name, after the comma.
    await expect(greeting(page)).toHaveText(/, نورة$/)
    await leftToRight(greeting(page), [',', 'ة', 'ن'])
    const menu = sidebar(page).getByRole('button', { name: workspace, exact: true })
    await linesUp(menu.locator('b'))
    await linesUp(sidebar(page).getByRole('link', { name: PROJECT }).locator('.t'))
    await leftToRight(sidebar(page).locator('.me bdi'), ['العتيبي', 'نورة'])

    const people = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
    const noura = people.find((person) => person.email === 'noura.rtl@example.com')!
    await task(o, p, { title: MIXED, assignee_id: noura.id, lane_id: ln.todo })
    await task(o, p, { title: LONG, assignee_id: noura.id, lane_id: ln.doing })
    const harakat = await task(o, p, { title: HARAKAT, lane_id: ln.backlog })
    await task(o, p, { title: ENGLISH, assignee_id: noura.id, lane_id: ln.todo })
    const pinned = await page.request.post(`/api/v1/workspaces/${o.ws}/pins`, {
      data: { project_id: p.id, kind: 'task', item_id: harakat.id },
    })
    expect(pinned.ok(), await pinned.text()).toBe(true)

    // Home's cards are narrow: the long title is cut at its end.
    const assigned = page.getByRole('region', { name: 'Assigned to me' })
    await expect(row(assigned, LONG)).toBeVisible()
    const mixed = await linesUp(row(assigned, MIXED))
    await leftToRight(row(assigned, MIXED), ['اليوم', 'W', '2', 'راجع'])
    oneColumn((await fromTheLeft(row(assigned, ENGLISH))).text.left, mixed.text.left)
    await cutAtItsEnd(row(assigned, LONG))
    await linesUp(page.locator('a.card2').filter({ hasText: PROJECT }).locator('.name'))

    // Assigned to me is wide: the long title fits, and starts where the others do.
    await sidebar(page).getByRole('link', { name: /^Assigned to me/ }).click()
    const list = page.getByRole('main')
    await expect(row(list, LONG)).toBeVisible()
    const long = await linesUp(row(list, LONG))
    oneColumn((await linesUp(row(list, MIXED))).text.left, long.text.left)
    oneColumn((await fromTheLeft(row(list, ENGLISH))).text.left, long.text.left)

    await sidebar(page).getByRole('link', { name: /^Pinned/ }).click()
    await expect(row(list, HARAKAT)).toBeVisible()
    await linesUp(row(list, HARAKAT))
    expect(problems).toEqual([])
  } finally {
    await call(o, 'PATCH', `/workspaces/${o.ws}`, { name: WORKSPACE })
  }
})

test('the board, the work item sheet and New work item, with Arabic titles, notes, lanes, labels and modules', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const p = await project(o, PROJECT, 'RTLB')
  const ln = await lanes(o, p)
  await call(o, 'PATCH', `/lanes/${ln.doing}`, { name: 'قيد العمل' })
  const design = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'تصميم' })
  const urgent = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'عاجل جداً' })
  const launch = await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'الإطلاق الأول' })
  const noura = await join(o, playwright, baseURL!, { name: 'نورة العتيبي', email: 'noura.board@example.com' })
  const notes = [
    '## ملاحظات المراجعة',
    '',
    'راجع **العنوان** و`WEB-12` قبل النشر',
    '',
    '- البند الأول: ١٢ صفحة',
    '- [ ] مهمة لم تنته',
    '',
    '> اقتباس: الشريط على اليمين.',
    '',
    '1. أولاً',
    '',
    'An English paragraph reads left to right.',
  ].join('\n')
  await task(o, p, {
    title: MIXED,
    notes,
    label_ids: [design.id, urgent.id],
    module_id: launch.id,
    assignee_id: noura.id,
    priority: 'high',
    kind: 'bug',
    lane_id: ln.todo,
  })
  await task(o, p, { title: ENGLISH, lane_id: ln.todo })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto('/w/acme/p/RTLB')

  // The board: the lane's name, cards' titles from their own side, the chips' names.
  await expect(page.getByRole('heading', { level: 1, name: PROJECT })).toBeVisible()
  const laneName = page.getByRole('region', { name: 'قيد العمل' }).locator('h3 [id^="lane-"]')
  expect((await drawn(laneName)).direction).toBe('rtl')
  const item = card(page, MIXED)
  await fromTheRight(item.locator('.ttl'))
  await leftToRight(item.locator('.ttl'), ['اليوم', 'W', '2', 'راجع'])
  await fromTheLeft(card(page, ENGLISH).locator('.ttl'))
  for (const chip of await item.locator('.chip bdi').all()) {
    expect((await drawn(chip)).direction, (await chip.textContent()) ?? '').toBe('rtl')
  }
  await expect(item.locator('.chip bdi')).toHaveText(['تصميم', 'عاجل جداً', 'الإطلاق الأول'])
  await leftToRight(item.getByRole('img', { name: 'نورة العتيبي' }), ['ا', 'ن'])

  // The sheet: the title and notes as typed and as read, block by block.
  await item.getByRole('link').click()
  const sheet = page.getByRole('dialog', { name: `RTLB-1 ${MIXED}` })
  await expect(sheet).toBeVisible()
  expect(await typedDirection(sheet.getByRole('textbox', { name: 'Title', exact: true }))).toBe('rtl start')
  // The notes are edited in place, as a page is: each block takes its own direction.
  const formatted = sheet.getByRole('textbox', { name: 'Notes', exact: true })
  expect(await typedDirection(formatted.locator(':scope > *').first())).toBe('rtl start')
  await fromTheRight(formatted.locator('h2'))
  await fromTheRight(formatted.locator('p').first())
  await leftToRight(formatted.locator('p').first(), ['النشر', 'WEB', 'العنوان', 'راجع'])
  await fromTheRight(formatted.locator('li').first())
  await leftToRight(formatted.locator('li.task'), ['تنته', '☐'])
  await fromTheRight(formatted.locator('blockquote p'))
  const bar = await formatted
    .locator('blockquote')
    .evaluate((e) => [getComputedStyle(e).borderRightWidth, getComputedStyle(e).borderLeftWidth])
  expect(bar, 'the quote’s bar is on the right').toEqual(['3px', '0px'])
  await expect(formatted.locator('ol')).toHaveAttribute('dir', 'rtl')
  await fromTheLeft(formatted.locator('p').last())
  await expect(sheet.getByRole('combobox', { name: 'Assignee', exact: true })).toHaveValue(noura.id)
  for (const label of ['تصميم', 'عاجل جداً']) {
    const box = sheet.getByRole('group', { name: 'Labels' }).getByRole('checkbox', { name: label, exact: true })
    await expect(box).toBeChecked()
  }
  await page.keyboard.press('Escape')
  await expect(sheet).toHaveCount(0)

  // New work item: the project's name in the heading, and what is typed.
  await page.keyboard.press('c')
  const dialog = page.getByRole('dialog', { name: `New work item in ${PROJECT}` })
  await expect(dialog).toBeVisible()
  await leftToRight(dialog.getByRole('heading'), ['in', 'الإطلاق', 'خطة'])
  const title = dialog.getByRole('textbox', { name: 'Title', exact: true })
  await title.fill('مهمة جديدة عن WEB-3')
  expect(await typedDirection(title)).toBe('rtl start')
  await dialog.getByRole('textbox', { name: 'Notes' }).fill('ملاحظة قصيرة')
  expect(await typedDirection(dialog.getByRole('textbox', { name: 'Notes' }))).toBe('rtl start')
  await dialog.getByRole('button', { name: 'Create' }).click()
  await expect(dialog).toHaveCount(0)
  const made = card(page, 'مهمة جديدة عن WEB-3')
  await expect(made.locator('.mono'), 'numbered by the server').toHaveText('RTLB-3')
  await fromTheRight(made.locator('.ttl'))
  expect(problems).toEqual([])
})

test('Labels and modules, the archive, the delete question, New project and Cmd-K, with Arabic names', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const guide = 'دليل المستخدم'
  const p = await project(o, guide, 'RTLS')
  const ln = await lanes(o, p)
  const design = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'تصميم' })
  await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Design' })
  await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'الإصدار الأول' })
  await task(o, p, { title: 'مهمة بتصميم', label_ids: [design.id], lane_id: ln.todo })
  for (const title of ['مهمة قديمة مؤرشفة', 'An old English item']) {
    const old = await task(o, p, { title, lane_id: ln.done })
    await call(o, 'POST', `/tasks/${old.id}/archive`)
  }
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const main = page.getByRole('main')
  await page.goto('/w/acme/p/RTLS/labels')

  // Labels and modules: names in one column, whatever their script; renaming and adding in Arabic.
  const labels = main.getByRole('region', { name: 'Labels' })
  const arabic = await linesUp(labels.locator('.t', { hasText: 'تصميم' }))
  oneColumn((await fromTheLeft(labels.locator('.t', { hasText: 'Design' }))).text.left, arabic.text.left)
  await linesUp(main.getByRole('region', { name: 'Modules' }).locator('.t', { hasText: 'الإصدار الأول' }))
  await labels.getByRole('button', { name: 'Rename تصميم' }).click()
  const renaming = labels.getByRole('textbox', { name: 'New name for the label تصميم' })
  await expect(renaming).toHaveValue('تصميم')
  expect(await typedDirection(renaming)).toBe('rtl start')
  await renaming.press('Escape')
  const adding = labels.getByRole('textbox', { name: 'New label' })
  await adding.fill('عاجل')
  expect(await typedDirection(adding)).toBe('rtl start')
  await adding.press('Enter')
  await linesUp(labels.locator('.t', { hasText: 'عاجل' }))

  // The question before deleting a label that work items use names it in the sentence.
  await labels.getByRole('button', { name: 'Delete تصميم' }).click()
  const question = page.getByRole('dialog', { name: 'Delete the label تصميم?' })
  await expect(question).toBeVisible()
  await leftToRight(question.getByRole('heading'), ['label', 'تصميم', '?'])
  await question.getByRole('button', { name: 'Cancel' }).click()

  // The archive: rows in one column.
  await page.goto('/w/acme/p/RTLS/archive')
  await expect(row(main, 'مهمة قديمة مؤرشفة')).toBeVisible()
  const archived = await linesUp(row(main, 'مهمة قديمة مؤرشفة'))
  oneColumn((await fromTheLeft(row(main, 'An old English item'))).text.left, archived.text.left)

  // Cmd-K: what is typed, a command that names the project in its sentence, and names in one
  // column; Arabic is found without its hamza.
  await page.keyboard.press('ControlOrMeta+k')
  const search = page.getByRole('combobox', { name: 'Search' })
  await search.fill('دليل')
  expect(await typedDirection(search)).toBe('rtl start')
  const results = page.getByRole('listbox', { name: 'Results' })
  const command = results.getByRole('option', { name: `New Work Item in ${guide}…` })
  await leftToRight(command.locator('.t'), ['in', 'المستخدم', 'دليل', '…'])
  const found = await linesUp(results.locator('.t').filter({ hasText: new RegExp(`^${guide}$`) }))
  await search.fill('الاصدار')
  const moduleRow = results.locator('.t').filter({ hasText: /^الإصدار الأول$/ })
  await expect(moduleRow).toBeVisible()
  oneColumn((await linesUp(moduleRow)).text.left, found.text.left)
  await search.fill('بتصميم')
  const itemRow = results.locator('.t').filter({ hasText: /^مهمة بتصميم$/ })
  await expect(itemRow).toBeVisible()
  await linesUp(itemRow)
  await page.keyboard.press('Escape')

  // New project with an Arabic name: the key comes from no letters of it, and the new project's
  // name lines up in the sidebar.
  await page.keyboard.press('Shift+C')
  const made = page.getByRole('dialog', { name: 'New project' })
  const named = made.getByRole('textbox', { name: 'Name' })
  await named.fill('حملة الربيع')
  expect(await typedDirection(named)).toBe('rtl start')
  await expect(made.getByText(/^Leave empty to use PRJ\d*\.$/)).toBeVisible()
  await made.getByRole('button', { name: 'Create' }).click()
  await expect(page).toHaveURL(/\/w\/acme\/p\/PRJ\d*$/)
  await expect(main.getByRole('heading', { level: 1, name: 'حملة الربيع' })).toBeVisible()
  await linesUp(sidebar(page).getByRole('link', { name: 'حملة الربيع' }).locator('.t'))
  expect(problems).toEqual([])
})

test('Members, Invites, the invite and reset dialogs, Members & access, the audit log and Account, with Arabic names', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const garden = await project(o, GARDEN, 'RTLG', 'private')
  await project(o, 'Rtl English garden', 'RTLE', 'private')
  const ln = await lanes(o, garden)
  const salma = await join(o, playwright, baseURL!, { name: SALMA, email: 'salma.rtl@example.com', role: 'admin' })
  const layla = await join(o, playwright, baseURL!, {
    name: LAYLA,
    email: 'layla.rtl@example.com',
    role: 'guest',
    projects: [{ project_id: garden.id, role: 'editor' }],
  })
  await join(o, playwright, baseURL!, { name: HIND, email: 'hind.rtl@example.com' })
  const ray = await join(o, playwright, baseURL!, {
    name: 'Ray English',
    email: 'ray.rtl@example.com',
    projects: [{ project_id: garden.id, role: 'viewer' }],
  })
  // What the audit log says, in Arabic and English: an admin with an Arabic name changes a role in
  // the Arabic project and makes an invite; the owner makes one too, and deactivates the guest,
  // whose open work goes back.
  await call(salma, 'PUT', `/projects/${garden.id}/members/${ray.id}`, { role: 'editor' })
  await call(salma, 'POST', `/workspaces/${o.ws}/invites`, { role: 'member', projects: [] })
  await call(o, 'POST', `/workspaces/${o.ws}/invites`, { role: 'member', projects: [] })
  await task(o, garden, { title: 'سقي الورد', lane_id: ln.todo, assignee_id: layla.id })
  await call(o, 'POST', `/workspaces/${o.ws}/members/${layla.id}/deactivate`)
  const page = await signedIn(browser, 'salma.rtl@example.com')
  const problems = await watch(page)
  const main = page.getByRole('main')
  /** A name in its row of a table: the row is found by the name. */
  const named = (name: string, column = 0) =>
    main
      .getByRole('row')
      .filter({ has: page.getByText(name, { exact: true }) })
      .getByRole('cell')
      .nth(column)
      .getByText(name, { exact: true })

  // Members: Arabic names read right to left and start where the English ones do.
  await sidebar(page).getByRole('link', { name: /^Members/ }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Members' })).toBeVisible()
  const english = await fromTheLeft(named('Ray English'))
  for (const name of [SALMA, LAYLA, HIND]) oneColumn((await linesUp(named(name))).text.left, english.text.left)

  // A reset link names its person in the middle of English, in order.
  await main.getByRole('button', { name: `Reset link for ${HIND}` }).click()
  const reset = page.getByRole('dialog', { name: `Reset link for ${HIND}` })
  await leftToRight(reset.getByRole('heading'), ['Reset', 'العلي', 'هند'])
  await leftToRight(reset.getByText(/^Works once/), ['Give', 'العلي', 'هند', 'yourself'])
  await reset.getByRole('button', { name: 'Done' }).click()

  // Invites: who made each link, in either language, from one column; the dialog's projects too.
  await sidebar(page).getByRole('link', { name: /^Invites/ }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Invites' })).toBeVisible()
  oneColumn((await linesUp(named(SALMA, 2))).text.left, (await fromTheLeft(named(OWNER.name, 2).first())).text.left)
  await main.getByRole('button', { name: 'Invite people' }).click()
  const dialog = page.getByRole('dialog', { name: 'Invite people' })
  const projectName = (name: string) =>
    dialog.getByRole('listitem').getByText(name, { exact: true })
  const arabic = await linesUp(projectName(GARDEN))
  oneColumn(arabic.text.left, (await fromTheLeft(projectName('Rtl English garden'))).text.left)
  await expect(dialog.getByRole('combobox', { name: `Role in ${GARDEN}` })).toHaveValue('editor')
  await page.keyboard.press('Escape')

  // The Arabic project's Members & access: names as on Members; the add menu isolates each name, so
  // the role after it stays after it.
  await sidebar(page).getByRole('link', { name: GARDEN }).click()
  await page.getByRole('navigation', { name: 'Project' }).getByRole('link', { name: 'Members & access' }).click()
  await expect(page.getByRole('heading', { name: 'People and what they can do' })).toBeVisible()
  oneColumn((await linesUp(named(LAYLA))).text.left, (await fromTheLeft(named('Ray English'))).text.left)
  await expect(page.getByLabel('Person to add').locator('option', { hasText: HIND })).toHaveText(
    `${FSI}${HIND}${PDI} (member)`,
  )

  // The audit log: who, from one column whatever the language; what, with each name in its place.
  await sidebar(page).getByRole('link', { name: 'Audit log' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Audit log' })).toBeVisible()
  /** The row that says all these, and its cells. */
  const entry = (...texts: string[]) =>
    texts.reduce((row, text) => row.filter({ hasText: text }), main.getByRole('row')).getByRole('cell')
  const what = (...texts: string[]) => entry(...texts).nth(2)
  await leftToRight(what('Deactivated', LAYLA), ['Deactivated', 'القحطاني', 'ليلى', ';', '1', 'open'])
  await leftToRight(what('to editor on', 'Ray English'), ['Set', 'Ray', 'editor', 'المجتمع', 'حديقة'])
  await leftToRight(entry('Joined as guest', LAYLA).nth(1), ['القحطاني', 'ليلى', 'deactivated'])
  const who = entry('to editor on', 'Ray English').nth(1).getByText(SALMA, { exact: true })
  const maya = entry('Deactivated', LAYLA).nth(1).getByText(OWNER.name, { exact: true })
  oneColumn((await linesUp(who)).text.left, (await fromTheLeft(maya)).text.left)

  // Account: the name over the email, from one edge; the name field writes right to left.
  await sidebar(page).getByRole('link', { name: 'Account' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Account' })).toBeVisible()
  const header = main.locator('.account > .row').first()
  const shown = await linesUp(header.locator('b'))
  oneColumn(shown.text.left, (await fromTheLeft(header.locator('.muted'))).text.left)
  const field = page.getByLabel('Name', { exact: true })
  await expect(field).toHaveValue(SALMA)
  expect(await typedDirection(field)).toBe('rtl start')
  expect(problems).toEqual([])
})

test('chat with Arabic names, channels and messages: the sidebar, a channel, who is typing, @, the dialogs, Cmd-K and Mentioned in', async ({
  browser,
  playwright,
  baseURL,
}) => {
  test.slow()
  const o = await owner(playwright, baseURL!)
  const reem = await join(o, playwright, baseURL!, { name: REEM, email: 'reem.chat@example.com' })
  const khalid = await join(o, playwright, baseURL!, { name: KHALID, email: 'khalid.chat@example.com' })
  const tom = await join(o, playwright, baseURL!, { name: 'Tom Plainword', email: 'tom.chat@example.com' })
  const p = await project(o, 'مشروع الحوار', 'RTLC')
  await task(o, p, { title: 'مراجعة الألوان' })
  const channel = (who: typeof o, body: object) =>
    call<ChannelRecord>(who, 'POST', `/workspaces/${o.ws}/channels`, body)
  const team = await channel(khalid, { kind: 'public', name: 'فريق التصميم', topic: 'نقاش التصميم والألوان' })
  const english = await channel(tom, { kind: 'public', name: 'rtl-chat-english' })
  await channel(reem, { kind: 'private', name: 'خاص', members: [khalid.id, tom.id] })
  for (const who of [khalid, tom]) await call(who, 'POST', `/workspaces/${o.ws}/dms`, { user_id: reem.id })
  const post = (who: typeof o, c: ChannelRecord, body: string) =>
    call(who, 'POST', `/channels/${c.id}/messages`, { body })
  await post(khalid, team, 'أهلاً بالجميع، هذا نقاش التصميم')
  await post(tom, team, ENGLISH)
  await post(khalid, team, 'راجع @RTLC-1 اليوم')
  await post(tom, team, `Thanks @[${REEM}](user:${reem.id}) for the review`)
  await post(tom, english, 'See @RTLC-1 too')
  const page = await signedIn(browser, 'reem.chat@example.com')
  const problems = await watch(page)

  // The sidebar: Arabic channels and people start where English ones do.
  const channels = sidebar(page).getByRole('list', { name: 'Channels' })
  const channelRow = (name: string) => channels.getByRole('link', { name: new RegExp(`^(Private )?${name}( |$)`) })
  const arabicChannel = await linesUp(channelRow('فريق-التصميم').locator('.t'))
  oneColumn(arabicChannel.text.left, (await fromTheLeft(channelRow('rtl-chat-english').locator('.t'))).text.left)
  oneColumn((await linesUp(channelRow('خاص').locator('.t'))).text.left, arabicChannel.text.left)
  const dms = sidebar(page).getByRole('list', { name: 'Direct messages' })
  const dmName = (name: string) => dms.getByRole('link', { name: new RegExp(name) }).locator('.t')
  oneColumn((await linesUp(dmName(KHALID))).text.left, (await fromTheLeft(dmName('Tom Plainword'))).text.left)

  // A channel: its name and topic read right to left; Arabic messages from the right, English ones
  // from the left; a work item or a person mentioned keeps its place in the sentence; the authors
  // start in one column.
  await channelRow('فريق-التصميم').click()
  const head = page.getByRole('main').locator('.head')
  await linesUp(head.getByRole('heading', { level: 1 }))
  await linesUp(head.locator('.muted'))
  const said = (text: string) => page.locator('.msg').filter({ hasText: text })
  await fromTheRight(said('أهلاً بالجميع').locator('.md p'))
  await fromTheLeft(said(ENGLISH).locator('.md p'))
  await fromTheRight(said('اليوم').locator('.md p'))
  await leftToRight(said('اليوم').locator('.md p'), ['اليوم', 'الألوان', 'مراجعة', 'RTLC', 'راجع'])
  await fromTheLeft(said('Thanks').locator('.md p'))
  await leftToRight(said('Thanks').locator('.md p'), ['Thanks', 'الشمري', 'ريم', 'for'])
  oneColumn(
    (await linesUp(said('أهلاً بالجميع').locator('.who'))).text.left,
    (await fromTheLeft(said(ENGLISH).locator('.who'))).text.left,
  )

  // Who is typing: the name in its own direction, the words after it after it.
  const khalids = await signedIn(browser, 'khalid.chat@example.com')
  await khalids.goto(`/w/acme/c/${team.id}`)
  await khalids.getByRole('textbox', { name: 'Message #فريق-التصميم' }).pressSequentially('سأكتب')
  await expect(page.locator('.typing')).toContainText('is typing…')
  await leftToRight(page.locator('.typing'), ['الزهراني', 'خالد', 'is', 'typing'])

  // The composer writes right to left once Arabic is typed; @ suggests Arabic and English names
  // from one column.
  const composer = page.getByRole('textbox', { name: 'Message #فريق-التصميم' })
  await composer.pressSequentially('نص عربي')
  expect(await typedDirection(composer.locator('p').first())).toBe('rtl start')
  await composer.fill('')
  // The list opens by the caret (as in a page), so each list where it was typed: in each, the name
  // starts in the same column of the list.
  await composer.pressSequentially('@خال')
  const mentions = page.getByRole('listbox', { name: 'Mentions' })
  const suggested = await linesUp(mentions.getByRole('option', { name: KHALID }).locator('.t'))
  const khalidList = (await mentions.boundingBox())!.x
  await composer.fill('')
  await composer.pressSequentially('@Tom')
  const tomSuggested = await fromTheLeft(mentions.getByRole('option', { name: 'Tom Plainword' }).locator('.t'))
  const tomList = (await mentions.boundingBox())!.x
  oneColumn(suggested.text.left - khalidList, tomSuggested.text.left - tomList)
  await composer.fill('')
  await composer.fill('')

  // The dialogs: people from one column; names and topics typed right to left.
  await sidebar(page).getByRole('button', { name: 'New message' }).click()
  const whom = page.getByRole('dialog', { name: 'New message' }).getByRole('list', { name: 'People' })
  const person = (list: Locator, name: string) => list.getByRole('button', { name: new RegExp(name) }).locator('.t')
  const arabicName = await linesUp(person(whom, KHALID))
  oneColumn(arabicName.text.left, (await fromTheLeft(person(whom, 'Tom Plainword'))).text.left)
  await page.keyboard.press('Escape')
  await sidebar(page).getByRole('button', { name: 'New channel' }).click()
  const made = page.getByRole('dialog', { name: 'New channel' })
  await made.getByLabel('Name', { exact: true }).pressSequentially('قناة جديدة')
  expect(await typedDirection(made.getByLabel('Name', { exact: true }))).toBe('rtl start')
  await made.getByLabel('Topic', { exact: true }).pressSequentially('عن الألوان')
  expect(await typedDirection(made.getByLabel('Topic', { exact: true }))).toBe('rtl start')
  await made.getByText('Private: only people you add').click()
  const chosen = made.getByRole('list', { name: 'Members (private only)' })
  const box = (name: string) => chosen.getByRole('listitem').filter({ hasText: name }).locator('.t')
  oneColumn((await linesUp(box(KHALID))).text.left, (await fromTheLeft(box('Tom Plainword'))).text.left)
  await page.keyboard.press('Escape')
  await channelRow('خاص').click()
  await page.getByRole('button', { name: '3 members' }).click()
  const inside = page.getByRole('dialog', { name: /Members/ }).getByRole('list', { name: 'Members' })
  const member = (name: string) => inside.getByRole('listitem').filter({ hasText: name }).locator('.t')
  oneColumn((await linesUp(member(KHALID))).text.left, (await fromTheLeft(member('Tom Plainword'))).text.left)
  await page.keyboard.press('Escape')
  await page.getByRole('main').locator('.head').getByRole('button', { name: 'Edit' }).click()
  const edit = page.getByRole('dialog', { name: /Edit/ })
  await expect(edit.getByLabel('Name', { exact: true })).toHaveValue('خاص')
  expect(await typedDirection(edit.getByLabel('Name', { exact: true }))).toBe('rtl start')
  await page.keyboard.press('Escape')

  // Cmd-K: an Arabic channel and people as in the sidebar (the channel's # before its name, so on
  // its right); a message found keeps its parts in order, each in its own direction.
  await page.keyboard.press('ControlOrMeta+k')
  const k = page.getByRole('dialog', { name: 'Search' })
  const field = k.getByRole('combobox', { name: 'Search' })
  const found = (group: string) =>
    k.getByRole('listbox', { name: 'Results' }).getByRole('group', { name: group, exact: true }).getByRole('option')
  await field.fill('فريق')
  await expect(found('Channels').first()).toHaveAccessibleName('#فريق-التصميم')
  await linesUp(found('Channels').first().locator('.t'))
  await leftToRight(found('Channels').first().locator('.t'), ['التصميم', 'فريق', '#'])
  await field.fill('الزهراني')
  const kPerson = await linesUp(found('People').first().locator('.t'))
  await field.fill('Plainword')
  oneColumn(kPerson.text.left, (await fromTheLeft(found('People').first().locator('.t'))).text.left)
  await field.fill('اليوم')
  await expect(found('Messages')).toHaveCount(1)
  await leftToRight(found('Messages').locator('.t'), [
    'التصميم',
    'فريق',
    '·',
    'الزهراني',
    'خالد',
    ':',
    'اليوم',
    '@',
    'RTLC',
    'راجع',
  ])
  await page.keyboard.press('Escape')

  // A work item's Mentioned in: where it was said, from one column whatever the language; who said
  // it before when.
  await page.goto('/w/acme/p/RTLC?item=RTLC-1')
  const sheet = page.getByRole('dialog', { name: 'RTLC-1 مراجعة الألوان' })
  const mentioned = sheet.getByRole('list', { name: /^Mentioned in/ }).getByRole('listitem')
  await expect(mentioned).toHaveCount(2)
  const place = (name: string) => mentioned.filter({ hasText: name }).locator('.t')
  const arabicPlace = await linesUp(place('فريق-التصميم'))
  // The English one reads left to right from the column's start, where its # is.
  const englishPlace = await drawn(place('rtl-chat-english'))
  expect(englishPlace.direction).toBe('ltr')
  oneColumn(arabicPlace.text.left, englishPlace.box.left)
  await leftToRight(mentioned.filter({ hasText: 'فريق-التصميم' }).locator('.cnt'), ['الزهراني', 'خالد', '·'])
  expect(problems).toEqual([])
})

test('pages with Arabic titles, text and names: the sidebar, a project’s Docs tab, the page, who is editing, History, Move, Cmd-K, @ and Mentioned in', async ({
  browser,
  playwright,
  baseURL,
}) => {
  test.slow()
  const o = await owner(playwright, baseURL!)
  const fatima = await join(o, playwright, baseURL!, { name: FATIMA, email: 'fatima.pages@example.com' })
  const p = await project(o, LIBRARY, 'RTLD')
  const made = (body: { title: string; project_id?: string; parent_id?: string; content?: string }) =>
    call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, body)
  const guide = await made({ title: 'دليل الانضمام' })
  await made({ title: 'أسئلة شائعة', parent_id: guide.id })
  const plan = await made({ title: 'خطة العمل', project_id: p.id })
  const notes = await made({ title: 'Rtl release notes', project_id: p.id })
  const mention = `@[Rtl release notes](doc:${notes.id})`
  await made({ title: 'Rtl welcome letter', content: `Start with ${mention}.` })
  const text = [
    '## ملخص الأسبوع',
    '',
    `ناقشنا ${mention} مع الفريق اليوم.`,
    '',
    '- البند الأول: ١٢ مهمة',
    '- [x] البند الثاني',
    '',
    '> قرار: نؤجل الموعد أسبوعاً.',
    '',
    'An English paragraph reads left to right.',
  ].join('\n')
  const minutes = await made({ title: MINUTES, project_id: p.id, parent_id: plan.id, content: text })
  // Fatima saves a version of it.
  const saved = `${text}\n\nأضافت فاطمة سطراً.`
  await call(fatima, 'PUT', `/docs/${minutes.id}/content`, { base_version: 1, content: saved })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  const main = page.getByRole('main')
  const titled = (within: Locator, title: string) => within.locator('a').filter({ hasText: title }).locator('.t')

  // The sidebar's pages: Arabic and English titles from one column; a page under another starts
  // further in, on the left, whatever its script.
  const docs = sidebar(page).getByRole('list', { name: 'Docs' })
  const arabicPage = await linesUp(titled(docs, 'دليل الانضمام'))
  oneColumn((await fromTheLeft(titled(docs, 'Rtl welcome letter'))).text.left, arabicPage.text.left)
  const under = await linesUp(titled(docs, 'أسئلة شائعة'))
  oneColumn(under.text.left, arabicPage.text.left + 14, 'a page under another starts 14 px further in')

  // Fatima edits the minutes; her session types on, so nothing is saved meanwhile.
  const fatimas = await client(baseURL!, 'fatima.pages@example.com')
  expect(fatimas.session.startEditing(minutes.id)).toBe(true)
  let typed = `${saved}\n\nتكتب فاطمة الآن`
  fatimas.session.typeDoc(minutes.id, typed)
  const typing = setInterval(() => fatimas.session.typeDoc(minutes.id, (typed += '.')), 300)
  const head = main.locator('.head')
  const title = head.getByRole('heading', { level: 1 })
  try {
    // A project's Docs tab: titles from one column; who is editing a page, before what they do.
    await page.goto('/w/acme/p/RTLD/docs')
    const tab = main.getByRole('list', { name: 'Pages' })
    const arabicRow = await linesUp(row(tab, 'خطة العمل'))
    oneColumn((await fromTheLeft(row(tab, 'Rtl release notes'))).text.left, arabicRow.text.left)
    const editing = tab.getByRole('listitem').filter({ hasText: MINUTES }).locator('.who')
    await expect(editing).toHaveText(`${FATIMA} is editing`)
    await leftToRight(editing, ['الدوسري', 'فاطمة', 'is', 'editing'])

    // The page: where it is, each name in its own direction and in order from the project; its
    // title; who is editing it, before what they do.
    await row(tab, MINUTES).click()
    await expect(title).toHaveText(MINUTES)
    await leftToRight(head.locator('.place'), ['الفريق', 'مكتبة', 'العمل', 'خطة'])
    expect((await drawn(title)).direction).toBe('rtl')
    await leftToRight(title, ['الأسبوعي', 'الاجتماع', 'محضر'])
    const banner = main.locator('.lease > :not(.av)')
    await expect(banner).toContainText(`${FATIMA} is editing.`)
    await leftToRight(banner, ['الدوسري', 'فاطمة', 'is', 'editing'])
  } finally {
    clearInterval(typing)
  }

  // She stops: her lease ends with her connection, and the page opens to edit for Maya, formatted as
  // it reads. The title is typed in its own direction.
  fatimas.session.stop()
  const titleField = page.getByRole('textbox', { name: 'Page title' })
  await expect(titleField).toHaveValue(MINUTES, { timeout: 40_000 })
  expect(await typedDirection(titleField)).toBe('rtl start')
  const formatted = page.getByRole('textbox', { name: 'Page text' })
  await expect(formatted.locator('p').filter({ hasText: 'ناقشنا' })).toBeVisible()

  // The text as it reads, block by block, in the editor as on the formatted page: Arabic from the
  // right, English from the left; the page it mentions keeps its place in the sentence; a done
  // item's box is on the right; the quote's bar is on the right.
  await fromTheRight(formatted.locator('h2'))
  const discussed = formatted.locator('p').filter({ hasText: 'ناقشنا' })
  await fromTheRight(discussed)
  await leftToRight(discussed, ['اليوم', 'الفريق', 'مع', 'Rtl', 'notes', 'ناقشنا'])
  await fromTheRight(formatted.locator('li').first())
  await leftToRight(formatted.locator('li.task'), ['الثاني', 'البند', '☑'])
  await fromTheRight(formatted.locator('blockquote p'))
  const bar = await formatted
    .locator('blockquote')
    .evaluate((e) => [getComputedStyle(e).borderRightWidth, getComputedStyle(e).borderLeftWidth])
  expect(bar, 'the quote’s bar is on the right').toEqual(['3px', '0px'])
  await fromTheLeft(formatted.locator('p').filter({ hasText: 'An English paragraph' }))

  // History: who saved each version, the name in its place in the sentence.
  await head.getByRole('button', { name: 'History', exact: true }).click()
  const history = page.getByRole('dialog', { name: `History of ${MINUTES}` })
  await leftToRight(history.getByRole('heading'), ['History', 'of', 'الأسبوعي', 'الاجتماع', 'محضر'])
  const versions = history.getByRole('list', { name: 'Versions' }).getByRole('listitem')
  await expect(versions.filter({ hasText: `Created by ${OWNER.name}` })).toHaveCount(1)
  const edited = versions.filter({ hasText: FATIMA }).first().locator('.t')
  await fromTheLeft(edited)
  await leftToRight(edited, ['Edited', 'by', 'الدوسري', 'فاطمة'])
  await page.keyboard.press('Escape')
  await expect(history).toHaveCount(0)

  // Move: the project in its sentence, and the pages it can go under from one column.
  await head.getByRole('button', { name: 'Move…' }).click()
  const move = page.getByRole('dialog', { name: `Move ${MINUTES}` })
  await leftToRight(move.getByRole('heading'), ['Move', 'الأسبوعي', 'الاجتماع', 'محضر'])
  const places = move.getByRole('list', { name: 'Places' })
  const top = places.getByRole('button', { name: `Top of ${LIBRARY}` }).locator('.t')
  await leftToRight(top, ['Top', 'of', 'الفريق', 'مكتبة'])
  const here = await linesUp(places.getByRole('button', { name: /^خطة العمل/ }).locator('.t'))
  const english = places.getByRole('button', { name: 'Rtl release notes' }).locator('.t')
  oneColumn((await fromTheLeft(english)).text.left, here.text.left)
  await page.keyboard.press('Escape')
  await expect(move).toHaveCount(0)

  // Cmd-K: a command that names the project in its sentence; pages found by title or by what they
  // say (without hamza or tanween), from one column whatever their script.
  await page.keyboard.press('ControlOrMeta+k')
  const k = page.getByRole('dialog', { name: 'Search' })
  const field = k.getByRole('combobox', { name: 'Search' })
  const found = (group: string) =>
    k.getByRole('listbox', { name: 'Results' }).getByRole('group', { name: group, exact: true }).getByRole('option')
  await field.fill('مكتبة')
  expect(await typedDirection(field)).toBe('rtl start')
  const command = found('Commands').filter({ hasText: 'New Page in' }).locator('.t')
  await leftToRight(command, ['New', 'in', 'الفريق', 'مكتبة'])
  await field.fill('اسبوعا')
  await expect(found('Pages')).toHaveCount(1)
  await expect(found('Pages')).toHaveAccessibleName(MINUTES)
  const foundPage = await linesUp(found('Pages').locator('.t'))
  await field.fill('Rtl release')
  const foundEnglish = found('Pages').filter({ hasText: 'Rtl release notes' }).locator('.t')
  oneColumn((await fromTheLeft(foundEnglish)).text.left, foundPage.text.left)
  await page.keyboard.press('Escape')
  await expect(k).toHaveCount(0)

  // @ in the editor offers the project's pages first, their titles from one column whatever their
  // script; an Arabic title is found as typed.
  await formatted.locator('p').filter({ hasText: 'An English paragraph' }).click()
  await page.keyboard.press('ControlOrMeta+End')
  await page.keyboard.type('\n@')
  const mentions = page.getByRole('listbox', { name: 'Mentions' })
  const offered = (title: string) => mentions.getByRole('option', { name: title }).locator('.t')
  const arabicOffered = await linesUp(offered('خطة العمل'))
  oneColumn((await fromTheLeft(offered('Rtl release notes'))).text.left, arabicOffered.text.left)
  await page.keyboard.type('خطة')
  await expect(mentions.getByRole('option')).toHaveCount(1)
  await linesUp(offered('خطة العمل'))
  await page.keyboard.press('Escape')
  await expect(mentions).toHaveCount(0)
  for (let i = 0; i < '\n@خطة'.length; i++) await page.keyboard.press('Backspace')

  // Where a page is mentioned: the Arabic page and the English one, from one column.
  await formatted.getByRole('link', { name: 'Rtl release notes' }).click()
  await expect(title).toHaveAccessibleName('Rtl release notes')
  const mentionedIn = main.getByRole('list', { name: /^Mentioned in/ })
  const arabicPlace = await linesUp(titled(mentionedIn, MINUTES))
  oneColumn((await fromTheLeft(titled(mentionedIn, 'Rtl welcome letter'))).text.left, arabicPlace.text.left)
  expect(problems).toEqual([])
})

test('the page’s editor in Arabic: blocks from the right, `/` finding kinds by Arabic words, the handle and its menu on the right, the bar over Arabic words, harakat in the app’s font', async ({
  browser,
  browserName,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const notebook = await call<DocRecord>(o, 'POST', `/workspaces/${o.ws}/docs`, {
    title: 'دفتر الحديقة',
    content: `## خطة الحديقة\n\nنزرع النعناع مع Omar في الربيع.\n\n- [ ] سقي الأحواض\n\n${HARAKAT}`,
  })
  const page = await signedIn(browser, OWNER.email)
  const problems = await watch(page)
  await page.goto(`/w/acme/d/${notebook.id}`)
  const editor = page.getByRole('textbox', { name: 'Page text' })
  const blocks = editor.locator(':scope > *')
  await expect(blocks).toHaveCount(4)

  // Each block from the right, the English name in its place in the sentence.
  await fromTheRight(blocks.nth(0))
  await fromTheRight(blocks.nth(1))
  await leftToRight(blocks.nth(1), ['الربيع', 'Omar', 'النعناع', 'نزرع'])
  // A checklist's item: its words from the right, its box before them, in the list's indent there.
  const list = (await blocks.nth(2).boundingBox())!
  const item = blocks.nth(2).getByRole('listitem')
  await fromTheRight(item.locator('p'))
  const itemAt = (await item.boundingBox())!
  const tick = (await item.locator('.check').boundingBox())!
  expect(itemAt.x + itemAt.width, 'indented from the right').toBeLessThan(list.x + list.width - 10)
  expect(tick.x, 'the box right of the words').toBeGreaterThanOrEqual(itemAt.x + itemAt.width - 1)
  expect(tick.x + tick.width, 'the box in the indent').toBeLessThanOrEqual(list.x + list.width + 1)
  await fromTheRight(blocks.nth(3))
  if (browserName === 'chromium') {
    const plex: [string, boolean][] = [['IBM Plex Sans Arabic', true]]
    expect(await fontsOf(page, 'main .pm > p:last-child'), 'harakat drawn whole').toEqual(plex)
  }

  // `/` and Arabic words: the kinds they find, the line turned into the one picked, from the right.
  await blocks.nth(3).click()
  await page.keyboard.press('End')
  await page.keyboard.press('Enter')
  await page.keyboard.type('/عنوان')
  const kinds = page.getByRole('listbox', { name: 'Blocks' }).getByRole('option')
  await expect(kinds).toHaveCount(3)
  await page.keyboard.type(' فرعي')
  await expect(kinds).toHaveCount(1)
  await expect(kinds).toHaveAccessibleName('Heading 2')
  await page.keyboard.press('Enter')
  await page.keyboard.type('الأدوات')
  await expect(blocks.nth(4)).toHaveJSProperty('tagName', 'H2')
  await fromTheRight(blocks.nth(4))

  // The handle on the block's right, its grip by the text and + past it (as on an English block's
  // left); the menu along that side, under its grip.
  await blocks.nth(4).hover({ position: { x: 4, y: 4 } })
  const handle = page.locator('.handle')
  await expect(handle).toHaveClass(/\bshow\b/)
  const heading = (await blocks.nth(4).boundingBox())!
  const grip = handle.getByRole('button', { name: 'Block menu' })
  const gripAt = (await grip.boundingBox())!
  expect(gripAt.x).toBeGreaterThanOrEqual(heading.x + heading.width - 1)
  const plusAt = (await handle.getByRole('button', { name: 'Add a block' }).boundingBox())!
  expect(gripAt.x + gripAt.width, 'the grip between the text and +').toBeLessThanOrEqual(plusAt.x + 1)
  await grip.click()
  const menu = page.getByRole('menu', { name: 'Block' })
  await expect(menu).toBeVisible()
  const menuAt = (await menu.boundingBox())!
  expect(Math.abs(menuAt.x + menuAt.width - (gripAt.x + gripAt.width))).toBeLessThan(2)
  expect(menuAt.y).toBeGreaterThanOrEqual(gripAt.y + gripAt.height)
  await menu.getByRole('menuitemradio', { name: 'Heading 3' }).click()
  await expect(blocks.nth(4)).toHaveJSProperty('tagName', 'H3')

  // The bar over Arabic words chosen: bold, over them. First the line's first word, by the page's edge,
  // the first time the bar shows on this page: its buttons side by side there too (its place, worked
  // out from its size, once squeezed it into a column by the edge).
  const choose = (word: string) =>
    blocks.nth(1).evaluate((block, word) => {
      const node = [...block.childNodes].find((n) => n.textContent?.includes(word))!
      const range = document.createRange()
      range.setStart(node, node.textContent!.indexOf(word))
      range.setEnd(node, node.textContent!.indexOf(word) + word.length)
      getSelection()!.removeAllRanges()
      getSelection()!.addRange(range)
      const at = range.getBoundingClientRect()
      return at.x + at.width / 2
    }, word)
  const bar = page.getByRole('toolbar', { name: 'Format' })
  const bold = bar.getByRole('button', { name: 'Bold', exact: true })
  const words = (await blocks.nth(1).boundingBox())!
  /** The bar over the words chosen, whose middle is at `middle` (kept in the page by its edge). */
  const overThem = async (middle: number) => {
    const at = (await bar.boundingBox())!
    expect(at.y + at.height, 'over the words').toBeLessThanOrEqual(words.y + 1)
    expect(at.x, 'over their middle').toBeLessThanOrEqual(middle)
    expect(at.x + at.width, 'over their middle').toBeGreaterThanOrEqual(middle)
  }
  const first = await choose('نزرع')
  await expect(bar).toBeVisible()
  const link = (await bar.getByRole('button', { name: 'Link', exact: true }).boundingBox())!
  expect(Math.abs(link.y - (await bold.boundingBox())!.y), 'side by side').toBeLessThan(1)
  await overThem(first)
  await overThem(await choose('النعناع'))
  await bold.click()
  await expect(blocks.nth(1).locator('strong')).toHaveText('النعناع')

  await expect
    .poll(async () => (await call<DocRecord>(o, 'GET', `/docs/${notebook.id}`)).content)
    .toBe(`## خطة الحديقة\n\nنزرع **النعناع** مع Omar في الربيع.\n\n- [ ] سقي الأحواض\n\n${HARAKAT}\n\n### الأدوات`)
  expect(problems).toEqual([])
})

test('the List, the Overview, Project Settings, Pinned, Manage Projects, the delete question, Import and Cmd-K, with Arabic names', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const workspace = 'استوديو Acme'
  await call(o, 'PATCH', `/workspaces/${o.ws}`, { name: workspace })
  try {
    const p = await project(o, PLAN, 'RTLM')
    await call(o, 'PATCH', `/projects/${p.id}`, { notes: 'خطة نشر الموقع الجديد قبل نهاية الشهر، مع مراجعة كل صفحة.' })
    const ln = await lanes(o, p)
    await call(o, 'PATCH', `/lanes/${ln.doing}`, { name: 'قيد العمل' })
    const design = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'تصميم' })
    const english = await call(o, 'POST', `/projects/${p.id}/labels`, { name: 'Design' })
    const launch = await call(o, 'POST', `/projects/${p.id}/modules`, { name: 'الإطلاق v1' })
    const aisha = await join(o, playwright, baseURL!, { name: AISHA, email: 'aisha.rtl@example.com', role: 'admin' })
    const people = await call<PersonRecord[]>(o, 'GET', `/workspaces/${o.ws}/members`)
    const maya = people.find((person) => person.email === OWNER.email)!
    await task(o, p, {
      title: MIXED,
      label_ids: [design.id],
      module_id: launch.id,
      assignee_id: aisha.id,
      lane_id: ln.todo,
    })
    await task(o, p, { title: ENGLISH, label_ids: [english.id], assignee_id: maya.id, lane_id: ln.todo })
    const harakat = await task(o, p, { title: HARAKAT, lane_id: ln.doing })
    const q = await project(o, 'Rtl English launch', 'RTLN')
    const proofread = await task(o, q, { title: 'Proofread the launch copy', lane_id: (await lanes(o, q)).todo })
    for (const item of [harakat, proofread]) {
      await call(aisha, 'POST', `/workspaces/${o.ws}/pins`, { kind: 'task', item_id: item.id })
    }
    const page = await signedIn(browser, aisha.email)
    const problems = await watch(page)
    const main = page.getByRole('main')

    // The List: a lane's name in its heading, and titles in one column, whatever their script.
    await page.goto('/w/acme/p/RTLM')
    await expect(main.getByRole('heading', { level: 1, name: PLAN })).toBeVisible()
    await page.keyboard.press('Shift+L')
    const doing = main.getByRole('region', { name: 'قيد العمل', exact: true })
    const laneName = await drawn(doing.locator('h3 [id^="list-"]'))
    expect(laneName.direction, 'reads right to left').toBe('rtl')
    expect(laneName.first.left, 'its first letter on the right').toBeGreaterThan(laneName.last.left)
    const todo = main.getByRole('region', { name: 'To Do', exact: true })
    const listed = (within: Locator, title: string) =>
      within.locator('li[data-task]').filter({ hasText: title }).locator('.t')
    const mixed = await linesUp(listed(todo, MIXED))
    await leftToRight(listed(todo, MIXED), ['اليوم', 'W', '2', 'راجع'])
    oneColumn((await fromTheLeft(listed(todo, ENGLISH))).text.left, mixed.text.left)
    oneColumn((await linesUp(listed(doing, HARAKAT))).text.left, mixed.text.left)
    const chips = todo.locator('li[data-task]').filter({ hasText: MIXED }).locator('.chip bdi')
    await expect(chips).toHaveText(['تصميم', 'الإطلاق v1'])
    for (const chip of await chips.all()) {
      expect((await drawn(chip)).direction, (await chip.textContent()) ?? '').toBe('rtl')
    }

    // The Overview: the description from the right edge; lanes, people, labels and modules each in
    // one column.
    await page.keyboard.press('2')
    await expect(page).toHaveURL(/\/w\/acme\/p\/RTLM\/overview$/)
    await fromTheRight(main.locator('p.about'))
    const perLane = main.getByRole('region', { name: 'Per lane' })
    const lane = await linesUp(perLane.locator('.t', { hasText: 'قيد العمل' }))
    oneColumn((await fromTheLeft(perLane.locator('.t', { hasText: 'To Do' }))).text.left, lane.text.left)
    const perPerson = main.getByRole('region', { name: 'Open work per person' })
    const her = await linesUp(perPerson.locator('.t', { hasText: AISHA }))
    oneColumn((await fromTheLeft(perPerson.locator('.t', { hasText: OWNER.name }))).text.left, her.text.left)
    const labels = main.getByRole('region', { name: 'Labels' })
    const label = await linesUp(labels.locator('.t', { hasText: 'تصميم' }))
    oneColumn((await fromTheLeft(labels.locator('.t', { hasText: 'Design' }))).text.left, label.text.left)
    const modules = main.getByRole('region', { name: 'Modules' })
    await linesUp(modules.locator('.t', { hasText: 'الإطلاق v1' }))
    await modules.getByRole('button', { name: 'Pin الإطلاق v1', exact: true }).click()
    await expect(modules.getByRole('button', { name: 'Unpin الإطلاق v1', exact: true })).toBeEnabled()

    // Project Settings: the name and notes take the direction of what is typed; the key reads left
    // to right.
    await page.keyboard.press('Shift+S')
    const settings = page.getByRole('dialog', { name: 'Project Settings' })
    expect(await typedDirection(settings.getByRole('textbox', { name: 'Name', exact: true }))).toBe('rtl start')
    expect(await typedDirection(settings.getByRole('textbox', { name: 'Notes', exact: true }))).toBe('rtl start')
    expect(await typedDirection(settings.getByRole('textbox', { name: 'Key', exact: true }))).toBe('ltr start')
    await page.keyboard.press('Escape')
    await expect(settings).toHaveCount(0)

    // Cmd-K: the project's commands name it in their sentences.
    await page.keyboard.press('ControlOrMeta+k')
    const search = page.getByRole('combobox', { name: 'Search' })
    const results = page.getByRole('listbox', { name: 'Results' })
    await search.fill('Archive')
    await leftToRight(results.getByRole('option', { name: `Archive ${PLAN}` }).locator('.t'), [
      'Archive',
      'النشر',
      'خطة',
    ])
    await search.fill('Delete')
    await leftToRight(results.getByRole('option', { name: `Delete ${PLAN}…` }).locator('.t'), [
      'Delete',
      'النشر',
      'خطة',
      '…',
    ])
    await page.keyboard.press('Escape')

    // Pinned: each project's name over its pins, in one column whatever its script; a module's name
    // in its sentence; the row lifted to drag reads right to left.
    await sidebar(page)
      .getByRole('link', { name: /^Pinned/ })
      .click()
    const group = await linesUp(main.locator('.pgroup h2 .t', { hasText: PLAN }))
    oneColumn(
      (await fromTheLeft(main.locator('.pgroup h2 .t', { hasText: 'Rtl English launch' }))).text.left,
      group.text.left,
    )
    const pinned = await linesUp(row(main, HARAKAT))
    oneColumn((await fromTheLeft(row(main, 'Proofread the launch copy'))).text.left, pinned.text.left)
    const moduleRow = main.locator('a.li').filter({ hasText: 'Module:' })
    await leftToRight(moduleRow.locator('.t'), ['Module', 'v1', 'الإطلاق'])
    const from = (await row(main, HARAKAT).boundingBox())!
    const to = (await moduleRow.boundingBox())!
    await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2)
    await page.mouse.down()
    await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 4 })
    const lifted = page.locator('.lifted .t')
    await expect(lifted).toHaveText(HARAKAT)
    const copy = await drawn(lifted)
    expect(copy.direction, 'reads right to left').toBe('rtl')
    expect(copy.first.left, 'its first letter on the right').toBeGreaterThan(copy.last.left)
    await page.keyboard.press('Escape')
    await expect(lifted).toHaveCount(0)
    await page.mouse.up()
    await expect(page).toHaveURL('/w/acme/pinned')

    // Manage Projects: names in one column, and the row lifted to drag reads right to left; the
    // question before deleting names the project in its sentence, and going back keeps the list.
    await page.keyboard.press('Shift+P')
    const manage = page.getByRole('dialog', { name: 'Manage Projects' })
    const named = await linesUp(manage.locator('.names .t', { hasText: PLAN }))
    oneColumn(
      (await fromTheLeft(manage.locator('.names .t', { hasText: 'Rtl English launch' }))).text.left,
      named.text.left,
    )
    const ours = manage.locator('li[data-row]').filter({ hasText: PLAN })
    await ours.scrollIntoViewIfNeeded()
    const at = (await ours.boundingBox())!
    await page.mouse.move(at.x + 60, at.y + at.height / 2)
    await page.mouse.down()
    await page.mouse.move(at.x + 60, at.y + at.height / 2 + 20, { steps: 4 })
    await expect(lifted).toHaveText(PLAN)
    const moving = await drawn(lifted)
    expect(moving.direction, 'reads right to left').toBe('rtl')
    expect(moving.first.left, 'its first letter on the right').toBeGreaterThan(moving.last.left)
    await page.keyboard.press('Escape')
    await expect(lifted).toHaveCount(0)
    await page.mouse.up()
    await expect(manage).toBeVisible()
    await manage.getByRole('button', { name: `Delete ${PLAN}…`, exact: true }).click()
    const question = page.getByRole('dialog', { name: `Delete “${PLAN}”?` })
    await leftToRight(question.getByRole('heading'), ['Delete', 'v2', 'النشر', 'خطة', '?'])
    await question.getByRole('button', { name: 'Cancel' }).click()
    await expect(manage).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.getByRole('dialog')).toHaveCount(0)

    // Import: the file's name and the workspace's in their sentences, as in a toast; the server is
    // never asked.
    const asked: string[] = []
    await page.route(/\/api\/v1\/workspaces\/[^/]+\/import\?/, (route) => {
      asked.push(route.request().url())
      return route.abort()
    })
    const pick = async (name: string, text: string) => {
      const chooser = page.waitForEvent('filechooser')
      await page.keyboard.press('Alt+Shift+O')
      await (await chooser).setFiles({ name, mimeType: 'application/json', buffer: Buffer.from(text) })
    }
    await pick('نسخة الفريق.json', '{}')
    const importing = page.getByRole('dialog', { name: 'Import “نسخة الفريق.json”?' })
    await leftToRight(importing.getByRole('heading'), ['Import', 'json', 'الفريق', 'نسخة', '?'])
    await importing.getByRole('button', { name: 'Replace All…' }).click()
    const replace = page.getByRole('dialog', { name: `Replace every project in ${workspace}?` })
    await leftToRight(replace.getByRole('heading'), ['in', 'Acme', 'استوديو', '?'])
    await replace.getByRole('button', { name: 'Go Back' }).click()
    await importing.getByRole('button', { name: 'Cancel' }).click()
    await expect(page.getByRole('dialog')).toHaveCount(0)
    await pick('ملاحظات الفريق.txt', 'ملاحظات')
    const refused = page.locator('#toasts .toast').filter({ hasText: 'export file' })
    await expect(refused).toHaveText(`“${FSI}ملاحظات الفريق.txt${PDI}” isn't an OpenBoard export file.`)
    await leftToRight(refused, ['“', 'txt', 'الفريق', 'ملاحظات', '”', 'isn'])
    expect(asked).toEqual([])
    expect(problems).toEqual([])
  } finally {
    await call(o, 'PATCH', `/workspaces/${o.ws}`, { name: WORKSPACE })
  }
})

test('API tokens with Arabic names: Account’s list, New API Token, the token shown once and Revoke', async ({
  browser,
  playwright,
  baseURL,
}) => {
  const o = await owner(playwright, baseURL!)
  const nouf = await join(o, playwright, baseURL!, { name: NOUF, email: 'nouf.rtl@example.com' })
  const tokens = `/workspaces/${o.ws}/api-tokens`
  await call(nouf, 'POST', tokens, { name: 'Nightly report agent', scope: 'read', expires_in_days: 30 })
  await call(nouf, 'POST', tokens, { name: REPORTS, scope: 'write', expires_in_days: null })
  const page = await signedIn(browser, nouf.email)
  const problems = await watch(page)
  await page.goto('/w/acme/account')
  const table = page.getByRole('table', { name: 'API Tokens' })
  const name = (token: string) => table.locator('tbody > tr').filter({ hasText: token }).locator('.name')

  // The list: an Arabic name reads right to left from the column's left edge, where an English
  // one starts, its Latin part where the Arabic puts it.
  const english = await fromTheLeft(name('Nightly report agent'))
  const arabic = await drawn(name(REPORTS))
  const own = await drawn(name(REPORTS).locator('bdi'))
  expect(own.direction, 'reads right to left').toBe('rtl')
  expect(own.first.left, 'its first letter on the right').toBeGreaterThan(own.last.left)
  oneColumn(own.text.left, arabic.box.left, 'starts at the column’s left edge')
  oneColumn(own.text.left, english.text.left)
  await leftToRight(name(REPORTS), ['v2', 'التقارير', 'وكيل'])

  // New API Token: the name takes the direction it is typed in; the token shown once names it in
  // its title as it reads, and the secret and the lines to run read left to right.
  await page.getByRole('button', { name: 'New API Token…' }).click()
  const dialog = page.getByRole('dialog', { name: 'New API Token' })
  const field = dialog.getByLabel('Name', { exact: true })
  await field.fill(HELPER)
  expect(await typedDirection(field)).toBe('rtl start')
  await dialog.getByRole('button', { name: 'Create Token' }).click()
  const ready = page.getByRole('dialog', { name: `“${HELPER}” is ready` })
  await expect(ready).toBeVisible()
  await leftToRight(ready.getByRole('heading'), ['“', 'الليلي', 'Claude', 'مساعد', '” is ready'])
  await fromTheLeft(ready.locator('.secret'))
  await fromTheLeft(ready.locator('.lines'))
  await ready.getByRole('button', { name: 'Done', exact: true }).click()
  await expect(table.locator('tbody > tr .name')).toHaveText([HELPER, REPORTS, 'Nightly report agent'])
  oneColumn((await drawn(name(HELPER).locator('bdi'))).text.left, english.text.left)

  // Revoke asks with the name in its place in the question.
  await table.getByRole('button', { name: `Revoke ${REPORTS}`, exact: true }).click()
  const ask = page.getByRole('dialog', { name: `Revoke “${REPORTS}”?` })
  await leftToRight(ask.getByRole('heading'), ['Revoke', 'v2', 'التقارير', 'وكيل', '”?'])
  await ask.getByRole('button', { name: 'Cancel', exact: true }).click()
  await expect(ask).toBeHidden()
  expect(problems).toEqual([])
})

test('the app’s font draws Arabic with its harakat, in titles, notes and code: no other font fills in', async ({
  browser,
  browserName,
  playwright,
  baseURL,
}) => {
  test.skip(browserName !== 'chromium', 'asks Chromium which fonts it drew with')
  const o = await owner(playwright, baseURL!)
  const p = await project(o, PROJECT, 'RTLF')
  const notes = `## ${HARAKAT}\n\nاللُّغَةُ الْعَرَبِيَّةُ\n\n\`ملف الإعدادات\` و \`config.json\``
  await task(o, p, { title: HARAKAT, notes, lane_id: (await lanes(o, p)).todo })
  const page = await signedIn(browser, OWNER.email)
  await page.goto('/w/acme/p/RTLF')
  const plex: [string, boolean][] = [['IBM Plex Sans Arabic', true]]
  expect(await fontsOf(page, '.board .card .ttl')).toEqual(plex)
  await page.goto('/w/acme/p/RTLF?item=RTLF-1')
  expect(await fontsOf(page, '.notes .ProseMirror h2')).toEqual(plex)
  expect(await fontsOf(page, '.notes .ProseMirror p:first-of-type')).toEqual(plex)
  // Plex Mono draws the space, the Arabic face the letters.
  expect(await fontsOf(page, '.notes .ProseMirror code:first-of-type'), 'Arabic in code').toEqual([
    ['IBM Plex Mono', true],
    ['IBM Plex Sans Arabic', true],
  ])
  expect(await fontsOf(page, '.notes .ProseMirror code:last-of-type')).toEqual([['IBM Plex Mono', true]])
})
