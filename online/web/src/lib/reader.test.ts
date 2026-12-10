import { describe, expect, it } from 'vitest'
import { readerOf } from './reader'
import { DONE, GUEST, HANDBOOK, MEMBER, OWNER, PLAN, SPEC, VIEWER, docsWorld, uid } from './state/fixtures'

const ORIGIN = 'https://board.test'

describe('what a person can see, for Markdown', () => {
  it('names people by their names now, and knows the reader', () => {
    const snap = docsWorld(MEMBER)
    snap.people[uid(OWNER)]!.name = 'Maya Renamed'
    const reader = readerOf(snap, ORIGIN)
    expect(reader.origin).toBe(ORIGIN)
    expect(reader.person(uid(OWNER))).toEqual({ name: 'Maya Renamed', me: false })
    expect(reader.person(uid(MEMBER))).toEqual({ name: 'Omar Member', me: true })
    expect(reader.person(uid(99)), 'someone the reader can’t see').toBeNull()
    expect(reader.person('constructor')).toBeNull()
  })

  it('shows the work items the reader can see, with their kind and whether they are done', () => {
    const snap = docsWorld(OWNER)
    snap.tasks[uid(14)]!.kind = 'bug'
    const reader = readerOf(snap, ORIGIN)
    expect(snap.tasks[uid(14)]!.lane_id).toBe(uid(DONE))
    expect(reader.task('WEB', 4)).toEqual({ ref: 'WEB-4', title: 'Logo', kind: 'bug', done: true, href: '?item=WEB-4' })
    expect(reader.task('WEB', 1)).toMatchObject({ ref: 'WEB-1', title: 'Header', done: false })
    expect(reader.task('SEC', 1)?.title).toBe('Secret plan')
    expect(readerOf(docsWorld(VIEWER), ORIGIN).task('SEC', 1), 'a project the viewer can’t see').toBeNull()
    expect(reader.task('WEB', 99)).toBeNull()
    expect(reader.task('web', 1), 'keys are capitals').toBeNull()
    snap.tasks[uid(11)]!.number = 0
    expect(reader.task('WEB', 0), 'a work item not numbered yet').toBeNull()
    expect(reader.taskLink('WEB-2')).toBe('?item=WEB-2')
    expect(reader.taskLink('SEC-9')).toBeNull()
  })

  it('shows the pages the reader can see', () => {
    expect(readerOf(docsWorld(OWNER), ORIGIN).page(uid(SPEC))).toEqual({ title: 'Spec', href: `/w/acme/d/${uid(SPEC)}` })
    const plan = { title: 'Launch plan', href: `/w/acme/d/${uid(PLAN)}` }
    expect(readerOf(docsWorld(VIEWER), ORIGIN).page(uid(PLAN))).toEqual(plan)
    const renamed = docsWorld(VIEWER)
    renamed.workspace.slug = 'acme-co'
    expect(readerOf(renamed, ORIGIN).page(uid(PLAN))?.href, 'in the workspace as it is named now').toBe(
      `/w/acme-co/d/${uid(PLAN)}`,
    )
    expect(readerOf(docsWorld(GUEST), ORIGIN).page(uid(HANDBOOK)), 'guests don’t see workspace pages').toBeNull()
    expect(readerOf(docsWorld(VIEWER), ORIGIN).page(uid(SPEC))).toBeNull()
    // Pages held that the reader may not see (yet): a guest given a workspace page, someone deactivated.
    const guest = docsWorld(GUEST)
    guest.docs[uid(HANDBOOK)] = docsWorld(OWNER).docs[uid(HANDBOOK)]!
    expect(readerOf(guest, ORIGIN).page(uid(HANDBOOK))).toBeNull()
    const gone = docsWorld(MEMBER)
    gone.people[uid(MEMBER)]!.deactivated = true
    expect(readerOf(gone, ORIGIN).page(uid(HANDBOOK))).toBeNull()
  })
})
