import { describe, expect, it } from 'vitest'
import { GUEST, MEMBER, OWNER, SECRET, t0, uid, VIEWER, WEB, world } from './state/fixtures'
import { findProject, findTask, itemHref, itemOf, launchPlace, pathOf, staffOnly, viewOf, type Place } from './view'

const CHANNEL = uid(300)
const PAGE = uid(400)

describe('a workspace’s addresses', () => {
  it('name its screens', () => {
    expect(viewOf([])).toEqual({ kind: 'home' })
    expect(viewOf(['assigned'])).toEqual({ kind: 'assigned' })
    expect(viewOf(['pinned'])).toEqual({ kind: 'pinned' })
    expect(viewOf(['members'])).toEqual({ kind: 'members' })
    expect(viewOf(['invites'])).toEqual({ kind: 'invites' })
    expect(viewOf(['audit'])).toEqual({ kind: 'audit' })
    expect(viewOf(['account'])).toEqual({ kind: 'account' })
    expect(viewOf(['settings'])).toEqual({ kind: 'settings' })
    expect(viewOf(['p', 'WEB'])).toEqual({ kind: 'project', key: 'WEB', tab: 'board' })
    expect(viewOf(['p', 'WEB', 'overview'])).toEqual({ kind: 'project', key: 'WEB', tab: 'overview' })
    expect(viewOf(['p', 'WEB', 'docs'])).toEqual({ kind: 'project', key: 'WEB', tab: 'docs' })
    expect(viewOf(['p', 'WEB', 'archive'])).toEqual({ kind: 'project', key: 'WEB', tab: 'archive' })
    expect(viewOf(['p', 'WEB', 'labels'])).toEqual({ kind: 'project', key: 'WEB', tab: 'labels' })
    expect(viewOf(['p', 'WEB', 'access'])).toEqual({ kind: 'project', key: 'WEB', tab: 'access' })
    expect(viewOf(['c', CHANNEL])).toEqual({ kind: 'channel', id: CHANNEL })
    expect(viewOf(['c', `{${CHANNEL.toUpperCase()}}`]), 'an id as the server reads one').toEqual({
      kind: 'channel',
      id: CHANNEL,
    })
    expect(viewOf(['d', PAGE])).toEqual({ kind: 'doc', id: PAGE })
    expect(viewOf(['d', PAGE.toUpperCase()])).toEqual({ kind: 'doc', id: PAGE })
  })

  it('name nothing else', () => {
    const paths = [
      ['nope'],
      ['assigned', 'x'],
      ['members', 'x'],
      ['invites', 'x'],
      ['audit', 'x'],
      ['account', 'x'],
      ['settings', 'x'],
      ['p'],
      ['p', 'WEB', 'board'],
      ['p', 'WEB', 'archive', 'x'],
      ['c'],
      ['c', 'general'],
      ['c', `${CHANNEL}x`],
      ['c', CHANNEL, 'x'],
      ['d'],
      ['d', 'handbook'],
      ['d', PAGE, 'x'],
      ['p', 'WEB', 'docs', PAGE],
    ]
    for (const path of paths) {
      expect(viewOf(path), path.join('/')).toEqual({ kind: 'not-found' })
    }
  })

  it('are made back from the screen', () => {
    const views: Place[] = [
      { kind: 'home' },
      { kind: 'assigned' },
      { kind: 'pinned' },
      { kind: 'members' },
      { kind: 'invites' },
      { kind: 'audit' },
      { kind: 'account' },
      { kind: 'settings' },
      { kind: 'project', key: 'WEB', tab: 'board' },
      { kind: 'project', key: 'WEB', tab: 'overview' },
      { kind: 'project', key: 'WEB', tab: 'docs' },
      { kind: 'project', key: 'WEB', tab: 'archive' },
      { kind: 'project', key: 'WEB', tab: 'labels' },
      { kind: 'project', key: 'WEB', tab: 'access' },
      { kind: 'channel', id: CHANNEL },
      { kind: 'doc', id: PAGE },
    ]
    for (const view of views) expect(viewOf(pathOf(view))).toEqual(view)
    expect(pathOf({ kind: 'project', key: 'WEB', tab: 'docs' })).toEqual(['p', 'WEB', 'docs'])
    expect(pathOf({ kind: 'project', key: 'WEB', tab: 'overview' })).toEqual(['p', 'WEB', 'overview'])
    expect(pathOf({ kind: 'doc', id: PAGE })).toEqual(['d', PAGE])
    expect(pathOf({ kind: 'project', key: 'WEB', tab: 'access' })).toEqual(['p', 'WEB', 'access'])
    expect(pathOf({ kind: 'channel', id: CHANNEL })).toEqual(['c', CHANNEL])
  })

  it('keep the owner’s and admins’ screens apart', () => {
    const staff = (['members', 'invites', 'audit'] as const).map((kind) => staffOnly({ kind }))
    expect(staff).toEqual([true, true, true])
    const others = (['home', 'assigned', 'pinned', 'account', 'settings', 'not-found'] as const).map((kind) =>
      staffOnly({ kind }),
    )
    expect(others).toEqual([false, false, false, false, false, false])
    expect(staffOnly({ kind: 'project', key: 'WEB', tab: 'board' })).toBe(false)
    expect(staffOnly({ kind: 'channel', id: CHANNEL })).toBe(false)
    expect(staffOnly({ kind: 'doc', id: PAGE })).toBe(false)
  })

  it('find a project by its key, in any case, only when the person can see it', () => {
    expect(findProject(world(OWNER), 'WEB')?.id).toBe(uid(WEB))
    expect(findProject(world(OWNER), 'web')?.id, 'keys are capitals').toBe(uid(WEB))
    expect(findProject(world(OWNER), 'SEC')?.id).toBe(uid(SECRET))
    expect(findProject(world(MEMBER), 'SEC'), 'a private project the member is not in').toBeUndefined()
    expect(findProject(world(OWNER), 'NOPE')).toBeUndefined()
  })

  it('match capitals only by the letters a key can have', () => {
    const snap = world(OWNER)
    snap.projects[uid(WEB)]!.key = 'WESS'
    expect(findProject(snap, 'wess')?.id).toBe(uid(WEB))
    // 'ß' is 'SS' in capitals, but no key has it.
    expect(findProject(snap, 'weß')).toBeUndefined()
  })

  it('open the last viewed project when the app opens, when Settings says so and it can be seen', () => {
    const board = { kind: 'project', key: 'WEB', tab: 'board' }
    expect(launchPlace(world(OWNER), 'last_project', uid(WEB))).toEqual(board)
    expect(launchPlace(world(OWNER), 'last_project', uid(SECRET))).toEqual({ ...board, key: 'SEC' })
    expect(launchPlace(world(OWNER), 'home', uid(WEB)), 'Home unless asked').toBeNull()
    expect(launchPlace(world(OWNER), 'last_project', null), 'none viewed yet').toBeNull()
    expect(launchPlace(world(GUEST), 'last_project', uid(SECRET)), 'one they can’t see (any more)').toBeNull()
    // A project the page still holds while the server takes it away.
    const leaving = { ...world(OWNER), me: uid(GUEST) }
    expect(launchPlace(leaving, 'last_project', uid(WEB)), 'one they still see').toEqual(board)
    expect(launchPlace(leaving, 'last_project', uid(SECRET)), 'one still held that they can’t see').toBeNull()
    expect(launchPlace(world(OWNER), 'last_project', uid(77)), 'one deleted').toBeNull()
    const archived = world(OWNER)
    archived.projects[uid(WEB)] = { ...archived.projects[uid(WEB)]!, archived_at: t0 }
    expect(launchPlace(archived, 'last_project', uid(WEB)), 'one archived since').toBeNull()
  })
})

