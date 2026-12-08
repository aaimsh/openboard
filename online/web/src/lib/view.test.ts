import { describe, expect, it } from 'vitest'
import { MEMBER, OWNER, SECRET, uid, WEB, world } from './state/fixtures'
import { findProject, pathOf, viewOf, type Place } from './view'

describe('a workspace’s addresses', () => {
  it('name its screens', () => {
    expect(viewOf([])).toEqual({ kind: 'home' })
    expect(viewOf(['assigned'])).toEqual({ kind: 'assigned' })
    expect(viewOf(['pinned'])).toEqual({ kind: 'pinned' })
    expect(viewOf(['p', 'WEB'])).toEqual({ kind: 'project', key: 'WEB', tab: 'board' })
    expect(viewOf(['p', 'WEB', 'archive'])).toEqual({ kind: 'project', key: 'WEB', tab: 'archive' })
    expect(viewOf(['p', 'WEB', 'labels'])).toEqual({ kind: 'project', key: 'WEB', tab: 'labels' })
  })

  it('name nothing else', () => {
    for (const path of [['nope'], ['assigned', 'x'], ['p'], ['p', 'WEB', 'board'], ['p', 'WEB', 'archive', 'x']]) {
      expect(viewOf(path), path.join('/')).toEqual({ kind: 'not-found' })
    }
  })

  it('are made back from the screen', () => {
    const views: Place[] = [
      { kind: 'home' },
      { kind: 'assigned' },
      { kind: 'pinned' },
      { kind: 'project', key: 'WEB', tab: 'board' },
      { kind: 'project', key: 'WEB', tab: 'archive' },
      { kind: 'project', key: 'WEB', tab: 'labels' },
    ]
    for (const view of views) expect(viewOf(pathOf(view))).toEqual(view)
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
})
