import { describe, expect, it } from 'vitest'
import type { Snapshot } from '../types/Snapshot'
import {
  channel,
  docsWorld,
  event,
  GUEST,
  MEMBER,
  module,
  OWNER,
  pin,
  project,
  T0,
  TODO,
  uid,
  WEB,
  WEB_CHANNEL,
  world,
} from './fixtures'
import { Level } from './access'
import { DEFAULT_PROJECT_ICON, DEFAULT_THEME_INTENSITY } from './model'
import { request, type NewTask, type Op } from './ops'
import { board, level, pinned, projects, taskRef } from './query'
import { Store, type PerformCmd } from './store'

function live(snap: Snapshot): Store {
  const s = new Store()
  s.receive({ type: 'snapshot', snapshot: snap }, T0)
  s.receive({ type: 'status', conn: 'live' }, T0)
  return s
}

function begun(s: Store, op: Op): Op {
  const cmd = s.begin(op, T0)
  if (typeof cmd === 'string') throw new Error(`refused: ${cmd}`)
  return (cmd satisfies PerformCmd).change
}

function newTask(title: string, onTop: boolean): NewTask {
  return {
    id: uid(77),
    project_id: uid(WEB),
    lane_id: uid(TODO),
    title,
    notes: '',
    kind: 'task',
    priority: 'none',
    due_date: null,
    module_id: null,
    label_ids: [],
    assignee_id: null,
    on_top: onTop,
  }
}

const WS = uid(9)

