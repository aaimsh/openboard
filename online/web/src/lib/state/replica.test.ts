import { describe, expect, it } from 'vitest'
import type { ChannelKind } from '../types/ChannelKind'
import type { ChannelRecord } from '../types/ChannelRecord'
import type { DocRecord } from '../types/DocRecord'
import type { EventEnvelope } from '../types/EventEnvelope'
import type { EventKind } from '../types/EventKind'
import type { JsonValue } from '../types/serde_json/JsonValue'
import type { MessageRecord } from '../types/MessageRecord'
import type { ReadState } from '../types/ReadState'
import type { Snapshot } from '../types/Snapshot'
import { deepFreeze, event, label, task, TODO, uid, WEB, world, OWNER, t0 } from './fixtures'
import { addChannelBundle, applyEvent, newReadState } from './replica'
import { share } from './snapshot'

const at = '2027-01-15T08:00:00Z'
const ME = uid(1)
const OTHER = uid(2)
const CH = uid(10)

function snapshot(): Snapshot {
  return {
    workspace: { id: uid(99), name: 'Acme', slug: 'acme' },
    head_seq: 0,
    me: ME,
    people: {},
    projects: {},
    project_members: [],
    lanes: {},
    labels: {},
    modules: {},
    tasks: {},
    pins: {},
    invites: {},
    channels: {},
    channel_members: [],
    reads: {},
    docs: {},
    leases: {},
  }
}

/** The workspace's event log, from `seq` on. */
function log(seq: number) {
  return (kind: EventKind, data: unknown): EventEnvelope => ({
    seq: ++seq,
    at,
    actor: null,
    scope: 'channel',
    scope_id: CH,
    kind,
    data: structuredClone(data) as JsonValue,
  })
}

function message(seq: number, author: string, mentions: string[]): MessageRecord {
  return {
    id: uid(1000 + seq),
    channel_id: CH,
    seq,
    author_id: author,
    body: 'hello',
    mentions,
    created_at: at,
    edited_at: null,
    deleted_at: null,
  }
}

function channel(kind: ChannelKind): ChannelRecord {
  return { id: CH, kind, name: 'general', topic: '', project_id: null, created_by: OTHER, created_at: at }
}

function read(more: Partial<ReadState>): ReadState {
  return { ...newReadState(CH), ...more }
}