describe('a work item’s address', () => {
  it('opens it over the screen that is open', () => {
    expect(itemOf('?item=WEB-12')).toBe('WEB-12')
    expect(itemOf('?other=1&item=web-3')).toBe('web-3')
    expect(itemOf('?item=%20WEB-2%20'), 'spaces around it are dropped').toBe('WEB-2')
    for (const search of ['', '?', '?item=', '?item=%20', '?other=WEB-1']) {
      expect(itemOf(search), search).toBeNull()
    }
    expect(itemHref('WEB-12')).toBe('?item=WEB-12')
    expect(itemOf(itemHref('WEB-12'))).toBe('WEB-12')
  })

  it('finds the item by its project’s key and number, in any case, archived too', () => {
    const snap = world(OWNER)
    expect(findTask(snap, 'WEB-2')?.id).toBe(uid(12))
    expect(findTask(snap, 'web-2')?.id).toBe(uid(12))
    expect(findTask(snap, 'SEC-1')?.id).toBe(uid(21))
    snap.tasks[uid(12)]!.archived_at = '2026-12-05T09:00:00Z'
    expect(findTask(snap, 'WEB-2')?.id, 'an archived item still opens').toBe(uid(12))
  })

  it('finds nothing the person can’t see, nothing that isn’t there, and nothing that isn’t an id', () => {
    expect(findTask(world(MEMBER), 'SEC-1'), 'a private project the member is not in').toBeUndefined()
    expect(findTask(world(VIEWER), 'WEB-1')?.id, 'a viewer sees the item').toBe(uid(11))
    for (const ref of ['WEB-9', 'NOPE-1', 'WEB-0', 'WEB', 'WEB-', '-2', 'WEB-2x', '12']) {
      expect(findTask(world(OWNER), ref), ref).toBeUndefined()
    }
    const snap = world(OWNER)
    snap.tasks[uid(12)]!.number = 0
    expect(findTask(snap, 'WEB-0'), 'an item the server hasn’t numbered yet has no address').toBeUndefined()
  })
})
