// Ported from crates/ob-client/src/tests/docs_tests.rs (and the pages' part of m7_tests.rs): who
// may do what with a page, the tree, and this person's editing: the text sent live, autosave, the
// lease, and conflicts that keep both texts.
import { describe, expect, it } from 'vitest'
import { ApiError } from '../api'
import type { Snapshot } from '../types/Snapshot'
import { Level } from './access'
import { callRequest } from './calls'
import { SUGGEST_PAGES, insertion, suggestions } from './chat'
import { docMention } from './chat-rules'
import {
  archived,
  both,
  canCreate,
  crumbs,
  editor,
  level,
  mentioningDoc,
  pagesMentioningTask,
  parentsFor,
  tree,
  visibleDoc,
} from './docs'
import { holder } from './docs-rules'
import {
  GUEST,
  HANDBOOK,
  MEMBER,
  ONBOARDING,
  OWNER,
  PLAN,
  SECRET,
  SPEC,
  T0,
  VIEWER,
  WEB,
  doc as fixtureDoc,
  docEvent,
  docsWorld,
  event,
  t0,
  uid,
} from './fixtures'
import { applyOp, request, type NewDoc, type Op } from './ops'
import { place } from './position'
import { Store, type Cmd, type PerformCmd, type Update } from './store'
import { timeAt } from './time'

function live(me: number, snap: Snapshot = docsWorld(me)): Store {
  const s = new Store()
  s.receive({ type: 'snapshot', snapshot: snap }, T0)
  s.receive({ type: 'status', conn: 'live' }, T0)
  return s
}

/** `n` milliseconds after the start. */
function ms(n: number): number {
  return T0 + n
}

function apiError(status: number, code: string, message: string, details: unknown): ApiError {
  return new ApiError(status, code, message, undefined, details)
}

/** The answer never came. */
function lost(): ApiError {
  return new ApiError(0, 'offline', "Can't reach the server. Check the connection and try again.")
}

/** The frames and saves among commands, in words. */
function sent(cmds: readonly Cmd[]): string[] {
  return cmds.map((c) => {
    if (c.type === 'live' && c.live.kind === 'doc.frame') return `frame ${c.live.content}`
    if (c.type === 'live' && c.live.kind === 'doc.edit') return `edit ${c.live.editing}`
    if (c.type === 'perform' && c.change.type === 'SaveDoc') return `save v${c.change.base_version} ${c.change.content}`
    return JSON.stringify(c)
  })
}

function saveOp(cmds: readonly Cmd[]): number {
  const save = cmds.find((c): c is PerformCmd => c.type === 'perform' && c.change.type === 'SaveDoc')
  if (save === undefined) throw new Error('no save')
  return save.op
}

function done(op: number, seq: number): Update {
  return { type: 'done', op, seq }
}

function failed(op: number, error: ApiError): Update {
  return { type: 'failed', op, error }
}

function shown(s: Store): Snapshot {
  return s.shown!
}

function levelIn(snap: Snapshot, n: number): Level {
  return level(snap, snap.docs[uid(n)]!)
}

function newDoc(n: number, project: number | null, parent: number | null, title: string): NewDoc {
  return {
    id: uid(n),
    project_id: project === null ? null : uid(project),
    parent_id: parent === null ? null : uid(parent),
    title,
    content: '',
  }
}