describe('the replica', () => {
  it('counts messages by others after the read mark as unread, and mentions apart', () => {
    const snap = snapshot()
    const ev = log(0)
    const created = ev('channel.created', { channel: channel('public'), members: [] })
    expect(applyEvent(snap, created)).toEqual({ type: 'done' })
    for (const [seq, mentions] of [
      [1, []],
      [2, [ME]],
      [3, [OTHER]],
    ] as const) {
      applyEvent(snap, ev('message.created', message(seq, OTHER, [...mentions])))
    }
    expect([snap.reads[CH]!.unread, snap.reads[CH]!.mentions]).toEqual([3, [2]])

    // An edit takes the mention away, another adds one.
    applyEvent(snap, ev('message.updated', { ...message(2, OTHER, []), edited_at: at }))
    applyEvent(snap, ev('message.updated', message(3, OTHER, [ME])))
    expect(snap.reads[CH]!.mentions).toEqual([3])

    // A deleted unread message stops counting.
    applyEvent(snap, ev('message.deleted', { ...message(3, OTHER, []), deleted_at: at }))
    expect([snap.reads[CH]!.unread, snap.reads[CH]!.mentions.length]).toEqual([2, 0])

    // Reading moves the mark; the server's counts come with it.
    applyEvent(snap, ev('channel.read', read({ last_read_seq: 3, newest_seq: 3 })))
    expect(snap.reads[CH]!.unread).toBe(0)
    // An edit of a read message changes nothing.
    applyEvent(snap, ev('message.updated', message(1, OTHER, [ME])))
    expect(snap.reads[CH]!.mentions).toEqual([])
  })

  it('reads the channel up to one’s own message when posting', () => {
    const snap = snapshot()
    const ev = log(0)
    applyEvent(snap, ev('channel.created', { channel: channel('public'), members: [] }))
    applyEvent(snap, ev('message.created', message(1, OTHER, [ME])))
    applyEvent(snap, ev('message.created', message(2, ME, [])))
    const r = snap.reads[CH]!
    expect([r.last_read_seq, r.unread, r.mentions.length]).toEqual([2, 0, 0])
    // One's own messages never count.
    applyEvent(snap, ev('message.deleted', { ...message(2, ME, []), deleted_at: at }))
    expect(snap.reads[CH]!.unread).toBe(0)
  })

  it('counts nothing for a created event rewritten after its deletion, nor for the deletion', () => {
    // The server rewrites a message's earlier events when it is deleted, so a client that
    // catches up gets "created" already deleted, then "deleted".
    const snap = snapshot()
    const ev = log(0)
    applyEvent(snap, ev('channel.created', { channel: channel('public'), members: [] }))
    const gone = { ...message(1, OTHER, []), body: '', deleted_at: at }
    for (const e of [
      ev('message.created', gone),
      ev('message.created', message(2, OTHER, [ME])),
      ev('message.deleted', gone),
    ]) {
      applyEvent(snap, e)
    }
    expect(snap.reads[CH], 'what the server counts: one unread, the deleted one apart').toEqual(
      read({ newest_seq: 2, unread: 1, mentions: [2], deleted: [1] }),
    )
  })

  it('does not count again what a later bundle counted already', () => {
    // The person is let in at event 1; their bundle is fetched after events 2..=6, so it counts
    // them; then events 2..=6 arrive (again) and must change nothing.
    let ev = log(1)
    const deleted = { ...message(3, OTHER, [ME]), deleted_at: at }
    const events = [
      ev('message.created', message(1, OTHER, [ME])),
      ev('message.created', message(2, OTHER, [])),
      ev('message.created', message(3, OTHER, [ME])),
      ev('message.deleted', deleted),
      ev('message.updated', message(2, OTHER, [ME])),
    ]
    const bundled = read({ newest_seq: 3, unread: 2, mentions: [1, 2], deleted: [3] })
    let snap = snapshot()
    addChannelBundle(snap, { head_seq: 6, channel: channel('private'), members: [], read: structuredClone(bundled) })
    for (const e of events) applyEvent(snap, e)
    expect(snap.reads[CH]).toEqual(bundled)

    // A read mark that comes again puts back what it said then; what followed it comes again too.
    snap = snapshot()
    addChannelBundle(snap, { head_seq: 6, channel: channel('private'), members: [], read: structuredClone(bundled) })
    ev = log(2)
    for (const e of [
      ev('channel.read', read({ last_read_seq: 1, newest_seq: 1 })),
      ev('message.created', message(2, OTHER, [])),
      ev('message.created', message(3, OTHER, [ME])),
      ev('message.deleted', deleted),
      ev('message.updated', message(2, OTHER, [ME])),
    ]) {
      applyEvent(snap, e)
    }
    expect(snap.reads[CH]).toEqual(read({ last_read_seq: 1, newest_seq: 3, unread: 1, mentions: [2], deleted: [3] }))

    // Events for a channel this replica doesn't have yet change nothing.
    snap = snapshot()
    for (const e of events) expect(applyEvent(snap, e)).toEqual({ type: 'ignored' })
    expect(snap.reads).toEqual({})
    expect(snap.channels).toEqual({})
  })

  it('removes a channel one is let out of, and a project’s channel goes with the project', () => {
    const snap = snapshot()
    const ev = log(0)
    applyEvent(snap, ev('channel.created', { channel: channel('private'), members: [ME, OTHER] }))
    expect(snap.channel_members.length).toBe(2)
    const revoked = ev('access.channel_revoked', { user_id: OTHER, channel_id: CH })
    expect(applyEvent(snap, revoked)).toEqual({ type: 'ignored' })
    applyEvent(snap, ev('access.channel_revoked', { user_id: ME, channel_id: CH }))
    expect([snap.channels, snap.channel_members, snap.reads]).toEqual([{}, [], {}])
    expect(applyEvent(snap, ev('access.channel_granted', { user_id: ME, channel_id: CH }))).toEqual({
      type: 'needs-channel',
      channel: CH,
    })

    const project = uid(50)
    applyEvent(snap, ev('channel.created', { channel: { ...channel('project'), project_id: project }, members: [] }))
    applyEvent(snap, ev('access.project_revoked', { user_id: ME, project_id: project }))
    expect([snap.channels, snap.reads]).toEqual([{}, {}])
  })

  it('follows page events, and pages go with their project', () => {
    const snap = snapshot()
    const ev = log(0)
    const project = uid(50)
    const page = (id: number, projectId: string | null): DocRecord => ({
      id: uid(id),
      project_id: projectId,
      parent_id: null,
      title: 'Release checklist',
      content: '# Release',
      version: 1,
      position: 'a',
      archived_at: null,
      created_by: OTHER,
      created_at: at,
      updated_by: OTHER,
      updated_at: at,
    })
    const ours = page(60, null)
    const theirs = page(61, project)
    expect(applyEvent(snap, ev('doc.created', ours))).toEqual({ type: 'done' })
    applyEvent(snap, ev('doc.created', theirs))
    const saved = { ...theirs, content: '# Release\n\n- [ ] Bump', version: 2 }
    applyEvent(snap, ev('doc.content', saved))
    expect(snap.docs[theirs.id]).toEqual(saved)
    applyEvent(snap, ev('doc.updated', { ...saved, title: 'Checklist' }))
    expect(snap.docs[theirs.id]!.title).toBe('Checklist')
    snap.leases[ours.id] = { doc_id: ours.id, user_id: OTHER, until: at }
    applyEvent(snap, ev('doc.deleted', { id: ours.id }))
    expect(ours.id in snap.docs || Object.keys(snap.leases).length > 0, 'gone, with its lease').toBe(false)
    // Losing the project takes its pages.
    snap.leases[theirs.id] = { doc_id: theirs.id, user_id: OTHER, until: at }
    applyEvent(snap, ev('access.project_revoked', { user_id: ME, project_id: project }))
    expect([snap.docs, snap.leases]).toEqual([{}, {}])
  })

  it('ignores events it has already and moves its seq past every new one', () => {
    const snap = world(OWNER)
    expect(applyEvent(snap, event(10, OWNER, 'task.deleted', { id: uid(11) }))).toEqual({ type: 'ignored' })
    expect(uid(11) in snap.tasks).toBe(true)
    expect(applyEvent(snap, event(11, OWNER, 'something.new', {}))).toEqual({ type: 'ignored' })
    expect(snap.head_seq).toBe(11)
    const broken = event(12, OWNER, 'task.updated', { id: 'not a task' })
    expect(applyEvent(snap, broken)).toMatchObject({ type: 'malformed' })
    expect(snap.head_seq).toBe(12)
    expect(applyEvent(snap, event(13, OWNER, 'import.done', {}))).toEqual({ type: 'needs-resync' })
  })

  it('asks for a reload when this person’s own role changes', () => {
    const snap = world(OWNER)
    const me = { ...snap.people[uid(OWNER)]! }
    const renamed = event(11, OWNER, 'member.updated', { user_id: me.id, person: { ...me, name: 'Maya' } })
    expect(applyEvent(snap, renamed)).toEqual({ type: 'done' })
    expect(
      applyEvent(snap, event(12, OWNER, 'member.updated', { user_id: me.id, person: { ...me, role: 'admin' } })),
    ).toEqual({ type: 'needs-resync' })
    expect(applyEvent(snap, event(13, OWNER, 'access.people_changed', { user_id: me.id }))).toEqual({
      type: 'needs-resync',
    })
    expect(applyEvent(snap, event(14, OWNER, 'access.people_changed', { user_id: uid(2) }))).toEqual({
      type: 'ignored',
    })
  })

  it('takes a deleted label off work items and a deleted module off them and their pins', () => {
    const snap = world(OWNER)
    snap.labels[uid(300)] = label(300, WEB, 'Bug', 'a')
    snap.tasks[uid(11)] = { ...snap.tasks[uid(11)]!, label_ids: [uid(300)], module_id: uid(600) }
    snap.modules[uid(600)] = { id: uid(600), project_id: uid(WEB), name: 'Launch', description: '', position: 'a' }
    snap.pins[uid(900)] = { id: uid(900), project_id: uid(WEB), kind: 'module', item_id: uid(600), position: 'a' }
    applyEvent(snap, event(11, OWNER, 'label.deleted', { id: uid(300) }))
    applyEvent(snap, event(12, OWNER, 'module.deleted', { id: uid(600) }))
    expect(snap.tasks[uid(11)]).toMatchObject({ label_ids: [], module_id: null })
    expect(snap.pins).toEqual({})
  })

  it('never writes to a snapshot it shares: it copies what it changes', () => {
    const replica = world(OWNER)
    share(replica)
    const shown = deepFreeze({ ...replica })
    const before = structuredClone(shown)
    const footer = { ...task(12, TODO, 2, 'Footer v2', 'b'), updated_at: t0 }
    for (const e of [
      event(11, OWNER, 'task.updated', footer),
      event(12, OWNER, 'task.deleted', { id: uid(11) }),
      event(13, OWNER, 'project.member_set', { project_id: uid(WEB), user_id: uid(2), role: 'viewer' }),
      event(14, OWNER, 'project.deleted', { id: uid(200) }),
      event(15, OWNER, 'workspace.updated', { id: uid(9), name: 'الفريق', slug: 'acme' }),
    ]) {
      expect(applyEvent(replica, e)).toEqual({ type: 'done' })
    }
    expect(shown).toEqual(before)
    expect(replica.tasks[uid(12)]!.title).toBe('Footer v2')
    expect(uid(11) in replica.tasks).toBe(false)
    expect(replica.workspace.name).toBe('الفريق')
    expect(replica.tasks[uid(13)], 'what didn’t change is the same record').toBe(shown.tasks[uid(13)])
  })
})