describe('changes', () => {
  it('put new work items on top or at the bottom, as set', () => {
    for (const [onTop, expected] of [
      [true, ['New', 'Header', 'Footer']],
      [false, ['Header', 'Footer', 'New']],
    ] as const) {
      const s = live(world(MEMBER))
      const op = begun(s, { type: 'CreateTask', task: newTask('New', onTop) })
      const todo = board(s.shown!, uid(WEB), {}, null)[1]!.cards.map((t) => t.title)
      expect(todo, 'shown at once where the server will put it').toEqual(expected)
      expect((request(op, WS).body as { on_top: boolean }).on_top).toBe(onTop)
    }
  })

  it('move a project at once and send anchors', () => {
    const snap = world(OWNER)
    snap.projects[uid(300)] = project(300, 'OPS', 'Operations', 'open', 'c')
    const s = live(snap)
    const names = () => projects(s.shown!)[0].map((p) => p.name)
    expect(names()).toEqual(['Website', 'Secret', 'Operations'])
    const op = begun(s, { type: 'MoveProject', id: uid(300), after: null, before: uid(WEB) })
    expect(names()).toEqual(['Operations', 'Website', 'Secret'])
    expect(request(op, WS)).toEqual({
      method: 'POST',
      path: `/projects/${uid(300)}/move`,
      body: { after: null, before: uid(WEB) },
    })
  })

  it('don’t let guests reorder projects, and archived projects keep their place', () => {
    let s = live(world(GUEST))
    expect(s.begin({ type: 'MoveProject', id: uid(WEB), after: null, before: null }, T0)).toBe('not-allowed')
    const snap = world(OWNER)
    snap.projects[uid(200)] = { ...snap.projects[uid(200)]!, archived_at: '2026-12-05T09:00:00Z' }
    s = live(snap)
    expect(s.begin({ type: 'MoveProject', id: uid(200), after: null, before: uid(WEB) }, T0)).toBe('not-allowed')
  })

  it('delete a project with everything in it at once, and need manage', () => {
    const snap = docsWorld(OWNER)
    snap.pins[uid(901)] = pin(901, WEB, 11, 'task', 'a')
    const c = channel(WEB_CHANNEL, 'project', 'web', WEB, OWNER)
    snap.channels[c.id] = c
    let s = live(snap)
    const op = begun(s, { type: 'DeleteProject', id: uid(WEB) })
    const shown = s.shown!
    expect(uid(WEB) in shown.projects).toBe(false)
    expect(Object.values(shown.tasks).every((t) => t.project_id !== uid(WEB))).toBe(true)
    expect(Object.values(shown.lanes).every((l) => l.project_id !== uid(WEB))).toBe(true)
    expect(shown.pins).toEqual({})
    expect(Object.values(shown.docs).every((d) => d.project_id !== uid(WEB)), 'its pages go too').toBe(true)
    expect(uid(WEB_CHANNEL) in shown.channels, 'and its channel').toBe(false)
    expect(request(op, WS)).toEqual({ method: 'DELETE', path: `/projects/${uid(WEB)}` })
    // A member (edit on an open project) can't; a project manager can.
    s = live(world(MEMBER))
    expect(s.begin({ type: 'DeleteProject', id: uid(WEB) }, T0)).toBe('not-allowed')
  })

  it('move a pin at once among its project’s pins', () => {
    const snap = world(MEMBER)
    for (const p of [pin(901, WEB, 11, 'task', 'a'), pin(902, WEB, 12, 'task', 'b'), pin(903, WEB, 13, 'task', 'c')]) {
      snap.pins[p.id] = p
    }
    const s = live(snap)
    const order = () => pinned(s.shown!).map((p) => (p.kind === 'task' ? p.task.number : 0))
    expect(order()).toEqual([1, 2, 3])
    const op = begun(s, { type: 'MovePin', pin_id: uid(903), after: null, before: uid(901) })
    expect(order()).toEqual([3, 1, 2])
    expect(request(op, WS)).toEqual({
      method: 'POST',
      path: `/pins/${uid(903)}/move`,
      body: { after: null, before: uid(901) },
    })
    // Someone else's pin isn't in this person's copy: nothing to move.
    expect(s.begin({ type: 'MovePin', pin_id: uid(999), after: null, before: null }, T0)).toBe('not-allowed')
  })

  it('pin at once, once, and unpin', () => {
    const s = live(world(MEMBER))
    const op = begun(s, { type: 'Pin', project_id: uid(WEB), kind: 'task', item_id: uid(12) })
    expect(request(op, WS)).toEqual({
      method: 'POST',
      path: `/workspaces/${WS}/pins`,
      body: { kind: 'task', item_id: uid(12) },
    })
    begun(s, { type: 'Pin', project_id: uid(WEB), kind: 'task', item_id: uid(12) })
    expect(pinned(s.shown!).map((p) => p.pin.item_id), 'pinned once').toEqual([uid(12)])
    const snap = world(MEMBER)
    snap.pins[uid(901)] = pin(901, WEB, 12, 'task', 'a')
    const t = live(snap)
    const unpin = begun(t, { type: 'Unpin', pin_id: uid(901) })
    expect(t.shown!.pins).toEqual({})
    expect(request(unpin, WS)).toEqual({ method: 'DELETE', path: `/pins/${uid(901)}` })
  })

  it('change a project’s look and key at once, and send only what changed', () => {
    let s = live(world(OWNER))
    const theme = { colors: ['#6E5BF0', '#C45BD8'], mode: 'dark' as const, intensity: 60, grain: 20 }
    const op = begun(s, { type: 'UpdateProject', id: uid(WEB), patch: { key: ' site ', icon: '🚀', theme } })
    const p = s.shown!.projects[uid(WEB)]!
    expect([p.key, p.icon, p.theme]).toEqual(['SITE', '🚀', theme])
    expect(taskRef(s.shown!, s.shown!.tasks[uid(11)]!)).toBe('SITE-1')
    expect(JSON.parse(JSON.stringify(request(op, WS).body))).toEqual({ key: ' site ', icon: '🚀', theme })
    // Editors can't change a project's look.
    s = live(world(GUEST))
    expect(s.begin({ type: 'UpdateProject', id: uid(WEB), patch: { icon: 'folder' } }, T0)).toBe('not-allowed')
  })

  it('show a new project with the server’s look at once: its icon and the default theme', () => {
    const s = live(world(OWNER))
    const op = begun(s, {
      type: 'CreateProject',
      project: { id: uid(500), name: ' Mobile ', key: '', visibility: 'open', color: 'teal' },
    })
    const p = s.shown!.projects[uid(500)]!
    expect([p.name, p.key, p.icon]).toEqual(['Mobile', 'MOB', DEFAULT_PROJECT_ICON])
    // As the server makes it: no colors (the project color shows), Auto, the default intensity.
    expect(p.theme).toEqual({ colors: [], mode: 'auto', intensity: DEFAULT_THEME_INTENSITY, grain: 0 })
    expect(projects(s.shown!)[0].map((x) => x.name), 'at the end').toEqual(['Website', 'Secret', 'Mobile'])
    expect(request(op, WS)).toEqual({
      method: 'POST',
      path: `/workspaces/${WS}/projects`,
      body: { id: uid(500), name: ' Mobile ', key: '', visibility: 'open', color: 'teal' },
    })
  })

  it('show a private project its maker manages, as the server makes it; the owner and admins need no row', () => {
    const made = (visibility: 'open' | 'private'): Op => ({
      type: 'CreateProject',
      project: { id: uid(500), name: 'Plans', key: 'PLN', visibility, color: 'teal' },
    })
    let s = live(world(MEMBER))
    begun(s, made('private'))
    expect(level(s.shown!, uid(500))).toBe(Level.Manage)
    expect(projects(s.shown!)[0].map((x) => x.key)).toEqual(['WEB', 'PLN'])
    expect(s.shown!.project_members.filter((m) => m.project_id === uid(500))).toEqual([
      { project_id: uid(500), user_id: uid(MEMBER), role: 'manager' },
    ])
    s = live(world(MEMBER))
    begun(s, made('open'))
    expect(level(s.shown!, uid(500))).toBe(Level.Edit)
    expect(s.shown!.project_members.filter((m) => m.project_id === uid(500))).toEqual([])
    s = live(world(OWNER))
    begun(s, made('private'))
    expect(level(s.shown!, uid(500))).toBe(Level.Manage)
    expect(s.shown!.project_members.filter((m) => m.project_id === uid(500))).toEqual([])
  })

  it('show a new project as the server made it once its event is in, even before the answer', () => {
    const s = live(world(OWNER))
    begun(s, {
      type: 'CreateProject',
      project: { id: uid(500), name: 'Plans', key: 'PLN', visibility: 'open', color: 'teal' },
    })
    const record = { ...project(500, 'PLN', 'Plans', 'open', 'm'), color: 'teal', created_at: '2026-12-05T09:00:01Z' }
    s.receive({ type: 'events', events: [event(11, OWNER, 'project.created', record)] }, T0)
    expect(s.shown!.projects[uid(500)]).toEqual(record)
  })

  it('keep a private project its maker manages shown until the server says so too', () => {
    const s = live(world(MEMBER))
    begun(s, {
      type: 'CreateProject',
      project: { id: uid(500), name: 'Plans', key: 'PLN', visibility: 'private', color: 'teal' },
    })
    // The project's event comes before the row that lets its maker see it.
    const record = { ...project(500, 'PLN', 'Plans', 'private', 'm'), color: 'teal' }
    s.receive({ type: 'events', events: [event(11, MEMBER, 'project.created', record)] }, T0)
    expect(level(s.shown!, uid(500))).toBe(Level.Manage)
    const row = { project_id: uid(500), user_id: uid(MEMBER), role: 'manager' as const }
    s.receive({ type: 'events', events: [event(12, MEMBER, 'project.member_set', row)] }, T0)
    expect(s.shown!.project_members.filter((m) => m.project_id === uid(500))).toEqual([row])
  })

  it('make, rename and delete labels and modules at once', () => {
    const s = live(world(MEMBER))
    begun(s, { type: 'CreateLabel', id: uid(300), project_id: uid(WEB), name: ' Bug ', color: 'red' })
    begun(s, { type: 'CreateLabel', id: uid(301), project_id: uid(WEB), name: 'Design', color: 'blue' })
    begun(s, { type: 'CreateModule', id: uid(600), project_id: uid(WEB), name: 'Launch', description: 'First' })
    begun(s, {
      type: 'UpdateTask',
      id: uid(11),
      patch: { label_ids: [uid(300), uid(301)], module_id: uid(600), due_date: '2026-12-24', assignee_id: uid(MEMBER) },
    })
    let shown = s.shown!
    expect(shown.labels[uid(300)]).toMatchObject({ name: 'Bug', color: 'red' })
    expect(shown.labels[uid(300)]!.position < shown.labels[uid(301)]!.position, 'new labels go last').toBe(true)
    expect(shown.tasks[uid(11)]).toMatchObject({
      label_ids: [uid(300), uid(301)],
      module_id: uid(600),
      due_date: '2026-12-24',
    })
    begun(s, { type: 'UpdateLabel', id: uid(300), name: 'Bugs', color: 'orange' })
    begun(s, { type: 'UpdateModule', id: uid(600), name: 'Go live', description: '' })
    begun(s, { type: 'DeleteLabel', id: uid(301) })
    begun(s, { type: 'DeleteModule', id: uid(600) })
    begun(s, { type: 'UpdateTask', id: uid(12), patch: { due_date: '2026-12-31' } })
    begun(s, { type: 'UpdateTask', id: uid(12), patch: { due_date: null } })
    shown = s.shown!
    expect(shown.labels[uid(300)]).toMatchObject({ name: 'Bugs', color: 'orange' })
    expect(shown.tasks[uid(11)]).toMatchObject({ label_ids: [uid(300)], module_id: null })
    expect(shown.modules).toEqual({})
    expect(shown.tasks[uid(12)]!.due_date, 'cleared').toBeNull()
    expect(shown.tasks[uid(12)]!.updated_at).toBe(new Date(T0).toISOString())
  })

  it('show changed notes with the version the server will give them, so the next edit starts there', () => {
    // A deliberate difference from ob-client, which kept the old version until the event came: an
    // edit begun meanwhile started from it, and its save conflicted with the person's own.
    const s = live(world(OWNER))
    const t = uid(11)
    expect(s.shown!.tasks[t]!.notes_version).toBe(0)
    begun(s, { type: 'UpdateTask', id: t, patch: { notes: 'First', notes_version: 0 } })
    expect(s.shown!.tasks[t]).toMatchObject({ notes: 'First', notes_version: 1 })
    begun(s, { type: 'UpdateTask', id: t, patch: { notes: 'First', notes_version: 1 } })
    expect(s.shown!.tasks[t]!.notes_version, 'the same text is no change, as on the server').toBe(1)
    begun(s, { type: 'UpdateTask', id: t, patch: { title: 'Renamed' } })
    expect(s.shown!.tasks[t]!.notes_version, 'other fields leave it').toBe(1)
  })

  it('archive, restore and delete work items at once', () => {
    const snap = world(OWNER)
    snap.pins[uid(901)] = pin(901, WEB, 12, 'task', 'a')
    snap.modules[uid(601)] = module(601, WEB, 'Launch', 'a')
    const s = live(snap)
    begun(s, { type: 'ArchiveTask', id: uid(11) })
    expect(board(s.shown!, uid(WEB), {}, null)[1]!.cards.map((t) => t.title)).toEqual(['Footer'])
    begun(s, { type: 'RestoreTask', id: uid(11) })
    expect(s.shown!.tasks[uid(11)]!.archived_at).toBeNull()
    begun(s, { type: 'DeleteTask', id: uid(12) })
    expect(uid(12) in s.shown!.tasks).toBe(false)
    expect(s.shown!.pins, 'its pin goes with it').toEqual({})
  })

  it('go where the server expects them', () => {
    const p = uid(WEB)
    const t = uid(11)
    const cases: [Op, string, string, unknown][] = [
      [
        { type: 'UpdateTask', id: t, patch: { title: 'x', notes_version: undefined } },
        'PATCH',
        `/tasks/${t}`,
        { title: 'x' },
      ],
      [{ type: 'ArchiveTask', id: t }, 'POST', `/tasks/${t}/archive`, undefined],
      [{ type: 'RestoreTask', id: t }, 'POST', `/tasks/${t}/restore`, undefined],
      [{ type: 'DeleteTask', id: t }, 'DELETE', `/tasks/${t}`, undefined],
      [{ type: 'UpdateProject', id: p, patch: { name: 'Site' } }, 'PATCH', `/projects/${p}`, { name: 'Site' }],
      [{ type: 'ArchiveProject', id: p }, 'POST', `/projects/${p}/archive`, undefined],
      [{ type: 'UnarchiveProject', id: p }, 'POST', `/projects/${p}/unarchive`, undefined],
      [
        { type: 'CreateLabel', id: uid(1), project_id: p, name: 'Bug', color: 'red' },
        'POST',
        `/projects/${p}/labels`,
        { id: uid(1), name: 'Bug', color: 'red' },
      ],
      [
        { type: 'UpdateLabel', id: uid(1), name: 'Bug', color: 'red' },
        'PATCH',
        `/labels/${uid(1)}`,
        { name: 'Bug', color: 'red' },
      ],
      [{ type: 'DeleteLabel', id: uid(1) }, 'DELETE', `/labels/${uid(1)}`, undefined],
      [
        { type: 'CreateModule', id: uid(2), project_id: p, name: 'Launch', description: '' },
        'POST',
        `/projects/${p}/modules`,
        { id: uid(2), name: 'Launch', description: '' },
      ],
      [
        { type: 'UpdateModule', id: uid(2), name: 'Launch', description: 'd' },
        'PATCH',
        `/modules/${uid(2)}`,
        { name: 'Launch', description: 'd' },
      ],
      [{ type: 'DeleteModule', id: uid(2) }, 'DELETE', `/modules/${uid(2)}`, undefined],
      [
        { type: 'CreateTask', task: newTask('New', false) },
        'POST',
        `/projects/${p}/tasks`,
        {
          id: uid(77),
          lane_id: uid(TODO),
          title: 'New',
          notes: '',
          kind: 'task',
          priority: 'none',
          due_date: null,
          module_id: null,
          label_ids: [],
          assignee_id: null,
          on_top: false,
        },
      ],
    ]
    for (const [op, method, path, body] of cases) {
      const req = request(op, WS)
      const sent: unknown = JSON.parse(JSON.stringify(req.body ?? null))
      expect([req.method, req.path, sent], op.type).toEqual([method, path, body ?? null])
    }
  })
})