describe('who may do what with a page', () => {
  it('guests never see workspace pages, and project pages follow the project', () => {
    const owner = live(OWNER)
    expect(levelIn(shown(owner), HANDBOOK)).toBe(Level.Edit)
    expect(levelIn(shown(owner), SPEC), 'managing edits').toBe(Level.Edit)
    const guest = live(GUEST)
    expect(Object.hasOwn(shown(guest).docs, uid(HANDBOOK))).toBe(false)
    expect(levelIn(shown(guest), PLAN), 'an editor on WEB').toBe(Level.Edit)
    const viewer = live(VIEWER)
    expect(levelIn(shown(viewer), PLAN)).toBe(Level.View)
    expect(levelIn(shown(viewer), HANDBOOK), 'a member edits workspace pages').toBe(Level.Edit)

    // Making pages: guests not in the workspace; viewers not in the project.
    expect(canCreate(shown(guest), null, null)).toBe(false)
    expect(canCreate(shown(guest), uid(WEB), null)).toBe(true)
    expect(canCreate(shown(viewer), null, uid(HANDBOOK))).toBe(true)
    expect(canCreate(shown(viewer), uid(WEB), null)).toBe(false)
    expect(canCreate(shown(owner), uid(WEB), uid(HANDBOOK)), 'a parent of another place').toBe(false)
    expect(viewer.begin({ type: 'CreateDoc', doc: newDoc(9, WEB, null, 'X') }, T0)).toBe('not-allowed')
    expect(viewer.begin({ type: 'SaveDoc', id: uid(PLAN), base_version: 1, content: 'x' }, T0)).toBe('not-allowed')
  })

  it('archived pages and the pages of archived projects are read only', () => {
    const s = live(OWNER)
    expect(typeof s.begin({ type: 'ArchiveDoc', id: uid(HANDBOOK) }, T0)).toBe('object')
    expect(shown(s).docs[uid(ONBOARDING)]!.archived_at, 'the pages under it too').not.toBeNull()
    expect(levelIn(shown(s), HANDBOOK)).toBe(Level.View)
    expect(s.startEditing(uid(HANDBOOK), T0)).toBe(false)
    expect(typeof s.begin({ type: 'RestoreDoc', id: uid(HANDBOOK) }, T0)).toBe('object')
    expect(shown(s).docs[uid(ONBOARDING)]!.archived_at).toBeNull()
    expect(typeof s.begin({ type: 'ArchiveProject', id: uid(WEB) }, T0)).toBe('object')
    expect(levelIn(shown(s), PLAN)).toBe(Level.View)
    expect(s.begin({ type: 'RestoreDoc', id: uid(PLAN) }, T0)).toBe('not-allowed')
    // Its managers keep managing it (to unarchive it), but no page is made in it.
    expect(canCreate(shown(s), uid(WEB), null), 'no page made in it, by its managers neither').toBe(false)
    const made = { id: uid(9), project_id: uid(WEB), parent_id: null, title: 'X', content: '' }
    expect(s.begin({ type: 'CreateDoc', doc: made }, T0)).toBe('not-allowed')
    expect(levelIn(shown(s), SPEC), 'another project’s page').toBe(Level.Edit)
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

  it('puts children under their parent, and never moves a page below itself', () => {
    const s = live(OWNER)
    expect(typeof s.begin({ type: 'CreateDoc', doc: newDoc(9, null, null, '  Team\nnotes ') }, T0)).toBe('object')
    const titles = tree(shown(s), null).map(([depth, d]) => [depth, d.title])
    expect(titles).toEqual([
      [0, 'Handbook'],
      [1, 'Onboarding'],
      [0, 'Team notes'],
    ])
    const handbook = shown(s).docs[uid(HANDBOOK)]!
    const parents = parentsFor(shown(s), handbook).map(([, d]) => d.title)
    expect(parents, 'not itself, not the page under it').toEqual(['Team notes'])
    const move = (parent: number): Op => ({
      type: 'MoveDoc',
      id: uid(HANDBOOK),
      parent_id: uid(parent),
      after: null,
      before: null,
    })
    expect(s.begin(move(ONBOARDING), T0)).toBe('not-allowed')
    expect(typeof s.begin(move(9), T0)).toBe('object')
    expect(crumbs(shown(s), shown(s).docs[uid(ONBOARDING)]!)).toEqual(['Workspace', 'Team notes', 'Handbook'])
    expect(crumbs(shown(s), shown(s).docs[uid(PLAN)]!)).toEqual(['Website'])
  })
})

describe('editing a page', () => {
  it('sends the text at most every 250 ms and saves it 700 ms after the last key', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    expect(s.startEditing(doc, T0)).toBe(true)
    expect(s.docEditing(doc)!.state(true)).toEqual({ kind: 'unchanged' })
    expect(sent(s.typeDoc(doc, 'a', ms(0))), 'the first key goes at once').toEqual(['frame a'])
    // The first frame takes the page.
    expect(s.editor(doc, ms(0))).toBe(uid(MEMBER))
    expect(s.typeDoc(doc, 'ab', ms(100)), 'too soon after the last frame').toEqual([])
    expect(s.tick(ms(200))).toEqual([])
    expect(sent(s.tick(ms(250)))).toEqual(['frame ab'])
    expect(s.typeDoc(doc, 'abc', ms(400))).toEqual([])
    expect(sent(s.tick(ms(500)))).toEqual(['frame abc'])
    expect(s.tick(ms(1000)), '700 ms after the last key, not before').toEqual([])
    expect(s.docEditing(doc)!.state(true)).toEqual({ kind: 'saving' })
    const cmds = s.tick(ms(1100))
    expect(sent(cmds)).toEqual(['save v1 abc'])
    expect(shown(s).docs[doc]!.content, 'shown at once').toBe('abc')
    // One save at a time: typing on goes out, its save waits for the first one's answer.
    expect(sent(s.typeDoc(doc, 'abcd', ms(1200)))).toEqual(['frame abcd'])
    expect(s.tick(ms(2000))).toEqual([])
    const more = s.receive(done(saveOp(cmds), 11), ms(2100))
    expect(sent(more), 'based on the version the first save made').toEqual(['save v2 abcd'])
    s.receive(done(saveOp(more), 12), ms(2200))
    expect(s.docEditing(doc)!.state(true)).toEqual({ kind: 'saved', version: 3 })
  })

  it('leaving a page saves what is left, then lets the page go', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'draft', ms(0))
    const cmds = s.stopEditing(doc, ms(10))
    expect(sent(cmds), 'at once, not after the pause').toEqual(['save v1 draft'])
    expect(s.docEditing(doc), 'the page is done with it').toBeUndefined()
    expect(s.editingAny, 'the save is still on its way').toBe(true)
    const after = s.receive(done(saveOp(cmds), 11), ms(50))
    expect(sent(after), 'let go once saved').toEqual(['edit false'])
    expect(s.editingAny).toBe(false)
    expect(s.editor(doc, ms(60))).toBeNull()
    // Nothing typed: let go at once.
    s.startEditing(doc, ms(100))
    expect(s.stopEditing(doc, ms(110)), 'never held: nothing to let go').toEqual([])
    expect(s.editingAny).toBe(false)
  })

  it('keeps both texts when a save is refused because someone saved meanwhile', () => {
    const doc = uid(HANDBOOK)
    let s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'mine', ms(0))
    let cmds = s.tick(ms(700))
    const details = { content: 'theirs', version: 2, user_id: uid(OWNER) }
    const err = apiError(409, 'conflict', 'Someone saved this page while your change was on its way.', details)
    s.receive(failed(saveOp(cmds), err), ms(800))
    expect(s.takeNotices()).toEqual([
      { type: 'doc-conflict', doc, mine: 'mine', theirs: 'theirs', theirsVersion: 2, by: uid(OWNER) },
    ])
    expect(s.tick(ms(5000)), 'nothing is saved until the person settles it').toEqual([])
    cmds = s.settleConflict(doc, 'both', 'mine', 'theirs', 2, ms(6000))
    expect(sent(cmds)).toEqual(['save v2 theirs\n\nmine'])
    expect(s.docEditing(doc)!.text).toBe('theirs\n\nmine')
    expect(s.docEditing(doc)!.replaced, 'the editor shows it').toBeGreaterThan(0)

    // Keeping theirs drops this person's text and saves nothing.
    s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'mine', ms(0))
    cmds = s.tick(ms(700))
    s.receive(failed(saveOp(cmds), apiError(409, 'conflict', 'x', details)), ms(800))
    expect(s.settleConflict(doc, 'theirs', 'mine', 'theirs', 2, ms(900))).toEqual([])
    const e = s.docEditing(doc)!
    expect([e.text, e.base, e.dirty()]).toEqual(['theirs', 2, false])
  })

  it('a save whose answer was lost is not a conflict with itself', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'mine', ms(0))
    const first = s.tick(ms(700))
    // The answer never came.
    expect(s.receive(failed(saveOp(first), lost()), ms(800))).toEqual([])
    expect(s.takeNotices(), 'kept, to be saved again').toEqual([])
    expect(s.tick(ms(900)), 'not again at once').toEqual([])
    const again = s.tick(ms(2800))
    expect(sent(again)).toEqual(['save v1 mine'])
    const details = { content: 'mine', version: 2, user_id: uid(MEMBER) }
    s.receive(failed(saveOp(again), apiError(409, 'conflict', 'x', details)), ms(950))
    expect(s.takeNotices()).toEqual([])
    expect(s.docEditing(doc)!.state(true)).toEqual({ kind: 'saved', version: 2 })
  })

  it('someone else taking the page stops this person and keeps what they typed', () => {
    const doc = uid(HANDBOOK)
    const until = timeAt(ms(30_000))
    const taken: Update = { type: 'live', live: { kind: 'doc.lease', doc_id: doc, user_id: uid(OWNER), until } }
    let s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'mine', ms(0))
    // The owner got there first: the frame didn't count.
    const cmds = s.receive(taken, ms(50))
    expect(s.docEditing(doc), 'out of the editor').toBeUndefined()
    // What was typed is still tried; the server decides.
    expect(sent(cmds)).toEqual(['save v1 mine'])
    const err = apiError(409, 'editing', 'Maya Owner is editing this page.', { user_id: uid(OWNER) })
    s.receive(failed(saveOp(cmds), err), ms(100))
    expect(s.takeNotices()).toEqual([
      { type: 'doc-unsaved', doc, mine: 'mine', why: "Maya Owner is editing this page. Your change wasn't saved." },
    ])
    expect(s.editingAny).toBe(false)
    expect(s.startEditing(doc, ms(200)), 'not while the owner edits').toBe(false)

    // Nothing typed: just out of the editor.
    s = live(MEMBER)
    s.startEditing(doc, T0)
    expect(s.receive(taken, ms(50))).toEqual([])
    expect(s.editingAny).toBe(false)
  })

  it('shows what others type until their lease ends', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    const frame = (content: string): Update => ({
      type: 'live',
      live: { kind: 'doc.frame', doc_id: doc, user_id: uid(OWNER), content, until: timeAt(ms(30_000)) },
    })
    s.receive(frame('Live text'), ms(0))
    expect(s.liveText(doc, ms(10))?.content).toBe('Live text')
    expect(s.editor(doc, ms(10))).toBe(uid(OWNER))
    expect(s.lease(doc, ms(10)), 'until when, for the page to count down').toEqual({
      doc_id: doc,
      user_id: uid(OWNER),
      until: timeAt(ms(30_000)),
    })
    expect(s.startEditing(doc, ms(10))).toBe(false)
    // Their lease ends: the saved text shows again.
    s.receive({ type: 'live', live: { kind: 'doc.lease', doc_id: doc, user_id: null, until: null } }, ms(20))
    expect(s.liveText(doc, ms(20))).toBeUndefined()
    expect(s.startEditing(doc, ms(30))).toBe(true)
    s.stopEditing(doc, ms(40))
    // Or it runs out.
    s.receive(frame('More'), ms(50))
    s.takeNotices()
    s.tick(ms(29_999))
    expect(s.takeNotices()).toEqual([])
    s.tick(ms(30_000))
    expect(s.takeNotices()).toEqual([{ type: 'lease-ended', doc, mine: false }])
    expect(s.liveText(doc, ms(30_001))).toBeUndefined()
    expect(s.editor(doc, ms(30_001))).toBeNull()
    expect(s.lease(doc, ms(30_001))).toBeNull()
  })

  it('this person’s lease runs out 30 s after their last frame', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    expect(sent(s.typeDoc(doc, 'a', ms(0)))).toEqual(['frame a'])
    const save = s.tick(ms(700))
    s.receive(done(saveOp(save), 11), ms(800))
    s.tick(ms(29_999))
    expect(s.takeNotices()).toEqual([])
    s.tick(ms(30_000))
    expect(s.takeNotices()).toEqual([{ type: 'lease-ended', doc, mine: true }])
    // Typing again takes it again.
    expect(sent(s.typeDoc(doc, 'ab', ms(31_000)))).toEqual(['frame ab'])
    expect(s.editor(doc, ms(31_000))).toBe(uid(MEMBER))
  })

  it('keeps text typed offline and saves it once back', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    s.receive({ type: 'status', conn: 'offline', retryAt: ms(1100) }, ms(100))
    expect(s.tick(ms(2000)), 'nothing goes while offline').toEqual([])
    expect(s.docEditing(doc)!.state(false)).toEqual({ kind: 'waiting' })
    expect(s.editor(doc, ms(2000)), 'who holds what is unknown offline').toBeNull()
    const cmds = s.receive({ type: 'status', conn: 'live' }, ms(3000))
    expect(sent(cmds)).toEqual(['save v1 a'])
  })

  it('follows someone else’s save when nothing typed waits', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    const theirs = { ...shown(s).docs[doc]!, content: 'Their text', version: 2 }
    s.receive({ type: 'events', events: [docEvent(11, OWNER, 'doc.content', theirs)] }, ms(10))
    let e = s.docEditing(doc)!
    expect([e.text, e.base, e.replaced]).toEqual(['Their text', 2, 1])
    // With typed text waiting, it stays, and its save will conflict (keeping both).
    s.typeDoc(doc, 'Their text, mine', ms(20))
    const newer = { ...theirs, content: 'Their newer text', version: 3 }
    s.receive({ type: 'events', events: [docEvent(12, OWNER, 'doc.content', newer)] }, ms(30))
    e = s.docEditing(doc)!
    expect([e.text, e.base]).toEqual(['Their text, mine', 2])
    expect(sent(s.tick(ms(800)))).toEqual(['save v2 Their text, mine'])
  })

  // Someone else's newer text, taken after this person's own save, is not this person's save: the
  // page shows its version ("v3"), not "Saved · v3".
  it('after someone else’s save the state is their version, not saved by this person', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'Mine', ms(0))
    let cmds = s.tick(ms(800))
    s.receive(done(saveOp(cmds), 11), ms(900))
    expect(s.docEditing(doc)!.state(true)).toEqual({ kind: 'saved', version: 2 })
    const theirs = { ...shown(s).docs[doc]!, content: 'Their text', version: 3 }
    s.receive({ type: 'events', events: [docEvent(12, OWNER, 'doc.content', theirs)] }, ms(40_000))
    const e = s.docEditing(doc)!
    expect([e.text, e.base]).toEqual(['Their text', 3])
    expect(e.state(true), 'shown as the page’s version').toEqual({ kind: 'unchanged' })
    // Typing on and saving makes it this person's save again.
    s.typeDoc(doc, 'Their text, mine', ms(41_000))
    cmds = s.tick(ms(42_000))
    expect(sent(cmds)).toEqual(['save v3 Their text, mine'])
    s.receive(done(saveOp(cmds), 13), ms(42_100))
    expect(s.docEditing(doc)!.state(true)).toEqual({ kind: 'saved', version: 4 })
  })

  it('a page archived while typing stops the editor and keeps the text', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'unsaved', ms(0))
    const archived = { ...shown(s).docs[doc]!, archived_at: timeAt(ms(10)) }
    const cmds = s.receive({ type: 'events', events: [docEvent(11, OWNER, 'doc.updated', archived)] }, ms(10))
    expect(s.editingAny).toBe(false)
    expect(s.takeNotices()).toEqual([
      { type: 'doc-unsaved', doc, mine: 'unsaved', why: 'This page was archived before your change was saved.' },
    ])
    expect(sent(cmds), 'the page is let go').toEqual(['edit false'])
  })

  it('each start of editing has its own number', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    expect(s.startEditing(doc, T0)).toBe(true)
    const first = s.docEditing(doc)!.run
    expect(s.startEditing(doc, T0), 'starting again while editing keeps the same one').toBe(true)
    expect(s.docEditing(doc)!.run).toBe(first)
    s.stopEditing(doc, T0)
    expect(s.docEditing(doc)).toBeUndefined()
    expect(s.startEditing(doc, ms(10))).toBe(true)
    expect(s.docEditing(doc)!.run, 'a new start').not.toBe(first)
  })
})

