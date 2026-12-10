// Ported from crates/ob-client/src/tests/docs_tests.rs: who may do what with a page.
import { describe, expect, it } from 'vitest'
import { Level } from './access'
import { level, visibleDoc } from './docs'
import { GUEST, HANDBOOK, MEMBER, OWNER, PLAN, SECRET, SPEC, VIEWER, WEB, docsWorld, t0, uid } from './fixtures'

function levelIn(snap: ReturnType<typeof docsWorld>, n: number): Level {
  return level(snap, snap.docs[uid(n)]!)
}

describe('pages', () => {
  it('guests never see workspace pages, and project pages follow the project', () => {
    const owner = docsWorld(OWNER)
    expect(levelIn(owner, HANDBOOK)).toBe(Level.Edit)
    expect(levelIn(owner, SPEC), 'managing edits').toBe(Level.Edit)
    const guest = docsWorld(GUEST)
    expect(Object.hasOwn(guest.docs, uid(HANDBOOK))).toBe(false)
    expect(levelIn(guest, PLAN), 'an editor on WEB').toBe(Level.Edit)
    const viewer = docsWorld(VIEWER)
    expect(levelIn(viewer, PLAN)).toBe(Level.View)
    expect(levelIn(viewer, HANDBOOK), 'a member edits workspace pages').toBe(Level.Edit)
  })

  it('archived pages and the pages of archived projects are read only', () => {
    const snap = docsWorld(OWNER)
    snap.docs[uid(HANDBOOK)]!.archived_at = t0
    expect(levelIn(snap, HANDBOOK)).toBe(Level.View)
    snap.projects[uid(WEB)]!.archived_at = t0
    expect(levelIn(snap, PLAN)).toBe(Level.View)
    expect(levelIn(snap, SPEC), 'another project’s page').toBe(Level.Edit)
  })

  it('hides a page from someone who was deactivated, or who lost the project', () => {
    const snap = docsWorld(MEMBER)
    expect(visibleDoc(snap, uid(PLAN))?.title).toBe('Launch plan')
    // A page left behind in the snapshot (its project went first) is not shown.
    delete snap.projects[uid(SECRET)]
    expect(levelIn(snap, SPEC)).toBe(Level.None)
    expect(visibleDoc(snap, uid(SPEC))).toBeUndefined()
    snap.people[uid(MEMBER)]!.deactivated = true
    expect(levelIn(snap, HANDBOOK)).toBe(Level.None)
    expect(visibleDoc(snap, uid(9999))).toBeUndefined()
    expect(visibleDoc(snap, 'constructor')).toBeUndefined()
  })
})
