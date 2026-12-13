// A page's screen: M5's page in the desktop app (views/docs.rs) with the prototype's words.
import { describe, expect, it } from 'vitest'
import {
  canRestore,
  cannotCreate,
  conflictBy,
  leaseEndedText,
  mentionsOf,
  moveOp,
  moveRows,
  pageDialogStays,
  pageNote,
  pagePeople,
  pageRows,
  revisionLine,
  saveText,
  secondsLeft,
  showsEditor,
  shownText,
  titleSave,
} from './page'
import { MAX_DOC_TITLE } from './state/docs-rules'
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
  SECRET,
  T0,
  task,
  TODO,
  uid,
  VIEWER,
  WEB,
} from './state/fixtures'
import { timeAt } from './state/time'
import type { RevisionRecord } from './types/RevisionRecord'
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

  it('shows what someone else is typing while they hold the page, else what this person typed, else its text', () => {
    const snap = docsWorld(OWNER)
    expect(shownText(page(snap, HANDBOOK), undefined)).toBe('# Handbook\n\nHow we work.')
    expect(shownText(page(snap, HANDBOOK), { user: uid(MEMBER), content: 'Live' })).toBe('Live')
    expect(shownText(page(snap, HANDBOOK), undefined, 'Typed')).toBe('Typed')
    expect(shownText(page(snap, HANDBOOK), undefined, '')).toBe('')
    expect(shownText(page(snap, HANDBOOK), { user: uid(MEMBER), content: 'Live' }, 'Typed')).toBe('Live')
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
    // Comments the server found, on work items the page knows of.
    const comment = (id: number, on: string) => ({
      id: uid(id), task_id: on, project_id: snap.tasks[uid(11)]!.project_id, author_id: uid(MEMBER), body: said,
      mentions: [], created_at: timeAt(T0), edited_at: null, deleted_at: null,
    })
    const known = comment(901, uid(11))
    expect(mentionsOf(snap, uid(ONBOARDING), [], [known, comment(902, uid(998))])).toEqual([
      { kind: 'comment', comment: known, task: snap.tasks[uid(11)] },
    ])
  })
})