describe('everything saved', () => {
  it('waits for typed page text: its autosave, then the save’s answer', () => {
    let s = live(MEMBER)
    expect(s.startEditing(uid(HANDBOOK), T0)).toBe(true)
    expect(s.allSaved, 'editing, nothing typed').toBe(true)
    s.typeDoc(uid(HANDBOOK), '# Handbook\n\nHow we work. Now.', T0)
    expect(s.allSaved, 'typed, not saved').toBe(false)
    const cmds = s.stopEditing(uid(HANDBOOK), T0)
    expect(s.allSaved, 'the save is on its way').toBe(false)
    s.receive(done(saveOp(cmds), 11), T0)
    expect(s.allSaved).toBe(true)

    // Offline, typed page text is kept to save once back: not saved.
    s = live(MEMBER)
    s.startEditing(uid(HANDBOOK), T0)
    s.typeDoc(uid(HANDBOOK), 'Offline words', T0)
    s.receive({ type: 'status', conn: 'offline' }, T0)
    s.tick(ms(5000))
    expect(s.allSaved).toBe(false)
  })

  it('saving now saves each page’s typed text without waiting for the pause', () => {
    const s = live(MEMBER)
    s.startEditing(uid(HANDBOOK), T0)
    s.typeDoc(uid(HANDBOOK), 'Now.', T0)
    const saves = s.saveAllNow(T0).flatMap((c) => (c.type === 'perform' ? [c.change] : []))
    expect(saves).toEqual([{ type: 'SaveDoc', id: uid(HANDBOOK), base_version: 1, content: 'Now.' }])
    expect(s.saveAllNow(T0), 'the save is on its way: not twice').toEqual([])
    expect(s.docEditing(uid(HANDBOOK)), 'the page is let go once saved').toBeUndefined()
  })

  it('a page left offline is edited again when the person stays, its typed text kept', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'Offline words', T0)
    s.receive({ type: 'status', conn: 'offline' }, T0)
    expect(s.saveAllNow(T0), 'nothing goes while offline').toEqual([])
    expect(s.docEditing(doc), 'being left, its text kept to save once back').toBeUndefined()
    expect(s.startEditing(doc, T0), 'the person stayed: edited again, offline too').toBe(true)
    const e = s.docEditing(doc)!
    expect([e.text, e.dirty()]).toEqual(['Offline words', true])
    expect(s.startEditing(uid(ONBOARDING), T0), 'a page not being edited isn’t taken up offline').toBe(false)
  })
})

