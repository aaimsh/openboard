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
import {
  chatWorld,
  DM_OWNER_MEMBER,
  GENERAL,
  GUEST,
  LEADS,
  MEMBER,
  OWNER,
  pin,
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
  return { snap: world(me), slug: 'acme', view: BOARD, task: undefined, live: true, ...more }
}

/** In a channel, with the chat fixtures. */
function inChannel(me: number, channel: number, more: Partial<ActionContext> = {}): ActionContext {
  return at(me, { snap: chatWorld(me), view: { kind: 'channel', id: uid(channel) }, ...more })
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
      'new-channel': ['n c'],
      'new-dm': ['n m'],
      invite: ['shift+i'],
      search: ['mod+k', '/'],
      home: ['g h'],
      assigned: ['g a'],
      pinned: ['g p'],
      members: ['g m'],
      invites: ['g i'],
      audit: ['g l'],
      board: ['1'],
      docs: ['2'],
      archive: ['3'],
      labels: ['4'],
      access: ['5'],
      pin: ['p'],
      'archive-task': ['e'],
      'channel-members': ['shift+u'],
      'edit-channel': ['shift+r'],
      account: ['g u'],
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
    expect(page.map((g) => g.menu)).toEqual(['File', 'Go', 'View', 'Channel', 'Account'])
    expect(page.flatMap((g) => g.items.map((i) => i.action.id))).toEqual(
      ACTIONS.filter((a) => a.menu !== 'Work Item').map((a) => a.id),
    )
    expect(page.flatMap((g) => g.items.map((i) => i.text))).toEqual([
      'New Work Item…',
      'New Project…',
      'New Channel…',
      'New Direct Message…',
      'Invite People…',
      'Search…',
      'Go to Home',
      'Show Work Assigned to Me',
      'Show Pinned',
      'Members',
      'Invites',
      'Audit Log',
      'Board',
      'Docs',
      'Archive',
      'Labels and Modules',
      'Members & Access',
      'Channel Members…',
      'Edit Channel…',
      'Account…',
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
    const order = ['File', 'Go', 'View', 'Work Item', 'Channel', 'Account']
    const places = ACTIONS.map((a) => order.indexOf(a.menu))
    expect(places).toEqual([...places].sort((a, b) => a - b))
    expect(ACTIONS.at(-1)!.id).toBe('sign-out')
  })

  it('offers what makes sense where the page is, and to whom', () => {
    expect(ready(at(OWNER))).toEqual([
      'new-task',
      'new-project',
      'new-channel',
      'new-dm',
      'invite',
      'search',
      'home',
      'assigned',
      'pinned',
      'members',
      'invites',
      'audit',
      'board',
      'docs',
      'archive',
      'labels',
      'access',
      'account',
      'sign-out',
    ])
    expect(ready(at(OWNER, { view: { kind: 'home' } })), 'no project on screen').toEqual([
      'new-project',
      'new-channel',
      'new-dm',
      'invite',
      'search',
      'home',
      'assigned',
      'pinned',
      'members',
      'invites',
      'audit',
      'account',
      'sign-out',
    ])
    expect(ready(at(OWNER, { view: { kind: 'project', key: 'NOPE', tab: 'board' } })), 'a project not there').toEqual(
      ready(at(OWNER, { view: { kind: 'home' } })),
    )
    expect(ready(at(VIEWER)), 'a viewer adds nothing').not.toContain('new-task')
    expect(ready(at(GUEST)), 'guests make no projects').not.toContain('new-project')
    expect(ready(at(GUEST)), 'a guest who edits WEB').toContain('new-task')
    const archived = at(MEMBER)
    archived.snap.projects[uid(WEB)] = { ...archived.snap.projects[uid(WEB)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(ready(archived), "an archived project can't be added to").not.toContain('new-task')

    expect(ready(sheet(MEMBER))).toEqual([
      ...ready(at(MEMBER)).slice(0, -2),
      'pin',
      'archive-task',
      'account',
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

  it("gives the owner's and admins' actions to them only, as their screens are; Account is everyone's", () => {
    const staff: ActionId[] = ['invite', 'members', 'invites', 'audit']
    for (const who of [MEMBER, VIEWER, GUEST]) {
      expect(ready(at(who)).filter((id) => staff.includes(id)), `person ${who}`).toEqual([])
      expect(ready(at(who)), `person ${who}`).toContain('account')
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
      'new-channel',
      'pin',
      'archive-task',
    ])
    const guest = at(GUEST, { live: false })
    expect(readiness(action('new-project'), guest), "what can't be done at all isn't waiting").toBe('unavailable')
    const page = menu(offline, PAGE_MENUS)
    // New Direct Message and Invite People open; what their dialogs change waits.
    expect(page[0]!.items.map((i) => i.state)).toEqual([
      'offline',
      'offline',
      'offline',
      'ready',
      'ready',
      'ready',
    ])
    const channel = inChannel(OWNER, LEADS, { live: false })
    expect(readiness(action('channel-members'), channel), 'the list opens; adding and taking out wait').toBe('ready')
    expect(readiness(action('edit-channel'), channel)).toBe('offline')
  })

  it('does what each says', () => {
    const c = sheet(OWNER)
    expect(run('new-task', c)).toEqual([{ kind: 'new-task', project: uid(WEB), lane: null }])
    expect(run('new-project', c)).toEqual([{ kind: 'new-project' }])
    expect(run('search', c)).toEqual(['search'])
    expect(run('home', c)).toEqual(['/w/acme'])
    expect(run('assigned', c)).toEqual(['/w/acme/assigned'])
    expect(run('pinned', c)).toEqual(['/w/acme/pinned'])
    expect(run('board', { ...c, view: { kind: 'project', key: 'WEB', tab: 'labels' } })).toEqual(['/w/acme/p/WEB'])
    expect(run('docs', c)).toEqual(['/w/acme/p/WEB/docs'])
    expect(run('archive', c)).toEqual(['/w/acme/p/WEB/archive'])
    expect(run('labels', c)).toEqual(['/w/acme/p/WEB/labels'])
    expect(run('access', c)).toEqual(['/w/acme/p/WEB/access'])
    expect(run('invite', c)).toEqual([{ kind: 'invite' }])
    expect(run('members', c)).toEqual(['/w/acme/members'])
    expect(run('invites', c)).toEqual(['/w/acme/invites'])
    expect(run('audit', c)).toEqual(['/w/acme/audit'])
    expect(run('account', c)).toEqual(['/w/acme/account'])
    expect(run('board', { ...c, view: { kind: 'project', key: 'web', tab: 'archive' } }), 'the key as it is').toEqual([
      '/w/acme/p/WEB',
    ])
    expect(run('pin', c)).toEqual([{ type: 'Pin', project_id: uid(WEB), kind: 'task', item_id: uid(11) }])
    expect(run('archive-task', c)).toEqual([{ type: 'ArchiveTask', id: uid(11) }])
    expect(run('sign-out', c)).toEqual(['sign out'])

    const pinned = sheet(OWNER)
    pinned.snap.pins = { [uid(700)]: pin(700, WEB, 11, 'task', 'a') }
    expect(run('pin', pinned)).toEqual([{ type: 'Unpin', pin_id: uid(700) }])
    const archived = sheet(OWNER)
    const gone = { ...archived, task: { ...archived.task!, archived_at: '2026-12-06T10:00:00Z' } }
    expect(run('archive-task', gone)).toEqual([{ type: 'RestoreTask', id: uid(11) }])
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
})