describe('editing a page', () => {
  it('shows the editor while this person edits the page, nobody else holds it, and they didn’t pick View', () => {
    const [me, them] = [uid(MEMBER), uid(OWNER)]
    expect(showsEditor(true, true, null, me, false)).toBe(true)
    expect(showsEditor(true, true, me, me, false), 'their own lease').toBe(true)
    expect(showsEditor(true, true, them, me, false), 'someone else’s, from a snapshot loaded again').toBe(false)
    expect(showsEditor(true, false, null, me, false), 'editing not under way').toBe(false)
    expect(showsEditor(false, true, null, me, false), 'can only read it').toBe(false)
    expect(showsEditor(true, true, null, me, true), 'View').toBe(false)
  })

  it('offers @ the people who can read the page, this person too', () => {
    const snap = docsWorld(OWNER)
    snap.people[uid(MEMBER)] = { ...snap.people[uid(MEMBER)]!, deactivated: true }
    const names = (n: number) => pagePeople(snap, page(snap, n)).map((p) => p.name)
    // A workspace page: everyone but guests and people deactivated, by name.
    expect(names(HANDBOOK)).toEqual(['Maya Owner', 'Vera Viewer'])
    // A project's page: whoever can see the project, its guests too.
    expect(names(PLAN)).toEqual(['Gus Guest', 'Maya Owner', 'Vera Viewer'])
  })

  it('says how the text stands, in the header', () => {
    expect(saveText(null, 4)).toBe('v4')
    expect(saveText({ kind: 'unchanged' }, 4)).toBe('v4')
    expect(saveText({ kind: 'saving' }, 4)).toBe('Saving…')
    expect(saveText({ kind: 'saved', version: 5 }, 4)).toBe('Saved · v5')
    expect(saveText({ kind: 'waiting' }, 4)).toBe('Not saved yet: saves when back online')
  })

  it('saves a title as one trimmed line; an empty one goes back, a long one says why', () => {
    expect(titleSave('Plan', 'Plan')).toEqual({ kind: 'keep' })
    expect(titleSave('  Plan ', 'Plan')).toEqual({ kind: 'revert', title: 'Plan' })
    expect(titleSave('   ', 'Plan')).toEqual({ kind: 'revert', title: 'Plan' })
    expect(titleSave('', 'Plan')).toEqual({ kind: 'revert', title: 'Plan' })
    expect(titleSave(' Launch  plan ', 'Plan')).toEqual({ kind: 'rename', title: 'Launch  plan' })
    expect(titleSave('خطة الإطلاق', 'Plan')).toEqual({ kind: 'rename', title: 'خطة الإطلاق' })
    expect(titleSave('x'.repeat(MAX_DOC_TITLE), 'Plan')).toEqual({ kind: 'rename', title: 'x'.repeat(MAX_DOC_TITLE) })
    expect(titleSave('x'.repeat(MAX_DOC_TITLE + 1), 'Plan')).toEqual({
      kind: 'invalid',
      message: `A page title has at most ${MAX_DOC_TITLE} characters.`,
    })
  })

  it('says when a lease ended: this person’s, or someone else’s on a page they can edit now', () => {
    expect(leaseEndedText(true, true)).toBe('You stopped typing for 30 s, so your edit lease was released.')
    expect(leaseEndedText(true, false)).toBe('You stopped typing for 30 s, so your edit lease was released.')
    expect(leaseEndedText(false, true)).toBe('The edit lease expired. You can edit this page now.')
    expect(leaseEndedText(false, false), 'nothing to say to someone who only reads it').toBeNull()
  })

  it('names who saved the text a save crossed', () => {
    const snap = docsWorld(OWNER)
    expect(conflictBy(snap, uid(MEMBER))).toBe('Omar Member')
    expect(conflictBy(snap, null)).toBe('someone')
    expect(conflictBy(snap, uid(999))).toBe('someone')
  })
})