describe('what mentions a page', () => {
  it('finds the pages and work items that mention a page, and the pages that mention a work item', () => {
    const snap = docsWorld(MEMBER)
    const handbook = uid(HANDBOOK)
    const mention = docMention(handbook, 'Handbook')
    snap.docs[uid(PLAN)]!.content = `See ${mention}`
    snap.tasks[uid(11)]!.notes = `Per ${mention}`
    snap.tasks[uid(12)]!.notes = `\`${handbook}\``
    const [pages, tasks] = mentioningDoc(snap, handbook)
    expect(pages.map((d) => d.id)).toEqual([uid(PLAN)])
    expect(tasks.map((t) => t.id)).toEqual([uid(11)])
    // And the pages that mention a work item.
    snap.docs[uid(ONBOARDING)]!.content = 'Start with @WEB-1'
    expect(pagesMentioningTask(snap, snap.tasks[uid(11)]!).map((d) => d.id)).toEqual([uid(ONBOARDING)])
  })

  it('both texts are theirs, then a blank line, then mine', () => {
    expect(both('theirs\n', 'mine')).toBe('theirs\n\nmine')
    expect(both('', 'mine')).toBe('mine')
    expect(both('\n\n', 'mine')).toBe('mine')
    const lease = { doc_id: uid(1), user_id: uid(2), until: timeAt(ms(10)) }
    expect(holder(lease, ms(9))).toBe(uid(2))
    expect(editor({ [uid(1)]: lease }, uid(1), ms(9))).toBe(uid(2))
    expect(editor({ [uid(1)]: lease }, uid(1), ms(10))).toBeNull()
  })

  it('reads a page’s history and its mentions from the server', () => {
    const doc = uid(PLAN)
    expect(callRequest({ type: 'DocRevisions', doc }, uid(1))).toEqual({ method: 'GET', path: `/docs/${doc}/revisions` })
    expect(callRequest({ type: 'DocMentions', doc }, uid(1))).toEqual({ method: 'GET', path: `/docs/${doc}/mentions` })
  })

  it('@ offers the pages this person can see, near ones first, after people and work items', () => {
    const snap = docsWorld(MEMBER)
    const pages = (s: Snapshot, near: number | null, q: string) =>
      suggestions(s, [], near === null ? null : uid(near), q).filter((x) => x.kind === 'doc')
    const offered = (...ns: number[]) => ns.map((n) => ({ kind: 'doc', id: uid(n) }))
    // Near the project first, then the newest; at most three.
    snap.docs[uid(ONBOARDING)]!.updated_at = timeAt(T0 + 5 * 60_000)
    expect(pages(snap, WEB, '')).toEqual(offered(PLAN, ONBOARDING, HANDBOOK))
    expect(pages(snap, null, '')).toEqual(offered(ONBOARDING, HANDBOOK, PLAN))
    expect(SUGGEST_PAGES).toBe(3)
    snap.docs[uid(77)] = { ...fixtureDoc(77, null, null, 'Fourth page', '', 'b'), updated_at: timeAt(T0 - 60_000) }
    expect(pages(snap, WEB, '')).toEqual(offered(PLAN, ONBOARDING, HANDBOOK))
    expect(pages(snap, WEB, 'fourth')).toEqual(offered(77))
    // By title, folding case and Arabic forms; never by the text.
    expect(pages(snap, null, 'launch')).toEqual(offered(PLAN))
    expect(pages(snap, null, 'how we work')).toEqual([])
    snap.docs[uid(HANDBOOK)]!.title = 'دليل الإطلاق'
    expect(pages(snap, null, 'اطلاق')).toEqual(offered(HANDBOOK))
    // Pages come after people and work items.
    const all = suggestions(snap, [snap.people[uid(OWNER)]!], null, '')
    const first = all.findIndex((s) => s.kind === 'doc')
    expect(all[0]).toEqual({ kind: 'person', id: uid(OWNER) })
    expect(all.some((s) => s.kind === 'task')).toBe(true)
    expect(first).toBeGreaterThan(0)
    expect(all.slice(first).every((s) => s.kind === 'doc')).toBe(true)
    // Archived pages are not offered; a guest has only their projects' pages.
    snap.docs[uid(PLAN)]!.archived_at = t0
    expect(pages(snap, null, 'launch')).toEqual([])
    expect(pages(docsWorld(GUEST), null, '')).toEqual(offered(PLAN))
    // Nor a page this person can't read, while the snapshot still holds it.
    const guest = docsWorld(GUEST)
    guest.docs[uid(HANDBOOK)] = fixtureDoc(HANDBOOK, null, null, 'Handbook', '', 'a')
    expect(pages(guest, null, '')).toEqual(offered(PLAN))

    // Picking writes the title, which stands for the page.
    const [text, named] = insertion(docsWorld(MEMBER), { kind: 'doc', id: uid(PLAN) })!
    expect(text).toBe('@Launch plan')
    expect(named!.stored).toBe(docMention(uid(PLAN), 'Launch plan'))
    expect(insertion(docsWorld(MEMBER), { kind: 'doc', id: uid(99) })).toBeNull()
  })
})

describe('pages on the web', () => {
  it('follows who holds a page without showing a new snapshot', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    const before = s.shown
    let told = 0
    s.listen(() => told++)
    const frame: Update = {
      type: 'live',
      live: { kind: 'doc.frame', doc_id: doc, user_id: uid(OWNER), content: 'x', until: timeAt(ms(30_000)) },
    }
    s.receive(frame, ms(0))
    expect(s.editor(doc, ms(1))).toBe(uid(OWNER))
    expect(s.shown, 'the same snapshot: nothing else in the workspace changed').toBe(before)
    expect(told, 'the page is told').toBe(1)
    // A snapshot shown later never changes under the page that holds it.
    s.begin({ type: 'RenameDoc', id: uid(ONBOARDING), title: 'First day' }, ms(2))
    const later = s.shown!
    const leases = { ...later.leases }
    s.receive({ type: 'live', live: { kind: 'doc.lease', doc_id: doc, user_id: null, until: null } }, ms(3))
    expect(s.editor(doc, ms(3))).toBeNull()
    expect(later.leases).toEqual(leases)
  })

  it('takes a page out of its editor’s hands as soon as a change on its way archives it', () => {
    const s = live(OWNER)
    const doc = uid(ONBOARDING)
    s.receive(
      {
        type: 'live',
        live: { kind: 'doc.lease', doc_id: doc, user_id: uid(MEMBER), until: timeAt(ms(30_000)) },
      },
      ms(0),
    )
    expect(s.editor(doc, ms(1))).toBe(uid(MEMBER))
    expect(typeof s.begin({ type: 'ArchiveDoc', id: uid(HANDBOOK) }, ms(1))).toBe('object')
    expect(s.editor(doc, ms(2)), 'the server lets an archived page go').toBeNull()
    expect(s.lease(doc, ms(2))).toBeNull()
    expect(s.editor(uid(PLAN), ms(2)), 'nobody').toBeNull()
  })

  it('refuses page changes the server would refuse, before sending them', () => {
    const s = live(MEMBER)
    expect(s.begin({ type: 'RenameDoc', id: uid(HANDBOOK), title: ' \n ' }, T0), 'a title is needed').toBe(
      'not-allowed',
    )
    expect(s.begin({ type: 'RenameDoc', id: uid(HANDBOOK), title: 'x'.repeat(201) }, T0)).toBe('not-allowed')
    expect(s.begin({ type: 'CreateDoc', doc: newDoc(HANDBOOK, null, null, 'Again') }, T0), 'an id taken').toBe(
      'not-allowed',
    )
    expect(s.begin({ type: 'RestoreDoc', id: uid(HANDBOOK) }, T0), 'not archived').toBe('not-allowed')
    expect(s.begin({ type: 'ArchiveDoc', id: uid(9999) }, T0), 'no such page').toBe('not-allowed')
    const move = (parent: number | null): Op => ({
      type: 'MoveDoc',
      id: uid(ONBOARDING),
      parent_id: parent === null ? null : uid(parent),
      after: null,
      before: null,
    })
    expect(s.begin(move(PLAN), T0), 'into another place').toBe('not-allowed')
    expect(typeof s.begin(move(null), T0), 'to the top').toBe('object')
    // A page of a project this person can't see is not theirs to change.
    const guest = live(GUEST)
    expect(guest.begin({ type: 'CreateDoc', doc: newDoc(9, SECRET, null, 'X') }, T0)).toBe('not-allowed')
    expect(guest.begin({ type: 'CreateDoc', doc: newDoc(9, WEB, null, 'X') }, T0)).not.toBe('not-allowed')
  })

  it('keeps a page whose text goes over its limit for the person, as the server refuses it', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'long', ms(0))
    const cmds = s.tick(ms(700))
    const err = apiError(400, 'invalid', 'A page holds at most 256 KB of text.', null)
    expect(sent(s.receive(failed(saveOp(cmds), err), ms(800))), 'let go').toEqual(['edit false'])
    expect(s.takeNotices()).toEqual([
      { type: 'doc-unsaved', doc, mine: 'long', why: 'A page holds at most 256 KB of text.' },
    ])
    expect(shown(s).docs[doc]!.content, 'the change taken back').toBe('# Handbook\n\nHow we work.')
  })

  it('shows a page made here at the end of its place, titled as the server will', () => {
    const s = live(OWNER)
    s.begin({ type: 'CreateDoc', doc: { ...newDoc(9, null, HANDBOOK, '   '), content: 'a\r\nb' } }, ms(5))
    const made = shown(s).docs[uid(9)]!
    expect([made.title, made.content, made.version, made.parent_id]).toEqual(['Untitled', 'a\nb', 1, uid(HANDBOOK)])
    expect([made.created_by, made.updated_by, made.created_at]).toEqual([uid(OWNER), uid(OWNER), timeAt(ms(5))])
    expect(made.position > shown(s).docs[uid(ONBOARDING)]!.position, 'after the page there').toBe(true)
    expect(tree(shown(s), null).map(([depth, d]) => [depth, d.title])).toEqual([
      [0, 'Handbook'],
      [1, 'Onboarding'],
      [1, 'Untitled'],
    ])
  })
})

