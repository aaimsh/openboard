import { describe, expect, it } from 'vitest'
import {
  ACTIONS,
  action,
  ITEM_MENUS,
  menu,
  PAGE_MENUS,
  readiness,
  type ActionContext,
  type ActionHost,
  type ActionId,
} from './actions'
import { parseShortcut, Shortcuts } from './keys'
import type { Overlay } from './overlay'
import type { Layout } from './settings'
import {
  chatWorld,
  DM_OWNER_MEMBER,
  docsWorld,
  GENERAL,
  GUEST,
  HANDBOOK,
  LEADS,
  MEMBER,
  OWNER,
  pin,
  PLAN,
  uid,
  VIEWER,
  WEB,
  WEB_CHANNEL,
  world,
} from './state/fixtures'
import type { Op } from './state/ops'
import type { View } from './view'

const BOARD: View = { kind: 'project', key: 'WEB', tab: 'board' }

function at(me: number, more: Partial<ActionContext> = {}): ActionContext {
  return {
    snap: world(me),
    slug: 'acme',
    view: BOARD,
    task: undefined,
    live: true,
    pageHolder: null,
    reading: false,
    layout: 'kanban',
    ...more,
  }
}

/** In a channel, with the chat fixtures. */
function inChannel(me: number, channel: number, more: Partial<ActionContext> = {}): ActionContext {
  return at(me, { snap: chatWorld(me), view: { kind: 'channel', id: uid(channel) }, ...more })
}

/** On a page, with the pages' fixtures. */
function onPage(me: number, doc: number, more: Partial<ActionContext> = {}): ActionContext {
  return at(me, { snap: docsWorld(me), view: { kind: 'doc', id: uid(doc) }, ...more })
}

/** With WEB-1 (Header) open over the board. */
function sheet(me: number, more: Partial<ActionContext> = {}): ActionContext {
  const c = at(me, more)
  return { ...c, task: c.snap.tasks[uid(11)]!, ...more }
}

function ready(c: ActionContext): ActionId[] {
  return ACTIONS.filter((a) => readiness(a, c) === 'ready').map((a) => a.id)
}

class Host implements ActionHost {
  calls: (string | Overlay | Op)[] = []
  go(address: string) {
    this.calls.push(address)
  }
  open(overlay: Overlay) {
    this.calls.push(overlay)
  }
  openAt(address: string, overlay: Overlay) {
    this.calls.push(address, overlay)
  }
  change(op: Op) {
    this.calls.push(op)
    return true
  }
  search() {
    this.calls.push('search')
  }
  signOut() {
    this.calls.push('sign out')
  }
  newPage(project: string | null) {
    this.calls.push(`new page in ${project ?? 'the workspace'}`)
  }
  readPage(reading: boolean) {
    this.calls.push(reading ? 'read' : 'edit')
  }
  stopEditing(doc: string) {
    this.calls.push(`stop editing ${doc}`)
  }
  setLayout(layout: Layout) {
    this.calls.push(`show as ${layout}`)
  }
  importFile() {
    this.calls.push('import file')
  }
}

function run(id: ActionId, c: ActionContext): (string | Overlay | Op)[] {
  const host = new Host()
  action(id).run(c, host)
  return host.calls
}