describe("a page's history, its place, and new pages", () => {
  const revision = (note: RevisionRecord['note'], actor: number | null): RevisionRecord => ({
    id: uid(800),
    doc_id: uid(PLAN),
    version: 3,
    content: 'Old',
    actor_id: actor === null ? null : uid(actor),
    note,
    at: '2026-12-05T09:00:00Z',
  })

  it('says what each version was and who made it', () => {
    const snap = docsWorld(OWNER)
    expect(revisionLine(snap, revision('created', OWNER))).toEqual({
      did: 'Created',
      name: 'Maya Owner',
      person: snap.people[uid(OWNER)],
    })
    expect(revisionLine(snap, revision('edited', MEMBER))).toMatchObject({ did: 'Edited', name: 'Omar Member' })
    expect(revisionLine(snap, revision('restored', MEMBER))).toMatchObject({ did: 'Restored', name: 'Omar Member' })
    expect(revisionLine(snap, revision('edited', null))).toEqual({ did: 'Edited', name: 'Someone', person: undefined })
    expect(revisionLine(snap, revision('edited', 999)), "someone this person can't see").toEqual({
      did: 'Edited',
      name: 'Someone',
      person: undefined,
    })
  })

  it('restores a version for those who edit the page, while nobody else is', () => {
    const snap = docsWorld(OWNER)
    const plan = snap.docs[uid(PLAN)]!
    expect(canRestore(snap, plan, null)).toBe(true)
    expect(canRestore(snap, plan, uid(OWNER)), 'this person editing it').toBe(true)
    expect(canRestore(snap, plan, uid(MEMBER)), 'someone else editing it').toBe(false)
    const viewer = docsWorld(VIEWER)
    expect(canRestore(viewer, viewer.docs[uid(PLAN)]!, null), 'a viewer of its project').toBe(false)
    const archived = { ...plan, archived_at: '2026-12-06T10:00:00Z' }
    expect(canRestore(snap, archived, null), 'not while it is archived').toBe(false)
  })

  it('offers the top of its place (by its name) and the pages it can go under, marking where it is', () => {
    const snap = docsWorld(OWNER)
    snap.docs[uid(420)] = doc(420, null, ONBOARDING, 'First week', '', 'a')
    snap.docs[uid(421)] = doc(421, null, null, 'Policies', '', 'b')
    snap.docs[uid(422)] = { ...doc(422, null, null, 'Old policies', '', 'c'), archived_at: '2026-12-06T10:00:00Z' }
    const rows = (n: number) => moveRows(snap, snap.docs[uid(n)]!).map((r) => [r.parent, r.depth, r.title, r.here])
    expect(rows(ONBOARDING), 'not under itself or a page below it, nor an archived page').toEqual([
      [null, 0, 'Workspace', false],
      [uid(HANDBOOK), 1, 'Handbook', true],
      [uid(421), 1, 'Policies', false],
    ])
    expect(rows(421)).toEqual([
      [null, 0, 'Workspace', true],
      [uid(HANDBOOK), 1, 'Handbook', false],
      [uid(ONBOARDING), 2, 'Onboarding', false],
      [uid(420), 3, 'First week', false],
    ])
    expect(rows(PLAN), "a project's pages stay in it").toEqual([[null, 0, 'Website', true]])
    const guest = docsWorld(GUEST)
    guest.docs[uid(430)] = doc(430, WEB, null, 'Notes', '', 'b')
    expect(moveRows(guest, guest.docs[uid(PLAN)]!).map((r) => r.title)).toEqual(['Website', 'Notes'])
  })

  it('moves a page last under the place picked, and not at all where it is', () => {
    const snap = docsWorld(OWNER)
    const onboarding = snap.docs[uid(ONBOARDING)]!
    expect(moveOp(onboarding, null)).toEqual({
      type: 'MoveDoc',
      id: uid(ONBOARDING),
      parent_id: null,
      after: null,
      before: null,
    })
    expect(moveOp(onboarding, uid(HANDBOOK)), 'where it is').toBeNull()
    expect(moveOp(snap.docs[uid(HANDBOOK)]!, null)).toBeNull()
  })

  it("says why a page can't be made in a place", () => {
    expect(cannotCreate(docsWorld(OWNER), uid(WEB))).toBeNull()
    expect(cannotCreate(docsWorld(OWNER), null)).toBeNull()
    expect(cannotCreate(docsWorld(GUEST), uid(WEB)), 'a guest who edits the project').toBeNull()
    expect(cannotCreate(docsWorld(GUEST), null)).toBe(
      "Guests can't make workspace pages. Your project pages are in each project.",
    )
    expect(cannotCreate(docsWorld(VIEWER), uid(WEB))).toBe('You can view this project, not edit it.')
    const shut = docsWorld(OWNER)
    shut.projects[uid(SECRET)] = { ...shut.projects[uid(SECRET)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(cannotCreate(shut, uid(SECRET))).toBe('This project is archived, so its pages are read-only.')
  })

  it('keeps History open while the page can be seen, and Move while it can be moved', () => {
    const snap = docsWorld(MEMBER)
    expect(pageDialogStays(snap, { kind: 'page-history', doc: uid(PLAN) })).toBe(true)
    expect(pageDialogStays(snap, { kind: 'move-page', doc: uid(PLAN) })).toBe(true)
    expect(pageDialogStays(snap, { kind: 'page-history', doc: uid(999) }), 'a page gone').toBe(false)
    expect(pageDialogStays(snap, { kind: 'move-page', doc: uid(999) })).toBe(false)
    const archived = docsWorld(MEMBER)
    archived.docs[uid(PLAN)] = { ...archived.docs[uid(PLAN)]!, archived_at: '2026-12-06T10:00:00Z' }
    expect(pageDialogStays(archived, { kind: 'page-history', doc: uid(PLAN) }), 'archived, it is read').toBe(true)
    expect(pageDialogStays(archived, { kind: 'move-page', doc: uid(PLAN) }), 'and not moved').toBe(false)
    expect(pageDialogStays(snap, { kind: 'palette' }), 'not a page’s dialog').toBe(true)
  })
})