describe('pages, closely', () => {
  const frame = (doc: string, who: number, content: string, until: string | null): Update => ({
    type: 'live',
    live: { kind: 'doc.frame', doc_id: doc, user_id: uid(who), content, until },
  })
  const lease = (doc: string, who: number | null, until: string | null): Update => ({
    type: 'live',
    live: { kind: 'doc.lease', doc_id: doc, user_id: who === null ? null : uid(who), until },
  })
  const conflict = (details: unknown) => apiError(409, 'conflict', 'Someone saved this page meanwhile.', details)
  const unsaved = (s: Store) =>
    s.takeNotices().map((n) => (n.type === 'doc-unsaved' ? `${n.mine}: ${n.why}` : n.type))
  const madeViewer = (seq: number) =>
    event(seq, OWNER, 'project.member_set', { project_id: uid(WEB), user_id: uid(MEMBER), role: 'viewer' })

  it('stops editing when the page can no longer be changed here, keeps the typed text, and says why', () => {
    // Its project archived: an event about the project, not the page.
    let s = live(MEMBER)
    s.startEditing(uid(PLAN), T0)
    s.typeDoc(uid(PLAN), 'one', ms(0))
    const web = { ...shown(s).projects[uid(WEB)]!, archived_at: timeAt(ms(10)) }
    const cmds = s.receive({ type: 'events', events: [event(11, OWNER, 'project.updated', web)] }, ms(10))
    expect(unsaved(s)).toEqual(['one: This project is archived, so its pages are read-only.'])
    expect(sent(cmds), 'the page is let go').toEqual(['edit false'])
    expect(s.editingAny).toBe(false)
    // The person made a viewer of the project.
    s = live(MEMBER)
    s.startEditing(uid(PLAN), T0)
    s.typeDoc(uid(PLAN), 'two', ms(0))
    s.receive({ type: 'events', events: [madeViewer(11)] }, ms(10))
    expect(unsaved(s)).toEqual(['two: You can no longer change this page.'])
    // The page deleted.
    s = live(MEMBER)
    s.startEditing(uid(HANDBOOK), T0)
    s.typeDoc(uid(HANDBOOK), 'three', ms(0))
    s.receive({ type: 'events', events: [docEvent(11, OWNER, 'doc.deleted', shown(s).docs[uid(HANDBOOK)]!)] }, ms(10))
    expect(unsaved(s)).toEqual(['three: The page is no longer there for you.'])
  })

  it('lets a save on its way answer for itself when the page goes read-only', () => {
    const s = live(MEMBER)
    const doc = uid(PLAN)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'mine', ms(0))
    const save = s.tick(ms(700))
    s.receive({ type: 'events', events: [madeViewer(11)] }, ms(750))
    expect(s.takeNotices(), 'not yet: the server may still take it').toEqual([])
    expect(s.editingAny).toBe(true)
    const err = apiError(403, 'forbidden', 'You can no longer change this page.', null)
    expect(sent(s.receive(failed(saveOp(save), err), ms(800)))).toEqual(['edit false'])
    expect(unsaved(s)).toEqual(['mine: You can no longer change this page.'])
    expect(s.editingAny).toBe(false)
  })

  it('follows saves made meanwhile when the workspace or a project is loaded again', () => {
    const s = live(MEMBER)
    s.startEditing(uid(HANDBOOK), T0)
    s.startEditing(uid(PLAN), T0)
    const snap = docsWorld(MEMBER)
    snap.head_seq = 20
    Object.assign(snap.docs[uid(HANDBOOK)]!, { content: 'Reloaded', version: 3 })
    s.receive({ type: 'snapshot', snapshot: snap }, ms(10))
    const handbook = s.docEditing(uid(HANDBOOK))!
    expect([handbook.text, handbook.base]).toEqual(['Reloaded', 3])
    const plan = { ...shown(s).docs[uid(PLAN)]!, content: 'From the bundle', version: 2 }
    const bundle = {
      head_seq: 21,
      project: shown(s).projects[uid(WEB)]!,
      project_members: [],
      lanes: [],
      labels: [],
      modules: [],
      tasks: [],
      channel: null,
      read: null,
      docs: [plan],
      leases: [],
    }
    s.receive({ type: 'bundle', bundle }, ms(20))
    const e = s.docEditing(uid(PLAN))!
    expect([e.text, e.base]).toEqual(['From the bundle', 2])
  })

  it('tells whoever listens as editing moves on', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    let told = 0
    s.listen(() => told++)
    s.startEditing(doc, T0)
    expect(told, 'editing began').toBe(1)
    s.typeDoc(doc, 'a', ms(0))
    expect(told, 'typed').toBe(2)
    s.typeDoc(doc, 'a', ms(10))
    expect(told, 'nothing changed').toBe(2)
  })

  it('checks who may restore, make and move pages as the server will', () => {
    // A viewer may not restore a page they could only read once restored; an editor may.
    const snap = docsWorld(VIEWER)
    snap.docs[uid(PLAN)]!.archived_at = t0
    expect(live(VIEWER, snap).begin({ type: 'RestoreDoc', id: uid(PLAN) }, T0)).toBe('not-allowed')
    const member = docsWorld(MEMBER)
    member.docs[uid(PLAN)]!.archived_at = t0
    expect(typeof live(MEMBER, member).begin({ type: 'RestoreDoc', id: uid(PLAN) }, T0)).toBe('object')
    // Someone deactivated makes no workspace pages.
    const gone = docsWorld(MEMBER)
    gone.people[uid(MEMBER)]!.deactivated = true
    expect(canCreate(gone, null, null)).toBe(false)
    // A viewer can put a page under none of the pages they can only read.
    const viewer = docsWorld(VIEWER)
    viewer.docs[uid(9)] = fixtureDoc(9, WEB, null, 'Notes', '', 'b')
    expect(parentsFor(viewer, viewer.docs[uid(PLAN)]!)).toEqual([])
    // A title the server would refuse changes nothing, even applied directly.
    const owner = docsWorld(OWNER)
    applyOp({ type: 'RenameDoc', id: uid(HANDBOOK), title: ' \n ' }, owner, t0)
    expect(owner.docs[uid(HANDBOOK)]!.title).toBe('Handbook')
  })

  it('restores a version only from the version it named, as this person', () => {
    const snap = docsWorld(OWNER)
    snap.docs[uid(PLAN)]!.updated_by = uid(MEMBER)
    const s = live(OWNER, snap)
    const restore = (base: number, content: string): Op => ({
      type: 'RestoreRevision',
      id: uid(PLAN),
      revision: uid(7),
      base_version: base,
      content,
    })
    s.begin(restore(2, 'Stale'), ms(1))
    expect(shown(s).docs[uid(PLAN)]!.content, 'its version is not the page’s').toBe('خطة الإطلاق')
    s.begin(restore(1, 'Old'), ms(2))
    const plan = shown(s).docs[uid(PLAN)]!
    expect([plan.content, plan.version, plan.updated_by, plan.updated_at]).toEqual([
      'Old',
      2,
      uid(OWNER),
      timeAt(ms(2)),
    ])
  })

  it('says a version was restored once the server took it, and why not when it didn’t', () => {
    const s = live(OWNER)
    const restore: Op = { type: 'RestoreRevision', id: uid(PLAN), revision: uid(7), base_version: 1, content: 'Old' }
    const first = s.begin(restore, ms(1)) as PerformCmd
    expect(s.takeNotices(), 'not before the answer').toEqual([])
    s.receive(done(first.op, 9), ms(2))
    expect(s.takeNotices()).toEqual([{ type: 'restored', doc: uid(PLAN) }])
    // Other changes to the page say nothing when taken.
    const rename = s.begin({ type: 'RenameDoc', id: uid(PLAN), title: 'Plan B' }, ms(3)) as PerformCmd
    s.receive(done(rename.op, 10), ms(4))
    expect(s.takeNotices()).toEqual([])
    const again = s.begin({ ...restore, base_version: 2 }, ms(5)) as PerformCmd
    const editing = apiError(409, 'editing', 'Omar Member is editing this page.', { user_id: uid(MEMBER) })
    s.receive(failed(again.op, editing), ms(6))
    expect(s.takeNotices()).toEqual([
      { type: 'refused', message: 'Omar Member is editing this page.', op: { ...restore, base_version: 2 } },
    ])
  })

  it('gives a page moved among its siblings the place the server will, leaving its own out', () => {
    const snap = docsWorld(OWNER)
    for (const [n, position] of [
      [501, 'b'],
      [502, 'c'],
    ] as const) {
      snap.docs[uid(n)] = { ...snap.docs[uid(HANDBOOK)]!, id: uid(n), title: `P${n}`, position }
    }
    const s = live(OWNER, snap)
    s.begin({ type: 'MoveDoc', id: uid(HANDBOOK), parent_id: null, after: null, before: uid(501) }, T0)
    const others: [string, string][] = [
      [uid(501), 'b'],
      [uid(502), 'c'],
    ]
    expect(shown(s).docs[uid(HANDBOOK)]!.position).toBe(place(others, null, uid(501), false))
  })

  it('lists archived pages newest archived first, then by title', () => {
    const snap = docsWorld(OWNER)
    snap.docs[uid(9)] = { ...fixtureDoc(9, null, null, 'Zeta', '', 'b'), archived_at: timeAt(T0 + 2000) }
    snap.docs[uid(ONBOARDING)]!.archived_at = timeAt(T0 + 2000)
    snap.docs[uid(HANDBOOK)]!.archived_at = timeAt(T0 + 1000)
    expect(archived(snap, null).map((d) => d.title)).toEqual(['Onboarding', 'Zeta', 'Handbook'])
  })

  it('finds what mentions a page or a work item: not itself, not archived, newest first', () => {
    const snap = docsWorld(MEMBER)
    const handbook = uid(HANDBOOK)
    const mention = docMention(handbook, 'Handbook')
    snap.docs[handbook]!.content = `Me: ${mention}`
    snap.docs[uid(ONBOARDING)]!.content = `Up: ${mention}`
    snap.docs[uid(PLAN)]!.content = `See ${mention}`
    snap.docs[uid(PLAN)]!.updated_at = timeAt(T0 + 5000)
    snap.tasks[uid(12)]!.notes = `Per ${mention}`
    snap.tasks[uid(12)]!.archived_at = t0
    const [pages, tasks] = mentioningDoc(snap, handbook)
    expect(pages.map((d) => d.title)).toEqual(['Launch plan', 'Onboarding'])
    expect(tasks).toEqual([])
    // The pages that mention a work item name its own project's key.
    snap.docs[uid(ONBOARDING)]!.content = 'Start with @WEB-1'
    snap.docs[uid(PLAN)]!.content = 'Then @WEB-1'
    snap.docs[handbook]!.content = 'Not @SEC-1'
    expect(pagesMentioningTask(snap, snap.tasks[uid(11)]!).map((d) => d.title)).toEqual(['Launch plan', 'Onboarding'])
  })

  it('shows what others type only while they hold the page, and never brings it back stale', () => {
    const doc = uid(HANDBOOK)
    const end = timeAt(ms(30_000))
    const later = timeAt(ms(90_000))
    // Past the lease's end, before time has passed for the store.
    let s = live(MEMBER)
    s.receive(frame(doc, OWNER, 'draft', end), ms(0))
    expect(s.liveText(doc, ms(29_999))?.content).toBe('draft')
    expect(s.liveText(doc, ms(30_000))).toBeUndefined()
    expect(s.lease(doc, ms(29_999))?.user_id).toBe(uid(OWNER))
    expect(s.lease(doc, ms(30_000))).toBeNull()
    // A frame without its end lasts a lease's 30 s.
    s = live(MEMBER)
    s.receive(frame(doc, OWNER, 'draft', null), ms(0))
    expect([s.editor(doc, ms(29_999)), s.editor(doc, ms(30_000))]).toEqual([uid(OWNER), null])
    // Their text goes with their lease: let go, taken by someone else, or not known while offline.
    const between: [string, Update[]][] = [
      ['let go', [lease(doc, null, null)]],
      ['taken', [lease(doc, VIEWER, later)]],
      [
        'offline',
        [
          { type: 'status', conn: 'offline' },
          { type: 'status', conn: 'live' },
        ],
      ],
    ]
    for (const [why, updates] of between) {
      s = live(MEMBER)
      s.receive(frame(doc, OWNER, 'draft', end), ms(0))
      for (const u of updates) s.receive(u, ms(10))
      s.receive(lease(doc, OWNER, later), ms(20))
      expect(s.liveText(doc, ms(30)), why).toBeUndefined()
    }
    // Or ran out.
    s = live(MEMBER)
    s.receive(frame(doc, OWNER, 'draft', end), ms(0))
    s.tick(ms(30_000))
    s.receive(lease(doc, OWNER, later), ms(30_010))
    expect(s.liveText(doc, ms(30_020))).toBeUndefined()
  })

  it('stops this person’s editing when someone else’s text comes in', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    expect(s.receive(frame(doc, OWNER, 'theirs', timeAt(ms(30_000))), ms(10))).toEqual([])
    expect(s.docEditing(doc)).toBeUndefined()
    expect(s.editingAny).toBe(false)
  })

  it('keeps a page whose conflict waits out of the editor until it is settled', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'mine', ms(0))
    const save = s.tick(ms(700))
    s.receive(failed(saveOp(save), conflict({ content: 'theirs', version: 2, user_id: uid(OWNER) })), ms(800))
    s.takeNotices()
    s.stopEditing(doc, ms(900))
    expect(s.startEditing(doc, ms(1000))).toBe(true)
    expect(s.docEditing(doc), 'the conflict is settled first').toBeUndefined()
    expect(sent(s.settleConflict(doc, 'both', 'mine', 'theirs', 2, ms(1100)))).toEqual(['save v2 theirs\n\nmine'])
  })

  it('sends nothing for the same text, or for a page being left', () => {
    const doc = uid(HANDBOOK)
    let s = live(MEMBER)
    s.startEditing(doc, T0)
    expect(sent(s.typeDoc(doc, 'a', ms(0)))).toEqual(['frame a'])
    expect(s.typeDoc(doc, 'a', ms(300)), 'the same text').toEqual([])
    const save = s.stopEditing(doc, ms(310))
    expect(sent(save)).toEqual(['save v1 a'])
    expect(s.typeDoc(doc, 'ab', ms(320)), 'the page is being left').toEqual([])
    expect(sent(s.receive(done(saveOp(save), 11), ms(700))), 'what was there is saved: let go').toEqual([
      'edit false',
    ])
    // Text typed just before leaving is saved, not sent live.
    s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    s.typeDoc(doc, 'ab', ms(100))
    expect(sent(s.stopEditing(doc, ms(150)))).toEqual(['save v1 ab'])
    expect(s.tick(ms(300))).toEqual([])
    // Offline, nothing goes.
    s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    s.receive({ type: 'status', conn: 'offline' }, ms(10))
    expect(s.typeDoc(doc, 'ab', ms(300))).toEqual([])
  })

  it('takes nobody’s page with a frame, when another person holds it', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    const snap = docsWorld(MEMBER)
    snap.leases[doc] = { doc_id: doc, user_id: uid(OWNER), until: timeAt(ms(60_000)) }
    s.receive({ type: 'snapshot', snapshot: snap }, ms(100))
    expect(sent(s.typeDoc(doc, 'ab', ms(300))), 'the server decides').toEqual(['frame ab'])
    expect(s.editor(doc, ms(300)), 'still theirs here').toBe(uid(OWNER))
  })

  it('keeps the text for the person when its save is refused here first', () => {
    const s = live(OWNER)
    const doc = uid(ONBOARDING)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'x', ms(0))
    s.begin({ type: 'ArchiveDoc', id: uid(HANDBOOK) }, ms(10))
    expect(sent(s.tick(ms(700)))).toEqual(['edit false'])
    expect(unsaved(s)).toEqual(['x: This page was archived before your change was saved.'])
    expect(s.editingAny).toBe(false)
  })

  it('keeps a page until its save on the way is answered, even with the text typed back', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    const before = '# Handbook\n\nHow we work.'
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'x', ms(0))
    const first = s.tick(ms(700))
    expect(sent(first)).toEqual(['save v1 x'])
    s.typeDoc(doc, before, ms(800))
    expect(s.stopEditing(doc, ms(810)), 'the save on its way answers first').toEqual([])
    expect(s.editingAny).toBe(true)
    const again = s.receive(done(saveOp(first), 11), ms(900))
    expect(sent(again), 'the text typed back is saved over it').toEqual([`save v2 ${before}`])
    expect(sent(s.receive(done(saveOp(again), 12), ms(1000)))).toEqual(['edit false'])
  })

  it('sends nothing live after someone took the page, until the person types again', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    s.typeDoc(doc, 'ab', ms(100))
    expect(sent(s.receive(lease(doc, OWNER, timeAt(ms(1000))), ms(150)))).toEqual(['save v1 ab'])
    s.tick(ms(1000))
    expect(s.startEditing(doc, ms(1100)), 'their lease ended').toBe(true)
    expect(s.tick(ms(1200)), 'nothing new typed').toEqual([])
  })

  it('is no conflict when the server has this person’s text, sent or typed since', () => {
    const doc = uid(HANDBOOK)
    // Its own save landed (its answer was lost); typed on since.
    let s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    let save = s.tick(ms(700))
    s.typeDoc(doc, 'ab', ms(750))
    s.receive(failed(saveOp(save), conflict({ content: 'a', version: 2, user_id: uid(MEMBER) })), ms(800))
    expect(s.takeNotices()).toEqual([])
    expect(sent(s.tick(ms(1450))), 'what was typed since, on the version it made').toEqual(['save v2 ab'])
    // Someone saved what this person has typed.
    s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    save = s.tick(ms(700))
    s.typeDoc(doc, 'ab', ms(750))
    s.receive(failed(saveOp(save), conflict({ content: 'ab', version: 2, user_id: uid(OWNER) })), ms(800))
    expect(s.takeNotices()).toEqual([])
    expect(s.docEditing(doc)!.state(true)).toEqual({ kind: 'saved', version: 2 })
    // An answer without the version keeps the one the save started from.
    s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    save = s.tick(ms(700))
    s.receive(failed(saveOp(save), conflict({ content: 'theirs' })), ms(800))
    expect(s.takeNotices()).toEqual([
      { type: 'doc-conflict', doc, mine: 'a', theirs: 'theirs', theirsVersion: 1, by: null },
    ])
  })

  it('still counts this person’s save as theirs when its event comes back', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'Mine', ms(0))
    const save = s.tick(ms(700))
    s.receive(done(saveOp(save), 11), ms(800))
    const mine = { ...shown(s).docs[doc]!, content: 'Mine', version: 2, updated_by: uid(MEMBER) }
    s.receive({ type: 'events', events: [docEvent(11, MEMBER, 'doc.content', mine)] }, ms(900))
    expect(s.docEditing(doc)!.state(true)).toEqual({ kind: 'saved', version: 2 })
  })

  it('sends again at once once the connection is back', () => {
    const doc = uid(HANDBOOK)
    // The next key goes out live.
    let s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    s.receive({ type: 'status', conn: 'offline' }, ms(50))
    s.receive({ type: 'status', conn: 'live' }, ms(60))
    expect(sent(s.typeDoc(doc, 'ab', ms(100)))).toEqual(['frame ab'])
    // A save that didn't get through goes again.
    s = live(MEMBER)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    const save = s.tick(ms(700))
    s.receive(failed(saveOp(save), lost()), ms(800))
    s.receive({ type: 'status', conn: 'offline' }, ms(900))
    expect(sent(s.receive({ type: 'status', conn: 'live' }, ms(1000)))).toEqual(['save v1 a'])
  })

  it('lets a page go quietly while the connection isn’t live', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    s.startEditing(doc, T0)
    s.typeDoc(doc, 'a', ms(0))
    const save = s.tick(ms(700))
    s.receive(done(saveOp(save), 11), ms(800))
    s.receive({ type: 'status', conn: 'connecting' }, ms(900))
    // Connecting again: the snapshot comes before the connection is live, and still names this
    // person's lease.
    const snap = docsWorld(MEMBER)
    snap.head_seq = 11
    Object.assign(snap.docs[doc]!, { content: 'a', version: 2 })
    snap.leases[doc] = { doc_id: doc, user_id: uid(MEMBER), until: timeAt(ms(30_000)) }
    s.receive({ type: 'snapshot', snapshot: snap }, ms(1000))
    expect(s.stopEditing(doc, ms(1100)), 'nothing goes until the connection is live').toEqual([])
    expect(s.editor(doc, ms(1100)), 'let go here').toBeNull()
  })

  it('saves a conflict settled for a page no longer in an editor, then lets it go', () => {
    const s = live(MEMBER)
    const doc = uid(HANDBOOK)
    const cmds = s.settleConflict(doc, 'both', 'mine', 'theirs', 1, T0)
    expect(sent(cmds)).toEqual(['save v1 theirs\n\nmine'])
    expect(s.docEditing(doc), 'not in an editor').toBeUndefined()
    s.receive(done(saveOp(cmds), 11), ms(10))
    expect(s.editingAny).toBe(false)
  })
})

