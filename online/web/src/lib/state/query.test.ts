import { describe, expect, it } from 'vitest'
import type { TaskRecord } from '../types/TaskRecord'
import { Level } from './access'
import {
  BACKLOG,
  DONE,
  label,
  lane,
  MEMBER,
  module,
  OWNER,
  pin,
  project,
  SECRET,
  T0,
  t0,
  task,
  TODO,
  today,
  uid,
  VIEWER,
  WEB,
  world,
} from './fixtures'
import {
  archivedTasks,
  assignable,
  board,
  doneSince,
  home,
  initials,
  isOverdue,
  level,
  overview,
  pinned,
  pinnedByProject,
  projects,
  refFor,
  search,
  searchIsEmpty,
  taskRef,
  type Filter,
} from './query'
import { addDays } from './time'

const titles = (tasks: readonly TaskRecord[]) => tasks.map((t) => t.title)
const numbers = (tasks: readonly TaskRecord[]) => tasks.map((t) => t.number)

describe('what the screens show', () => {
  it('shows each person the projects the one access rule lets them see', () => {
    expect(level(world(OWNER), uid(SECRET))).toBe(Level.Manage)
    const member = world(MEMBER)
    expect(level(member, uid(WEB))).toBe(Level.Edit)
    expect(level(member, uid(SECRET))).toBe(Level.None)
    expect(projects(member)[0].map((p) => p.name), 'a private project without a row is hidden').toEqual(['Website'])
    expect(level(world(VIEWER), uid(WEB))).toBe(Level.View)
    const s = world(OWNER)
    s.projects[uid(SECRET)] = { ...s.projects[uid(SECRET)]!, archived_at: t0 }
    const [active, archived] = projects(s)
    expect([active.length, archived.length]).toEqual([1, 1])
  })

  it('lists the board’s lanes and cards in order, without archived cards', () => {
    const s = world(OWNER)
    s.tasks[uid(12)] = { ...s.tasks[uid(12)]!, archived_at: t0 }
    const lanes = board(s, uid(WEB), {}, null)
    expect(lanes.map((l) => l.lane.name)).toEqual(['Backlog', 'To Do', 'In Progress', 'Done'])
    expect(titles(lanes[1]!.cards)).toEqual(['Header'])
    expect(titles(archivedTasks(s, uid(WEB)))).toEqual(['Footer'])
  })

  it('combines filters and keeps the lanes’ totals', () => {
    const s = world(OWNER)
    s.labels[uid(300)] = label(300, WEB, 'Bug', 'a')
    s.tasks[uid(11)] = { ...s.tasks[uid(11)]!, assignee_id: uid(OWNER), label_ids: [uid(300)], priority: 'high' }
    s.tasks[uid(12)] = { ...s.tasks[uid(12)]!, assignee_id: uid(MEMBER) }
    const only = (f: Filter) => titles(board(s, uid(WEB), f, null)[1]!.cards)
    expect(only({ assignee: 'me' })).toEqual(['Header'])
    expect(only({ assignee: { person: uid(MEMBER) } })).toEqual(['Footer'])
    expect(only({ assignee: 'unassigned' })).toEqual([])
    expect(only({ label: uid(300), priority: 'high' })).toEqual(['Header'])
    expect(only({ label: uid(300), priority: 'low' })).toEqual([])
    expect(board(s, uid(WEB), { assignee: 'me' }, null)[1]!.total, 'the lane count is before filtering').toBe(2)
  })

  it('assigns only people who can edit', () => {
    const s = world(OWNER)
    s.people[uid(MEMBER)] = { ...s.people[uid(MEMBER)]!, deactivated: true }
    const names = (project: number) => assignable(s, uid(project)).map((p) => p.name)
    expect(names(WEB), 'not the viewer, not the deactivated member').toEqual(['Gus Guest', 'Maya Owner'])
    expect(names(SECRET)).toEqual(['Maya Owner'])
  })

  it('groups open work on Home by due date and progress', () => {
    const s = world(OWNER)
    const due = (n: number, days: number) => {
      s.tasks[uid(n)] = { ...s.tasks[uid(n)]!, due_date: addDays(today, days) }
    }
    due(11, -1)
    due(12, 7)
    due(13, 8)
    due(14, -3)
    s.tasks[uid(13)] = { ...s.tasks[uid(13)]!, assignee_id: uid(OWNER) }
    const h = home(s, today)
    expect(titles(h.overdue), 'done work is never overdue').toEqual(['Header'])
    expect(titles(h.dueThisWeek), 'today through 7 days ahead').toEqual(['Footer'])
    expect(titles(h.inProgress)).toEqual(['تصميم الصفحة الرئيسية'])
    expect(titles(h.assigned)).toEqual(['تصميم الصفحة الرئيسية'])
    const web = h.projects.find((p) => p.project.key === 'WEB')!
    expect([web.open, web.percent]).toEqual([3, 25])
    expect(isOverdue(s, s.tasks[uid(11)]!, today)).toBe(true)
    expect(isOverdue(s, s.tasks[uid(14)]!, today)).toBe(false)
  })

  it('searches with Arabic folded and never shows hidden or archived work', () => {
    const s = world(OWNER)
    expect(titles(search(s, 'تَصميم', 7).tasks), 'tashkeel is ignored').toEqual([
      'تصميم الصفحة الرئيسية',
    ])
    expect(titles(search(s, 'web-2', 7).tasks)).toEqual(['Footer'])
    expect(searchIsEmpty(search(world(MEMBER), 'secret', 7)), 'a hidden project’s work is not found').toBe(true)
    s.tasks[uid(12)] = { ...s.tasks[uid(12)]!, archived_at: t0 }
    expect(search(s, 'footer', 7).tasks).toEqual([])
    expect(search(s, 'website', 7).projects.length).toBe(1)
  })

  it('makes ids and initials', () => {
    const s = world(OWNER)
    expect(taskRef(s, s.tasks[uid(12)]!)).toBe('WEB-2')
    expect(refFor('WEB', 0), 'before the server numbers it').toBe('WEB-…')
    expect(initials('Maya Owner')).toBe('MO')
    expect(initials('مريم')).toBe('م')
    expect(initials('  ')).toBe('')
    expect(initials('👩‍💻 Dev')).toBe('👩D')
  })

  it('hides older finished work in Done lanes by the done window, and counts it', () => {
    const now = T0 + 60 * 86_400_000
    const daysAgo = (n: number) => new Date(now - n * 86_400_000).toISOString()
    const done = (
      n: number,
      number: number,
      title: string,
      position: string,
      completed: string | null,
    ): TaskRecord => ({
      ...task(n, DONE, number, title, position),
      completed_at: completed,
    })
    const s = world(OWNER)
    // Done: Logo (no completion time), and items finished 3, 10 and 40 days ago.
    for (const [n, age, position] of [
      [41, 3, 'b'],
      [42, 10, 'c'],
      [43, 40, 'd'],
    ] as const) {
      s.tasks[uid(n)] = done(n, n, `${age} days`, position, daysAgo(age))
    }
    const shown = (window: 'week' | 'month' | 'all') => {
      const lanes = board(s, uid(WEB), {}, doneSince(window, now))
      const l = lanes.find((x) => x.lane.status === 'done')!
      return [numbers(l.cards), l.hidden, l.total]
    }
    expect(shown('week'), 'no completion time: always shown').toEqual([[4, 41], 2, 4])
    expect(shown('month')).toEqual([[4, 41, 42], 1, 4])
    expect(shown('all')).toEqual([[4, 41, 42, 43], 0, 4])
    expect(doneSince('week', now)).toBe(daysAgo(7))
    expect(doneSince('all', now)).toBeNull()
    // Only Done lanes: an item in another lane with an old completion time (moved back) shows.
    s.tasks[uid(11)] = { ...s.tasks[uid(11)]!, completed_at: daysAgo(90) }
    expect(numbers(board(s, uid(WEB), {}, doneSince('week', now))[1]!.cards)).toEqual([1, 2])
    // The hidden count is of the items the filters let through.
    s.tasks[uid(43)] = { ...s.tasks[uid(43)]!, assignee_id: uid(MEMBER) }
    const lanes = board(s, uid(WEB), { assignee: 'me' }, doneSince('week', now))
    expect(lanes[3]!.hidden, 'the old item is Omar’s, filtered out anyway').toBe(0)
  })

  it('compares the server’s times and this browser’s as times, whatever their digits', () => {
    const s = world(OWNER)
    // 09:00:00.5 is after 09:00:00, though "…00.5Z" < "…00Z" as text.
    s.tasks[uid(41)] = { ...task(41, DONE, 41, 'Half a second later', 'b'), completed_at: '2026-12-05T09:00:00.5Z' }
    s.tasks[uid(42)] = { ...task(42, DONE, 42, 'On the second', 'c'), completed_at: '2026-12-05T09:00:00Z' }
    const lanes = board(s, uid(WEB), {}, '2026-12-05T09:00:00.000Z')
    expect(numbers(lanes[3]!.cards), 'finished at or after the window’s start').toEqual([4, 41, 42])
    const later = board(s, uid(WEB), {}, '2026-12-05T09:00:00.100Z')
    expect([numbers(later[3]!.cards), later[3]!.hidden]).toEqual([[4, 41], 1])
  })

  it('groups pins by project in the workspace’s order', () => {
    const s = world(MEMBER)
    // Secret first in the workspace's order; Member can't see it (private, not in it).
    s.projects[uid(SECRET)] = { ...s.projects[uid(SECRET)]!, position: '0' }
    s.projects[uid(300)] = project(300, 'OPS', 'Operations', 'open', 'c')
    s.lanes[uid(301)] = lane(301, 300, 'To Do', 'todo', 'a')
    s.tasks[uid(31)] = { ...task(31, 301, 1, 'Rota', 'a'), project_id: uid(300) }
    s.modules[uid(601)] = module(601, WEB, 'Launch', 'a')
    s.tasks[uid(14)] = { ...s.tasks[uid(14)]!, archived_at: t0 }
    for (const p of [
      pin(901, WEB, 12, 'task', 'b'),
      pin(902, WEB, 601, 'module', 'a'),
      pin(903, 300, 31, 'task', 'a'),
      // An archived work item's pin, and one in a project Member can't see: not shown.
      pin(904, WEB, 14, 'task', 'c'),
      pin(905, SECRET, 21, 'task', 'a'),
    ]) {
      s.pins[p.id] = p
    }
    const groups = pinnedByProject(s)
    expect(groups.map((g) => [g.project.id, g.pins.map((p) => p.pin.id)])).toEqual([
      [uid(WEB), [uid(902), uid(901)]],
      [uid(300), [uid(903)]],
    ])
    const first = groups[0]!.pins[0]!
    expect(first.kind === 'module' && first.module.name).toBe('Launch')
    expect(pinned(s).length).toBe(3)
  })
})

