// A page's screen: M5's page in the desktop app (views/docs.rs) with the prototype's words.
import { describe, expect, it } from 'vitest'
import { mentionsOf, pageNote, pageRows, secondsLeft, shownText } from './page'
import {
  chatWorld,
  doc,
  docsWorld,
  GENERAL,
  GUEST,
  HANDBOOK,
  LEADS,
  MEMBER,
  message,
  ONBOARDING,
  OWNER,
  PLAN,
  T0,
  task,
  TODO,
  uid,
  VIEWER,
  WEB,
} from './state/fixtures'
import { timeAt } from './state/time'
import type { Snapshot } from './types/Snapshot'

const lease = (page: number, user: number, ms: number) => ({
  doc_id: uid(page),
  user_id: uid(user),
  until: timeAt(T0 + ms),
})
const page = (snap: Snapshot, n: number) => snap.docs[uid(n)]!

describe('a page’s screen', () => {
  it('lists a place’s pages as a tree, then its archived pages, newest archived first', () => {
    const snap = docsWorld(OWNER)
    const rows = (project: number | null) =>
      pageRows(snap, project === null ? null : uid(project)).map(([depth, d]) => [depth, d.title])
    expect(rows(null)).toEqual([
      [0, 'Handbook'],
      [1, 'Onboarding'],
    ])
    expect(rows(WEB)).toEqual([[0, 'Launch plan']])
    const older = doc(451, null, null, 'Older', '', 'b')
    older.archived_at = timeAt(T0)
    snap.docs[older.id] = older
    snap.docs[uid(HANDBOOK)]!.archived_at = timeAt(T0 + 1000)
    expect(rows(null), 'a page under an archived one moves to the top').toEqual([
      [0, 'Onboarding'],
      [0, 'Handbook'],
      [0, 'Older'],
    ])
  })

  it('lists no pages this person can’t see', () => {
    const snap = docsWorld(OWNER)
    // Made a guest a moment ago: the workspace's pages are still here, and hidden.
    snap.people[uid(OWNER)]!.role = 'guest'
    expect(pageRows(snap, null)).toEqual([])
    expect(pageRows(docsWorld(GUEST), null)).toEqual([])
    expect(pageRows(docsWorld(MEMBER), uid(WEB)).map(([, d]) => d.title)).toEqual(['Launch plan'])
  })

  it('says who is editing the page and for how long yet, and whether this person may edit it after', () => {
    const snap = docsWorld(VIEWER)
    expect(pageNote(snap, page(snap, PLAN), lease(PLAN, OWNER, 29_500), T0)).toEqual({
      kind: 'editing',
      user: uid(OWNER),
      name: 'Maya Owner',
      seconds: 30,
      canEdit: false,
    })
    expect(pageNote(snap, page(snap, HANDBOOK), lease(HANDBOOK, MEMBER, 30_001), T0)).toEqual({
      kind: 'editing',
      user: uid(MEMBER),
      name: 'Omar Member',
      seconds: 31,
      canEdit: true,
    })
    const stranger = { ...lease(HANDBOOK, 99, 1000) }
    expect(pageNote(snap, page(snap, HANDBOOK), stranger, T0)).toMatchObject({ name: 'Someone', seconds: 1 })
  })

  it('says nothing of this person’s own lease, nor of a page they can edit', () => {
    const snap = docsWorld(OWNER)
    expect(pageNote(snap, page(snap, HANDBOOK), lease(HANDBOOK, OWNER, 10_000), T0)).toBeNull()
    expect(pageNote(snap, page(snap, HANDBOOK), null, T0)).toBeNull()
    expect(pageNote(snap, page(snap, PLAN), null, T0)).toBeNull()
  })

  it('says why a page can only be read', () => {
    const viewer = docsWorld(VIEWER)
    expect(pageNote(viewer, page(viewer, PLAN), null, T0)).toEqual({
      kind: 'read-only',
      text: 'View only: you can view this project.',
    })
    const snap = docsWorld(OWNER)
    snap.docs[uid(HANDBOOK)]!.archived_at = timeAt(T0)
    expect(pageNote(snap, page(snap, HANDBOOK), null, T0)).toEqual({
      kind: 'read-only',
      text: 'This page is archived, so it is read-only.',
    })
    snap.docs[uid(PLAN)]!.archived_at = timeAt(T0)
    snap.projects[uid(WEB)]!.archived_at = timeAt(T0)
    expect(pageNote(snap, page(snap, PLAN), null, T0), 'the project first').toEqual({
      kind: 'read-only',
      text: 'This project is archived, so its pages are read-only.',
    })
  })

  it('counts a lease’s seconds up, as the server writes its times', () => {
    expect(secondsLeft(timeAt(T0 + 30_000), T0)).toBe(30)
    expect(secondsLeft(timeAt(T0 + 29_001), T0)).toBe(30)
    expect(secondsLeft(timeAt(T0 + 1), T0)).toBe(1)
    expect(secondsLeft(timeAt(T0 - 5000), T0), 'ended, until the page hears so').toBe(1)
    expect(secondsLeft('2026-12-05T09:00:10.000999999Z', T0), 'nine digits: read to the millisecond').toBe(10)
    expect(secondsLeft('2026-12-05T09:00:10.5Z', T0)).toBe(11)
    expect(secondsLeft('2026-12-05T09:00:10Z', T0)).toBe(10)
    expect(secondsLeft('not a time', T0), 'never “NaN s”').toBe(1)
  })

  it('shows what someone else is typing while they hold the page, else its text', () => {
    const snap = docsWorld(OWNER)
    expect(shownText(page(snap, HANDBOOK), undefined)).toBe('# Handbook\n\nHow we work.')
    expect(shownText(page(snap, HANDBOOK), { user: uid(MEMBER), content: 'Live' })).toBe('Live')
  })

  it('lists where a page is mentioned: messages in channels it knows of, then pages, then work items', () => {
    const snap = docsWorld(OWNER)
    snap.channels = chatWorld(OWNER).channels
    const said = `See @[Handbook](doc:${uid(HANDBOOK)})`
    snap.docs[uid(PLAN)]!.content = said
    snap.tasks[uid(11)]!.notes = said
    const archived = doc(450, null, null, 'Old notes', said, 'z')
    archived.archived_at = timeAt(T0)
    snap.docs[archived.id] = archived
    snap.tasks[uid(15)] = { ...task(15, TODO, 5, 'Archived item', 'z'), notes: said, archived_at: timeAt(T0) }
    const inGeneral = message(GENERAL, 1, MEMBER, said)
    const elsewhere = { ...message(LEADS, 2, MEMBER, said), channel_id: uid(999) }
    expect(mentionsOf(snap, uid(HANDBOOK), [inGeneral, elsewhere])).toEqual([
      { kind: 'message', message: inGeneral, channel: snap.channels[uid(GENERAL)] },
      { kind: 'page', page: snap.docs[uid(PLAN)] },
      { kind: 'task', task: snap.tasks[uid(11)] },
    ])
    expect(mentionsOf(snap, uid(ONBOARDING), [])).toEqual([])
  })
})