describe('page changes', () => {
  it('go where the server expects them', () => {
    const d = uid(HANDBOOK)
    const cases: [Op, string, string, unknown][] = [
      [
        { type: 'CreateDoc', doc: newDoc(9, WEB, PLAN, 'Spec') },
        'POST',
        `/workspaces/${uid(1)}/docs`,
        { id: uid(9), project_id: uid(WEB), parent_id: uid(PLAN), title: 'Spec', content: '' },
      ],
      [{ type: 'RenameDoc', id: d, title: 'Guide' }, 'PATCH', `/docs/${d}`, { title: 'Guide' }],
      [
        { type: 'MoveDoc', id: d, parent_id: null, after: uid(PLAN), before: null },
        'POST',
        `/docs/${d}/move`,
        { parent_id: null, after: uid(PLAN), before: null },
      ],
      [{ type: 'ArchiveDoc', id: d }, 'POST', `/docs/${d}/archive`, undefined],
      [{ type: 'RestoreDoc', id: d }, 'POST', `/docs/${d}/restore`, undefined],
      [
        { type: 'SaveDoc', id: d, base_version: 3, content: 'x' },
        'PUT',
        `/docs/${d}/content`,
        { base_version: 3, content: 'x' },
      ],
      [
        { type: 'RestoreRevision', id: d, revision: uid(7), base_version: 4, content: 'old' },
        'POST',
        `/docs/${d}/revisions/${uid(7)}/restore`,
        { base_version: 4 },
      ],
    ]
    const s = live(OWNER)
    for (const [op, method, path, body] of cases) {
      const cmd = s.begin(op, T0)
      if (typeof cmd === 'string') throw new Error(`${op.type} refused: ${cmd}`)
      expect(requestOf(cmd.change)).toEqual(body === undefined ? { method, path } : { method, path, body })
    }
  })

  it('show at once as the server will make them', () => {
    const s = live(OWNER)
    const at = timeAt(ms(1))
    // Archiving takes the pages under it along, and who held them lets go.
    s.receive(
      {
        type: 'live',
        live: { kind: 'doc.lease', doc_id: uid(ONBOARDING), user_id: uid(MEMBER), until: timeAt(ms(30_000)) },
      },
      T0,
    )
    s.begin({ type: 'ArchiveDoc', id: uid(HANDBOOK) }, ms(1))
    expect([shown(s).docs[uid(HANDBOOK)]!.archived_at, shown(s).docs[uid(ONBOARDING)]!.archived_at]).toEqual([at, at])
    expect(Object.hasOwn(shown(s).leases, uid(ONBOARDING))).toBe(false)
    // Restoring brings back the pages archived with it, not one archived before.
    const snap = docsWorld(OWNER)
    snap.docs[uid(HANDBOOK)]!.archived_at = t0
    snap.docs[uid(ONBOARDING)]!.archived_at = '2026-12-05T08:00:00Z'
    const r = live(OWNER, snap)
    r.begin({ type: 'RestoreDoc', id: uid(HANDBOOK) }, ms(2))
    expect(shown(r).docs[uid(HANDBOOK)]!.archived_at).toBeNull()
    expect(shown(r).docs[uid(ONBOARDING)]!.archived_at).toBe('2026-12-05T08:00:00Z')
    // Restored under a page still archived, it goes to the top of its place, at the end.
    r.begin({ type: 'RestoreDoc', id: uid(ONBOARDING) }, ms(3))
    r.begin({ type: 'ArchiveDoc', id: uid(HANDBOOK) }, ms(4))
    expect(shown(r).docs[uid(ONBOARDING)]!.archived_at, 'archived again with its parent').toBe(timeAt(ms(4)))
    const again = live(OWNER, docsWorld(OWNER))
    again.begin({ type: 'ArchiveDoc', id: uid(ONBOARDING) }, ms(1))
    again.begin({ type: 'ArchiveDoc', id: uid(HANDBOOK) }, ms(2))
    again.begin({ type: 'RestoreDoc', id: uid(ONBOARDING) }, ms(3))
    const onboarding = shown(again).docs[uid(ONBOARDING)]!
    expect([onboarding.parent_id, onboarding.archived_at]).toEqual([null, null])
    // A save counts only from the version it started from, and only when the text changed.
    const v = live(OWNER)
    v.begin({ type: 'SaveDoc', id: uid(PLAN), base_version: 1, content: 'خطة الإطلاق' }, ms(1))
    expect(shown(v).docs[uid(PLAN)]!.version, 'the same text').toBe(1)
    v.begin({ type: 'SaveDoc', id: uid(PLAN), base_version: 1, content: 'Plan\r\n' }, ms(1))
    expect([shown(v).docs[uid(PLAN)]!.content, shown(v).docs[uid(PLAN)]!.version]).toEqual(['Plan\n', 2])
    v.begin({ type: 'SaveDoc', id: uid(PLAN), base_version: 1, content: 'Stale' }, ms(2))
    expect(shown(v).docs[uid(PLAN)]!.content, 'its version is gone').toBe('Plan\n')
    v.begin({ type: 'RestoreRevision', id: uid(PLAN), revision: uid(7), base_version: 2, content: 'Old' }, ms(3))
    const plan = shown(v).docs[uid(PLAN)]!
    expect([plan.content, plan.version, plan.updated_by, plan.updated_at]).toEqual(['Old', 3, uid(OWNER), timeAt(ms(3))])
    // A rename keeps the page's place; a title the server would refuse changes nothing.
    v.begin({ type: 'RenameDoc', id: uid(PLAN), title: '  Launch\nplan v2 ' }, ms(4))
    expect(shown(v).docs[uid(PLAN)]!.title).toBe('Launch plan v2')
  })

  it('move a page among its siblings, after one or before one, or to the end', () => {
    const snap = docsWorld(OWNER)
    for (const [n, position] of [
      [501, 'b'],
      [502, 'c'],
    ] as const) {
      snap.docs[uid(n)] = { ...snap.docs[uid(HANDBOOK)]!, id: uid(n), title: `P${n}`, position }
    }
    const s = live(OWNER, snap)
    const order = () => tree(shown(s), null).filter(([depth]) => depth === 0).map(([, d]) => d.title)
    expect(order()).toEqual(['Handbook', 'P501', 'P502'])
    const move = (after: number | null, before: number | null): Op => ({
      type: 'MoveDoc',
      id: uid(HANDBOOK),
      parent_id: null,
      after: after === null ? null : uid(after),
      before: before === null ? null : uid(before),
    })
    s.begin(move(501, null), T0)
    expect(order()).toEqual(['P501', 'Handbook', 'P502'])
    s.begin(move(null, 501), T0)
    expect(order()).toEqual(['Handbook', 'P501', 'P502'])
    s.begin(move(null, null), T0)
    expect(order(), 'neither: the end').toEqual(['P501', 'P502', 'Handbook'])
    s.begin(move(9999, null), T0)
    expect(order(), 'a neighbour that is gone: the end').toEqual(['P501', 'P502', 'Handbook'])
  })
})

/** The request for `op`, in the workspace the tests name 1. */
function requestOf(op: Op) {
  return request(op, uid(1))
}