describe('a project’s Overview', () => {
  const now = T0 + 60 * 86_400_000
  const daysAgo = (n: number) => new Date(now - n * 86_400_000).toISOString()
  const done = (n: number, number: number, title: string, position: string, completed: string | null): TaskRecord => ({
    ...task(n, DONE, number, title, position),
    completed_at: completed,
  })

  /** WEB with work in every lane: due dates around today, finished work of different ages, an
   * archived item (never counted), two labels and two modules, people assigned. */
  function busy() {
    const s = world(OWNER)
    s.labels[uid(501)] = label(501, WEB, 'Bug', 'a')
    s.labels[uid(502)] = label(502, WEB, 'Design', 'b')
    s.modules[uid(601)] = module(601, WEB, 'Launch', 'a')
    s.modules[uid(602)] = module(602, WEB, 'Later', 'b')
    const more = [
      task(31, BACKLOG, 5, 'Idea', 'a'),
      done(32, 6, 'Shipped last week', 'b', daysAgo(6)),
      done(33, 7, 'Shipped long ago', 'c', daysAgo(40)),
      { ...task(34, TODO, 8, 'Archived and due', 'z'), archived_at: t0, due_date: addDays(today, -3) },
    ]
    for (const t of more) s.tasks[t.id] = t
    const change = (n: number, to: Partial<TaskRecord>) => (s.tasks[uid(n)] = { ...s.tasks[uid(n)]!, ...to })
    // Header: overdue, Bug, Launch, Omar. Footer: due in 7 days, Design, Omar. The Arabic item
    // (doing): due in 8 days, Bug, the owner. Logo (done long ago, no time): Bug, Launch.
    change(11, { due_date: addDays(today, -2), label_ids: [uid(501)], module_id: uid(601), assignee_id: uid(MEMBER) })
    change(12, { due_date: addDays(today, 7), label_ids: [uid(502)], assignee_id: uid(MEMBER) })
    change(13, { due_date: addDays(today, 8), label_ids: [uid(501)], assignee_id: uid(OWNER) })
    change(14, { label_ids: [uid(501)], module_id: uid(601), due_date: addDays(today, -30) })
    change(32, { module_id: uid(601), assignee_id: uid(MEMBER) })
    return s
  }

  it('counts like the Mac app', () => {
    const o = overview(busy(), uid(WEB), today)
    // 7 items that are not archived: Idea, Header, Footer, the Arabic one, Logo, and two shipped.
    expect(o.total).toBe(7)
    expect([o.open, o.inProgress, o.overdue, o.done], 'a done item is never overdue').toEqual([4, 1, 1, 3])
    expect(o.byStatus).toEqual([
      ['done', 3],
      ['doing', 1],
      ['todo', 2],
      ['backlog', 1],
    ])
    expect(o.percentDone, '3 of 7, rounded').toBe(43)
    // Due within 7 days, overdue ones too, soonest first; not done ones, not archived ones.
    expect(numbers(o.dueSoon)).toEqual([1, 2])
    // Last completed first; one with no completion time last.
    expect(numbers(o.recentlyCompleted)).toEqual([6, 7, 4])
    expect(o.perLane.map(([l, n]) => [l.name, n])).toEqual([
      ['Backlog', 1],
      ['To Do', 2],
      ['In Progress', 1],
      ['Done', 3],
    ])
    // The people who can be assigned (they can edit), by name, with their open work.
    expect(o.perPerson.map(([p, n]) => [p.name, n])).toEqual([
      ['Gus Guest', 0],
      ['Maya Owner', 1],
      ['Omar Member', 2],
    ])
    expect(o.labels.map(([l, d, n]) => [l.name, d, n])).toEqual([
      ['Bug', 1, 3],
      ['Design', 0, 1],
    ])
    expect(o.modules.map(([m, d, n]) => [m.name, d, n])).toEqual([
      ['Launch', 2, 3],
      ['Later', 0, 0],
    ])
  })

  it('lists at most eight, and an empty project is 0 % done', () => {
    const s = world(OWNER)
    for (let n = 0; n < 10; n++) {
      const due = { ...task(700 + n, TODO, 100 + n, 'Due', `x${n}`), due_date: addDays(today, 1) }
      s.tasks[due.id] = due
      const finished = done(800 + n, 200 + n, 'Done', `y${n}`, daysAgo(n))
      s.tasks[finished.id] = finished
    }
    const o = overview(s, uid(WEB), today)
    expect([o.dueSoon.length, o.recentlyCompleted.length]).toEqual([8, 8])
    expect(o.recentlyCompleted[0]!.number, 'the latest first').toBe(200)
    const secret = overview(s, uid(SECRET), today)
    expect([secret.total, secret.percentDone]).toEqual([1, 0])
    for (const t of Object.values(s.tasks)) if (t.project_id === uid(SECRET)) delete s.tasks[t.id]
    expect(overview(s, uid(SECRET), today).percentDone, 'no work items: 0 %, not a division by zero').toBe(0)
  })

  it('rounds the share done half up, as the Mac app does', () => {
    const s = world(OWNER)
    // Of 8: 1 done is 12.5 %, shown 13; 3 done is 37.5 %, shown 38.
    for (let n = 0; n < 4; n++) {
      const t = task(700 + n, TODO, 100 + n, 'More', `x${n}`)
      s.tasks[t.id] = t
    }
    expect(overview(s, uid(WEB), today).percentDone).toBe(13)
    for (const n of [11, 12]) s.tasks[uid(n)] = { ...s.tasks[uid(n)]!, lane_id: uid(DONE) }
    expect(overview(s, uid(WEB), today).percentDone).toBe(38)
  })

  it('orders work due on one day by when it was made, then its number, and finished work by when', () => {
    const s = world(OWNER)
    // Made half a second after Header: the times compare as times, not as text.
    const later = { ...task(31, TODO, 8, 'Made later', 'c'), due_date: today, created_at: '2026-12-05T10:00:00Z' }
    const sooner = { ...task(32, TODO, 9, 'Made sooner', 'd'), due_date: today, created_at: '2026-12-05T09:00:00.5Z' }
    const twin = { ...task(33, TODO, 7, 'Made with Header', 'e'), due_date: today }
    for (const t of [later, sooner, twin]) s.tasks[t.id] = t
    s.tasks[uid(11)] = { ...s.tasks[uid(11)]!, due_date: today }
    const o = overview(s, uid(WEB), today)
    expect(numbers(o.dueSoon)).toEqual([1, 7, 9, 8])
    expect(o.overdue, 'due today is not overdue yet').toBe(0)
    // Finished half a second apart: the times compare as times, not as text.
    s.tasks[uid(41)] = done(41, 41, 'On the second', 'b', '2026-12-05T09:00:00Z')
    s.tasks[uid(42)] = done(42, 42, 'Half a second later', 'c', '2026-12-05T09:00:00.5Z')
    s.tasks[uid(43)] = done(43, 43, 'With the first', 'd', '2026-12-05T09:00:00Z')
    expect(numbers(overview(s, uid(WEB), today).recentlyCompleted)).toEqual([42, 43, 41, 4])
  })
})