describe('the table of actions', () => {
  it('gives every action a menu item, a shortcut no other action has, and a place in Cmd-K (Search is Cmd-K)', () => {
    const ids = ACTIONS.map((a) => a.id)
    expect(new Set(ids).size).toBe(ids.length)
    expect(new Set(ACTIONS.map((a) => a.name)).size).toBe(ids.length)
    for (const a of ACTIONS) {
      expect([...PAGE_MENUS, ...ITEM_MENUS], a.id).toContain(a.menu)
      expect(a.keys.length, a.id).toBeGreaterThan(0)
      for (const k of a.keys) expect(() => parseShortcut(k), `${a.id}: ${k}`).not.toThrow()
      expect(a.palette, a.id).toBe(a.id !== 'search')
    }
    const table = ACTIONS.flatMap((a) => a.keys.map((k): [ActionId, string] => [a.id, k]))
    for (const mac of [true, false]) expect(() => new Shortcuts(table, mac)).not.toThrow()
  })

  it('has these shortcuts, as the reports list them', () => {
    expect(Object.fromEntries(ACTIONS.map((a) => [a.id, a.keys]))).toEqual({
      'new-task': ['c'],
      'new-project': ['shift+c'],
      'new-page': ['n p'],
      'new-channel': ['n c'],
      'new-dm': ['n m'],
      invite: ['shift+i'],
      import: ['alt+shift+o'],
      search: ['mod+k', '/'],
      home: ['g h'],
      assigned: ['g a'],
      pinned: ['g p'],
      members: ['g m'],
      invites: ['g i'],
      audit: ['g l'],
      board: ['1'],
      overview: ['2'],
      docs: ['3'],
      archive: ['4'],
      labels: ['5'],
      access: ['6'],
      layout: ['shift+l'],
      'project-settings': ['shift+s'],
      'change-icon': ['shift+o'],
      'edit-theme': ['shift+t'],
      'manage-projects': ['shift+p'],
      'archive-project': ['alt+shift+a'],
      'delete-project': ['alt+shift+d'],
      pin: ['p'],
      'archive-task': ['e'],
      'channel-members': ['shift+u'],
      'edit-channel': ['shift+r'],
      'edit-page': ['shift+e'],
      'page-history': ['shift+h'],
      'move-page': ['shift+m'],
      'archive-page': ['shift+a'],
      settings: ['g s'],
      account: ['g u'],
      'new-api-token': ['n t'],
      'sign-out': ['alt+shift+q'],
    })
  })

  it('leaves the browser its keys: only Cmd-K holds Cmd or Ctrl, none holds Ctrl and Alt (AltGr), Esc closes', () => {
    for (const a of ACTIONS) {
      for (const k of a.keys) {
        const chords = parseShortcut(k)
        for (const c of chords) {
          if (c.mod) expect(k, a.id).toBe('mod+k')
          expect(c.key, a.id).not.toBe('escape')
        }
      }
    }
    expect(action('search').keys).toEqual(['mod+k', '/'])
  })

  it("lists the page's actions in the workspace menu, in the Mac app's menus, and the work item's in its sheet", () => {
    const page = menu(at(OWNER), PAGE_MENUS)
    expect(page.map((g) => g.menu)).toEqual(['File', 'Go', 'View', 'Project', 'Channel', 'Page', 'Account'])
    expect(page.flatMap((g) => g.items.map((i) => i.action.id))).toEqual(
      ACTIONS.filter((a) => a.menu !== 'Work Item').map((a) => a.id),
    )
    expect(page.flatMap((g) => g.items.map((i) => i.text))).toEqual([
      'New Work Item…',
      'New Project…',
      'New Page',
      'New Channel…',
      'New Direct Message…',
      'Invite People…',
      'Import…',
      'Search…',
      'Go to Home',
      'Show Work Assigned to Me',
      'Show Pinned',
      'Members',
      'Invites',
      'Audit Log',
      'Board',
      'Overview',
      'Docs',
      'Archive',
      'Labels and Modules',
      'Members & Access',
      'Show as List',
      'Project Settings…',
      'Change Icon…',
      'Edit Theme…',
      'Manage Projects…',
      'Archive Project',
      'Delete Project…',
      'Channel Members…',
      'Edit Channel…',
      'Edit or View Page',
      'Page History…',
      'Move Page…',
      'Archive or Restore Page',
      'Settings…',
      'Account…',
      'New API Token…',
      'Sign Out',
    ])
    const item = menu(sheet(OWNER), ITEM_MENUS)
    expect(item.map((g) => g.menu)).toEqual(['Work Item'])
    expect(item[0]!.items.map((i) => [i.action.id, i.text, i.state])).toEqual([
      ['pin', 'Pin', 'ready'],
      ['archive-task', 'Archive', 'ready'],
    ])
  })

  it("keeps the table in its menus' order, so Cmd-K lists commands that way, Sign Out last", () => {
    const order = ['File', 'Go', 'View', 'Project', 'Work Item', 'Channel', 'Page', 'Account']
    const places = ACTIONS.map((a) => order.indexOf(a.menu))
    expect(places).toEqual([...places].sort((a, b) => a - b))
    expect(ACTIONS.at(-1)!.id).toBe('sign-out')
  })

  it('offers what makes sense where the page is, and to whom', () => {
    expect(ready(at(OWNER))).toEqual([
      'new-task',
      'new-project',
      'new-page',
      'new-channel',
      'new-dm',
      'invite',
      'import',
      'search',
      'home',
      'assigned',
      'pinned',
      'members',
      'invites',
      'audit',
      'board',
      'overview',
      'docs',
      'archive',
      'labels',
      'access',
      'layout',
      'project-settings',
      'change-icon',
      'edit-theme',
      'manage-projects',
      'archive-project',
      'delete-project',
      'settings',
      'account',
      'new-api-token',
      'sign-out',
    ])
    expect(ready(at(OWNER, { view: { kind: 'home' } })), 'no project on screen').toEqual([
      'new-project',
      'new-page',
      'new-channel',
      'new-dm',
      'invite',
      'import',
      'search',
      'home',
      'assigned',
      'pinned',
      'members',
      'invites',
      'audit',
      'manage-projects',
      'settings',
      'account',
      'new-api-token',
      'sign-out',
    ])
    expect(ready(at(OWNER, { view: { kind: 'project', key: 'NOPE', tab: 'board' } })), 'a project not there').toEqual(
      ready(at(OWNER, { view: { kind: 'home' } })),
    )
    expect(ready(at(VIEWER)), 'a viewer adds nothing').not.toContain('new-task')
    expect(ready(at(VIEWER)), 'a viewer adds no page').not.toContain('new-page')
    expect(ready(at(GUEST)), 'guests make no projects').not.toContain('new-project')
    expect(ready(at(GUEST)), 'a guest who edits WEB').toContain('new-task')
    expect(ready(at(GUEST)), 'and adds its pages').toContain('new-page')
    expect(ready(at(GUEST, { view: { kind: 'home' } })), 'guests make no workspace pages').not.toContain('new-page')
    const archived = at(MEMBER)
    archived.snap.projects[uid(WEB)] = { ...archived.snap.projects[uid(WEB)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(ready(archived), "an archived project can't be added to").not.toContain('new-task')
    expect(ready(archived)).not.toContain('new-page')

    expect(ready(sheet(MEMBER))).toEqual([
      ...ready(at(MEMBER)).slice(0, -4),
      'pin',
      'archive-task',
      'settings',
      'account',
      'new-api-token',
      'sign-out',
    ])
    expect(ready(sheet(VIEWER)), 'viewers pin, and archive nothing').toEqual(
      expect.arrayContaining(['pin']),
    )
    expect(ready(sheet(VIEWER))).not.toContain('archive-task')
    const gone = sheet(MEMBER)
    const task = { ...gone.task!, archived_at: '2026-12-06T10:00:00Z' }
    expect(ready({ ...gone, task }), 'an archived item is restored, not pinned').toEqual(
      expect.arrayContaining(['archive-task']),
    )
    expect(ready({ ...gone, task })).not.toContain('pin')
    const pinning = sheet(MEMBER)
    pinning.snap.pins = { [`pin-${uid(11)}`]: { ...pin(0, WEB, 11, 'task', 'a'), id: `pin-${uid(11)}` } }
    expect(ready(pinning), "a pin the server hasn't made yet can't be taken away").not.toContain('pin')
  })

  it("gives the owner's and admins' actions to them only, as their screens are; Account, API tokens and Settings are everyone's", () => {
    const staff: ActionId[] = ['invite', 'import', 'members', 'invites', 'audit']
    for (const who of [MEMBER, VIEWER, GUEST]) {
      expect(ready(at(who)).filter((id) => staff.includes(id)), `person ${who}`).toEqual([])
      expect(ready(at(who)), `person ${who}`).toEqual(
        expect.arrayContaining(['settings', 'account', 'new-api-token', 'layout']),
      )
    }
    const admin = at(MEMBER)
    admin.snap.people[uid(MEMBER)] = { ...admin.snap.people[uid(MEMBER)]!, role: 'admin' }
    expect(ready(admin).filter((id) => staff.includes(id))).toEqual(staff)
    // Every person who can see a project sees who is in it.
    expect(ready(at(VIEWER))).toContain('access')
    expect(ready(at(GUEST))).toContain('access')
    expect(ready(at(OWNER, { view: { kind: 'members' } }))).not.toContain('access')
  })

  it("waits for the connection to change anything, and says so; going somewhere doesn't wait", () => {
    const offline = sheet(OWNER, { live: false })
    expect(ACTIONS.filter((a) => readiness(a, offline) === 'offline').map((a) => a.id)).toEqual([
      'new-task',
      'new-project',
      'new-page',
      'new-channel',
      'import',
      'project-settings',
      'change-icon',
      'edit-theme',
      'archive-project',
      'delete-project',
      'pin',
      'archive-task',
      'new-api-token',
    ])
    const guest = at(GUEST, { live: false })
    expect(readiness(action('new-project'), guest), "what can't be done at all isn't waiting").toBe('unavailable')
    const page = menu(offline, PAGE_MENUS)
    // New Direct Message and Invite People open; what their dialogs change waits. So does Manage
    // Projects.
    expect(page[0]!.items.map((i) => i.state)).toEqual([
      'offline',
      'offline',
      'offline',
      'offline',
      'ready',
      'ready',
      'offline',
      'ready',
    ])
    expect(readiness(action('manage-projects'), offline)).toBe('ready')
    const channel = inChannel(OWNER, LEADS, { live: false })
    expect(readiness(action('channel-members'), channel), 'the list opens; adding and taking out wait').toBe('ready')
    expect(readiness(action('edit-channel'), channel)).toBe('offline')
  })

  it('does what each says', () => {
    const c = sheet(OWNER)
    expect(run('new-task', c)).toEqual([{ kind: 'new-task', project: uid(WEB), lane: null }])
    expect(run('new-project', c)).toEqual([{ kind: 'new-project' }])
    expect(run('new-page', c)).toEqual([`new page in ${uid(WEB)}`])
    expect(run('search', c)).toEqual(['search'])
    expect(run('home', c)).toEqual(['/w/acme'])
    expect(run('assigned', c)).toEqual(['/w/acme/assigned'])
    expect(run('pinned', c)).toEqual(['/w/acme/pinned'])
    expect(run('board', { ...c, view: { kind: 'project', key: 'WEB', tab: 'labels' } })).toEqual(['/w/acme/p/WEB'])
    expect(run('overview', c)).toEqual(['/w/acme/p/WEB/overview'])
    expect(run('docs', c)).toEqual(['/w/acme/p/WEB/docs'])
    expect(run('archive', c)).toEqual(['/w/acme/p/WEB/archive'])
    expect(run('labels', c)).toEqual(['/w/acme/p/WEB/labels'])
    expect(run('access', c)).toEqual(['/w/acme/p/WEB/access'])
    expect(run('invite', c)).toEqual([{ kind: 'invite' }])
    expect(run('members', c)).toEqual(['/w/acme/members'])
    expect(run('invites', c)).toEqual(['/w/acme/invites'])
    expect(run('audit', c)).toEqual(['/w/acme/audit'])
    expect(run('account', c)).toEqual(['/w/acme/account'])
    expect(run('settings', c)).toEqual(['/w/acme/settings'])
    expect(run('layout', c)).toEqual(['show as list'])
    expect(run('layout', { ...c, layout: 'list' })).toEqual(['show as kanban'])
    expect(run('board', { ...c, view: { kind: 'project', key: 'web', tab: 'archive' } }), 'the key as it is').toEqual([
      '/w/acme/p/WEB',
    ])
    expect(run('pin', c)).toEqual([{ type: 'Pin', project_id: uid(WEB), kind: 'task', item_id: uid(11) }])
    expect(run('archive-task', c)).toEqual([{ type: 'ArchiveTask', id: uid(11) }])
    expect(run('sign-out', c)).toEqual(['sign out'])
    // New API Token… opens over Account, which lists the tokens (the Mac app's, M7).
    expect(run('new-api-token', c)).toEqual(['/w/acme/account', { kind: 'new-token' }])
    expect(run('new-api-token', { ...c, view: { kind: 'account' } })).toEqual([{ kind: 'new-token' }])

    const pinned = sheet(OWNER)
    pinned.snap.pins = { [uid(700)]: pin(700, WEB, 11, 'task', 'a') }
    expect(run('pin', pinned)).toEqual([{ type: 'Unpin', pin_id: uid(700) }])
    const archived = sheet(OWNER)
    const gone = { ...archived, task: { ...archived.task!, archived_at: '2026-12-06T10:00:00Z' } }
    expect(run('archive-task', gone)).toEqual([{ type: 'RestoreTask', id: uid(11) }])
    expect(run('project-settings', c)).toEqual([{ kind: 'project-settings', project: uid(WEB) }])
    expect(run('change-icon', c)).toEqual([{ kind: 'change-icon', project: uid(WEB) }])
    expect(run('edit-theme', c)).toEqual([{ kind: 'theme', project: uid(WEB) }])
    expect(run('import', c)).toEqual(['import file'])
    expect(run('manage-projects', c)).toEqual([{ kind: 'manage-projects' }])
    expect(run('archive-project', c)).toEqual([{ type: 'ArchiveProject', id: uid(WEB) }])
    expect(run('delete-project', c)).toEqual([{ kind: 'delete-project', project: uid(WEB), fromManage: false }])
    const shut = sheet(OWNER)
    shut.snap.projects[uid(WEB)] = { ...shut.snap.projects[uid(WEB)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(run('archive-project', shut)).toEqual([{ type: 'UnarchiveProject', id: uid(WEB) }])
  })

  it("offers the Project menu to the project's managers, on its tabs and its pages, and names it in Cmd-K", () => {
    const look: ActionId[] = ['project-settings', 'change-icon', 'edit-theme']
    const offered = (c: ActionContext) => ready(c).filter((id) => look.includes(id))
    expect(offered(at(OWNER))).toEqual(look)
    expect(offered(at(OWNER, { view: { kind: 'project', key: 'WEB', tab: 'access' } }))).toEqual(look)
    for (const who of [MEMBER, VIEWER, GUEST]) expect(offered(at(who)), `person ${who}`).toEqual([])
    const manager = at(MEMBER)
    manager.snap.project_members.push({ project_id: uid(WEB), user_id: uid(MEMBER), role: 'manager' })
    expect(offered(manager), "a project's manager who isn't the owner or an admin").toEqual(look)
    const archived = at(OWNER)
    archived.snap.projects[uid(WEB)] = { ...archived.snap.projects[uid(WEB)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(offered(archived), 'managers keep their level on an archived project').toEqual(look)
    expect(offered(at(OWNER, { view: { kind: 'home' } })), 'no project on screen').toEqual([])
    expect(offered(onPage(OWNER, PLAN)), 'one of its pages').toEqual(look)
    expect(offered(onPage(OWNER, HANDBOOK)), "a workspace page is no project's").toEqual([])
    expect(
      look.map((id) => readiness(action(id), at(OWNER, { live: false }))),
      'each changes the project, so waits for the connection',
    ).toEqual(['offline', 'offline', 'offline'])

    // From one of its pages, Change Icon goes to the board first: the picker opens under the icon in
    // its header.
    const page = onPage(OWNER, PLAN)
    expect(run('project-settings', page)).toEqual([{ kind: 'project-settings', project: uid(WEB) }])
    expect(run('change-icon', page)).toEqual(['/w/acme/p/WEB', { kind: 'change-icon', project: uid(WEB) }])
    expect(run('edit-theme', page)).toEqual([{ kind: 'theme', project: uid(WEB) }])
    expect(run('change-icon', at(OWNER, { view: { kind: 'project', key: 'web', tab: 'docs' } }))).toEqual([
      { kind: 'change-icon', project: uid(WEB) },
    ])

    expect(look.map((id) => action(id).paletteLabel?.(at(OWNER)))).toEqual([
      'Project Settings for Website…',
      'Change Icon of Website…',
      'Edit Theme of Website…',
    ])
  })

  it("offers Manage Projects to all but guests, and Archive and Delete to the project's managers, named in Cmd-K", () => {
    const manage = action('manage-projects')
    for (const who of [OWNER, MEMBER, VIEWER]) {
      expect(manage.available(at(who)), `person ${who}`).toBe(true)
      expect(manage.available(at(who, { view: { kind: 'home' } })), `person ${who}, at Home`).toBe(true)
    }
    expect(manage.available(at(GUEST)), "guests don't share the workspace's order").toBe(false)
    const project: ActionId[] = ['archive-project', 'delete-project']
    const offered = (c: ActionContext) => ready(c).filter((id) => project.includes(id))
    expect(offered(at(OWNER))).toEqual(project)
    expect(offered(onPage(OWNER, PLAN)), 'one of its pages').toEqual(project)
    expect(offered(onPage(OWNER, HANDBOOK)), "a workspace page is no project's").toEqual([])
    expect(offered(at(OWNER, { view: { kind: 'home' } }))).toEqual([])
    for (const who of [MEMBER, VIEWER, GUEST]) expect(offered(at(who)), `person ${who}`).toEqual([])
    const manager = at(MEMBER)
    manager.snap.project_members.push({ project_id: uid(WEB), user_id: uid(MEMBER), role: 'manager' })
    expect(offered(manager), "a project's manager who isn't the owner or an admin").toEqual(project)
    const archived = at(OWNER)
    archived.snap.projects[uid(WEB)] = { ...archived.snap.projects[uid(WEB)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(offered(archived), 'restored and deleted while archived').toEqual(project)
    expect(menu(archived, PAGE_MENUS).find((g) => g.menu === 'Project')!.items.map((i) => i.text)).toEqual([
      'Project Settings…',
      'Change Icon…',
      'Edit Theme…',
      'Manage Projects…',
      'Restore Project',
      'Delete Project…',
    ])
    expect(action('archive-project').menuLabel?.(at(OWNER, { view: { kind: 'home' } }))).toBe(
      'Archive or Restore Project',
    )
    expect(action('archive-project').paletteLabel?.(at(OWNER))).toBe('Archive Website')
    expect(action('archive-project').paletteLabel?.(archived)).toBe('Restore Website')
    expect(action('delete-project').paletteLabel?.(at(OWNER))).toBe('Delete Website…')
    // Import reaches the whole workspace: the owner's and admins'.
    expect(action('import').available(at(OWNER))).toBe(true)
    for (const who of [MEMBER, VIEWER, GUEST]) expect(action('import').available(at(who)), `person ${who}`).toBe(false)
  })

  it("offers chat's actions where they make sense, and to whom", () => {
    // Channels are made by everyone but guests; a private channel lists its members; a public or
    // private channel is edited by its maker, the owner and admins.
    const chat: ActionId[] = ['new-channel', 'new-dm', 'channel-members', 'edit-channel']
    const offered = (c: ActionContext) => ready(c).filter((id) => chat.includes(id))
    expect(offered(inChannel(OWNER, LEADS))).toEqual(chat)
    expect(offered(inChannel(MEMBER, LEADS)), 'a member of it who did not make it').toEqual([
      'new-channel',
      'new-dm',
      'channel-members',
    ])
    expect(offered(inChannel(OWNER, GENERAL)), 'a public channel has no list of members').toEqual([
      'new-channel',
      'new-dm',
      'edit-channel',
    ])
    expect(offered(inChannel(MEMBER, GENERAL))).toEqual(['new-channel', 'new-dm'])
    expect(offered(inChannel(OWNER, WEB_CHANNEL)), 'a project’s channel follows the project').toEqual([
      'new-channel',
      'new-dm',
    ])
    expect(offered(inChannel(OWNER, DM_OWNER_MEMBER)), 'nor a direct message').toEqual(['new-channel', 'new-dm'])
    expect(offered(inChannel(OWNER, 999)), 'a channel not there').toEqual(['new-channel', 'new-dm'])
    expect(offered(inChannel(GUEST, WEB_CHANNEL)), 'guests make no channels').toEqual(['new-dm'])
    const admin = inChannel(MEMBER, LEADS)
    admin.snap.people[uid(MEMBER)] = { ...admin.snap.people[uid(MEMBER)]!, role: 'admin' }
    expect(offered(admin)).toEqual(chat)

    const c = inChannel(OWNER, LEADS)
    expect(run('new-channel', c)).toEqual([{ kind: 'new-channel' }])
    expect(run('new-dm', c)).toEqual([{ kind: 'new-dm' }])
    expect(run('channel-members', c)).toEqual([{ kind: 'channel-members', channel: uid(LEADS) }])
    expect(run('edit-channel', c)).toEqual([{ kind: 'edit-channel', channel: uid(LEADS) }])
    expect(action('channel-members').paletteLabel?.(c)).toBe('Members of #leads…')
    expect(action('edit-channel').paletteLabel?.(c)).toBe('Edit #leads…')
  })

  it('shows a board as a list or as Kanban, where a board is on screen, and says which it will do', () => {
    const layout = action('layout')
    expect(layout.available(at(VIEWER)), 'anyone who sees the board').toBe(true)
    expect(readiness(layout, at(OWNER, { live: false })), 'offline too: it changes only this browser').toBe('ready')
    for (const view of [
      { kind: 'home' },
      { kind: 'project', key: 'WEB', tab: 'docs' },
      { kind: 'project', key: 'NOPE', tab: 'board' },
      { kind: 'settings' },
    ] as View[]) {
      expect(layout.available(at(OWNER, { view })), JSON.stringify(view)).toBe(false)
    }
    expect(layout.menuLabel!(at(OWNER))).toBe('Show as List')
    expect(layout.paletteLabel!(at(OWNER))).toBe('Show as List')
    expect(layout.menuLabel!(at(OWNER, { layout: 'list' }))).toBe('Show as Kanban')
    expect(layout.paletteLabel!(at(OWNER, { layout: 'list' }))).toBe('Show as Kanban')
  })

  it("names the project and the work item where the page can't be seen: in Cmd-K, and in the item's menu", () => {
    const c = sheet(OWNER)
    expect(action('new-task').paletteLabel?.(c)).toBe('New Work Item in Website…')
    expect(action('pin').paletteLabel?.(c)).toBe('Pin WEB-1')
    expect(action('archive-task').paletteLabel?.(c)).toBe('Archive WEB-1')
    const both = sheet(OWNER)
    both.snap.pins = { [uid(700)]: pin(700, WEB, 11, 'task', 'a') }
    const archived = { ...both, task: { ...both.task!, archived_at: '2026-12-06T10:00:00Z' } }
    expect(action('pin').paletteLabel?.(both)).toBe('Unpin WEB-1')
    expect(action('archive-task').paletteLabel?.(archived)).toBe('Restore WEB-1')
    expect(menu(archived, ITEM_MENUS)[0]!.items.map((i) => i.text)).toEqual(['Unpin', 'Restore'])
    expect(menu(at(OWNER), ITEM_MENUS)[0]!.items.map((i) => [i.text, i.state]), 'no work item open').toEqual([
      ['Pin or Unpin Work Item', 'unavailable'],
      ['Archive or Restore Work Item', 'unavailable'],
    ])
  })

  it("offers a page's actions on its screen, to whom they make sense", () => {
    const pages: ActionId[] = ['new-page', 'edit-page', 'page-history', 'move-page', 'archive-page']
    const offered = (c: ActionContext) => ready(c).filter((id) => pages.includes(id))
    expect(offered(onPage(OWNER, PLAN))).toEqual(pages)
    expect(offered(onPage(OWNER, HANDBOOK)), 'a workspace page').toEqual(pages)
    expect(offered(onPage(VIEWER, PLAN)), 'a viewer of its project reads it, and its history').toEqual(['page-history'])
    expect(offered(onPage(VIEWER, HANDBOOK)), 'members edit the workspace’s pages').toEqual(pages)
    expect(offered(onPage(GUEST, PLAN)), 'a guest who edits its project').toEqual(pages)
    expect(offered(onPage(GUEST, HANDBOOK)), "a page they can't see is no page, and no place for one").toEqual([])
    expect(offered(onPage(OWNER, 999)), 'nor is one not there: a new page goes in the workspace').toEqual(['new-page'])
    // Nor is one the replica still holds that the person can't see now: a member just made a guest.
    const demoted = onPage(VIEWER, HANDBOOK)
    demoted.snap.people[uid(VIEWER)] = { ...demoted.snap.people[uid(VIEWER)]!, role: 'guest' }
    expect(offered(demoted)).toEqual([])

    // While someone else edits it, it isn't edited or archived here (it would turn read-only under
    // their typing); it is while this person does.
    const held = onPage(OWNER, PLAN, { pageHolder: uid(MEMBER) })
    expect(offered(held)).toEqual(['new-page', 'page-history', 'move-page'])
    expect(offered(onPage(OWNER, PLAN, { pageHolder: uid(OWNER) }))).toEqual(pages)

    const archived = onPage(MEMBER, PLAN)
    archived.snap.docs[uid(PLAN)] = { ...archived.snap.docs[uid(PLAN)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(offered(archived), 'an archived page is read, and restored').toEqual([
      'new-page',
      'page-history',
      'archive-page',
    ])
    expect(offered({ ...archived, pageHolder: uid(OWNER) }), 'whoever held it').toContain('archive-page')
    const viewed = onPage(VIEWER, PLAN)
    viewed.snap.docs[uid(PLAN)] = { ...viewed.snap.docs[uid(PLAN)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(offered(viewed), 'by those who can edit it').toEqual(['page-history'])
    const shut = onPage(MEMBER, PLAN)
    shut.snap.docs[uid(PLAN)] = { ...shut.snap.docs[uid(PLAN)]!, archived_at: '2026-12-06T10:00:00Z' }
    shut.snap.projects[uid(WEB)] = { ...shut.snap.projects[uid(WEB)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(offered(shut), 'not while its project is archived, nor are pages made there').toEqual(['page-history'])

    // On a project's page, the project's actions act on its project, as on its tabs.
    expect(ready(onPage(OWNER, PLAN))).toEqual(expect.arrayContaining(['new-task', 'board', 'docs', 'access']))
    expect(ready(onPage(OWNER, HANDBOOK))).not.toContain('new-task')
    expect(ready(onPage(OWNER, HANDBOOK))).not.toContain('board')

    const offline = onPage(OWNER, PLAN, { live: false })
    expect(
      pages.map((id) => readiness(action(id), offline)),
      'Edit and View and History work offline, as on the page',
    ).toEqual(['offline', 'ready', 'ready', 'offline', 'offline'])
  })

  it("says what a page's actions do, and does it", () => {
    const words = (c: ActionContext) => menu(c, ['Page'])[0]!.items.map((i) => [i.text, i.state])
    const c = onPage(OWNER, PLAN)
    expect(words(c)).toEqual([
      ['View Page', 'ready'],
      ['Page History…', 'ready'],
      ['Move Page…', 'ready'],
      ['Archive Page', 'ready'],
    ])
    expect(words({ ...c, reading: true })[0]).toEqual(['Edit Page', 'ready'])
    expect(words({ ...c, pageHolder: uid(MEMBER) })).toEqual([
      ['Edit or View Page', 'unavailable'],
      ['Page History…', 'ready'],
      ['Move Page…', 'ready'],
      ['Archive Page', 'unavailable'],
    ])
    const archived = onPage(OWNER, PLAN)
    archived.snap.docs[uid(PLAN)] = { ...archived.snap.docs[uid(PLAN)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(words(archived)).toEqual([
      ['Edit or View Page', 'unavailable'],
      ['Page History…', 'ready'],
      ['Move Page…', 'unavailable'],
      ['Restore Page', 'ready'],
    ])
    expect(words(at(OWNER)), 'no page on screen').toEqual([
      ['Edit or View Page', 'unavailable'],
      ['Page History…', 'unavailable'],
      ['Move Page…', 'unavailable'],
      ['Archive or Restore Page', 'unavailable'],
    ])
    for (const id of ['edit-page', 'archive-page'] as const) {
      expect(action(id).paletteLabel?.(c), id).toBe(action(id).menuLabel?.(c))
      expect(action(id).paletteLabel?.(archived), id).toBe(action(id).menuLabel?.(archived))
    }
    expect(action('new-page').paletteLabel?.(c), 'where it goes').toBe('New Page in Website')
    expect(action('new-page').paletteLabel?.(at(OWNER))).toBe('New Page in Website')
    expect(action('new-page').paletteLabel?.(onPage(OWNER, HANDBOOK))).toBe('New Workspace Page')
    expect(action('new-page').paletteLabel?.(at(OWNER, { view: { kind: 'home' } }))).toBe('New Workspace Page')

    expect(run('new-page', c)).toEqual([`new page in ${uid(WEB)}`])
    expect(run('new-page', onPage(OWNER, HANDBOOK))).toEqual(['new page in the workspace'])
    expect(run('new-page', at(OWNER, { view: { kind: 'pinned' } }))).toEqual(['new page in the workspace'])
    expect(run('edit-page', c)).toEqual(['read'])
    expect(run('edit-page', { ...c, reading: true })).toEqual(['edit'])
    expect(run('page-history', c)).toEqual([{ kind: 'page-history', doc: uid(PLAN) }])
    expect(run('move-page', c)).toEqual([{ kind: 'move-page', doc: uid(PLAN) }])
    expect(run('archive-page', c), 'what was typed in it is saved first').toEqual([
      `stop editing ${uid(PLAN)}`,
      { type: 'ArchiveDoc', id: uid(PLAN) },
    ])
    expect(run('archive-page', archived)).toEqual([{ type: 'RestoreDoc', id: uid(PLAN) }])
    expect(run('docs', c), "a project's page: its project's tabs").toEqual(['/w/acme/p/WEB/docs'])
    expect(run('new-task', c)).toEqual([{ kind: 'new-task', project: uid(WEB), lane: null }])
  })
})
