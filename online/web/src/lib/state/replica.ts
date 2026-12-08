// Applying the server's events to a snapshot (ob_shared::replica): `snapshot + later events ==
// later snapshot`. It writes only through `own` and replaces records instead of changing them,
// so a snapshot that shares its tables with one on screen leaves that one as it was.
import type { ChannelBundle } from '../types/ChannelBundle'
import type { ChannelMemberRecord } from '../types/ChannelMemberRecord'
import type { EventEnvelope } from '../types/EventEnvelope'
import type { EventKind } from '../types/EventKind'
import type { MessageRecord } from '../types/MessageRecord'
import type { ProjectBundle } from '../types/ProjectBundle'
import type { ProjectMemberRecord } from '../types/ProjectMemberRecord'
import type { ReadState } from '../types/ReadState'
import type { Snapshot } from '../types/Snapshot'
import { PROJECT_ROLES } from './model'
import { own } from './snapshot'
import { compareAscii } from './text'

export type Applied =
  | { type: 'done' }
  /** Already applied, or not this build's business. */
  | { type: 'ignored' }
  /** Access to a project was granted: fetch its bundle. */
  | { type: 'needs-project'; project: string }
  /** This person was let into a private channel or a direct message: fetch its bundle. */
  | { type: 'needs-channel'; channel: string }
  /** Too much changed at once (an import), or what this person may see changed in a way events
   * don't carry (their own role, the people they may see): reload the snapshot. */
  | { type: 'needs-resync' }
  /** The data did not have the expected shape: reload the snapshot. */
  | { type: 'malformed'; reason: string }

const DONE: Applied = { type: 'done' }
const IGNORED: Applied = { type: 'ignored' }

export function newReadState(channelId: string): ReadState {
  return { channel_id: channelId, last_read_seq: 0, newest_seq: 0, unread: 0, mentions: [], deleted: [] }
}

export function applyEvent(snap: Snapshot, ev: EventEnvelope): Applied {
  if (ev.seq <= snap.head_seq) return IGNORED
  let result: Applied
  try {
    result = applyKind(snap, ev)
  } catch (e) {
    if (!(e instanceof Malformed)) throw e
    result = { type: 'malformed', reason: `${ev.kind}: ${e.message}` }
  }
  snap.head_seq = ev.seq
  return result
}

class Malformed extends Error {}

type Json = Record<string, unknown>

/** The event's data, when it is an object whose `strings` are strings and `lists` are lists:
 * the fields this code reads. (The Rust replica parses the whole record.) */
function data<T>(ev: EventEnvelope, strings: readonly string[], lists: readonly string[] = []): T {
  const d = ev.data
  if (d === null || typeof d !== 'object' || Array.isArray(d)) throw new Malformed('not an object')
  for (const key of strings) if (typeof (d as Json)[key] !== 'string') throw new Malformed(`no ${key}`)
  for (const key of lists) if (!Array.isArray((d as Json)[key])) throw new Malformed(`no ${key} list`)
  return d as T
}

const RECORD = ['id']
const IN_PROJECT = ['id', 'project_id']
const ACCESS = ['user_id', 'project_id']
const CHANNEL_ACCESS = ['user_id', 'channel_id']
const CHANNEL_MEMBER = ['channel_id', 'user_id']
const MESSAGE = ['id', 'channel_id', 'author_id']

function message(ev: EventEnvelope): MessageRecord {
  const m = data<MessageRecord>(ev, MESSAGE, ['mentions'])
  if (typeof m.seq !== 'number') throw new Malformed('no seq')
  return m
}

/** Rust's order of member rows: by project, then person, then role as declared. */
/** `m` in place of the person's row in the project's member list, if they had one. */
export function setProjectMember(snap: Snapshot, m: ProjectMemberRecord): void {
  snap.project_members = snap.project_members
    .filter((x) => !(x.project_id === m.project_id && x.user_id === m.user_id))
    .concat(m)
    .sort(compareProjectMembers)
}

function compareProjectMembers(a: ProjectMemberRecord, b: ProjectMemberRecord): number {
  return (
    compareAscii(a.project_id, b.project_id) ||
    compareAscii(a.user_id, b.user_id) ||
    PROJECT_ROLES.indexOf(a.role) - PROJECT_ROLES.indexOf(b.role)
  )
}

function compareChannelMembers(a: ChannelMemberRecord, b: ChannelMemberRecord): number {
  return compareAscii(a.channel_id, b.channel_id) || compareAscii(a.user_id, b.user_id)
}

function removeFrom<T extends { id: string }>(table: Record<string, T>, keep: (record: T) => boolean): void {
  for (const id in table) if (!keep(table[id]!)) delete table[id]
}

function applyKind(snap: Snapshot, ev: EventEnvelope): Applied {
  switch (ev.kind as EventKind) {
    case 'workspace.updated':
      snap.workspace = data(ev, ['id', 'name', 'slug'])
      return DONE
    case 'member.joined':
    case 'member.updated': {
      const m = data<{ user_id: string; person: Snapshot['people'][string] }>(ev, ['user_id'])
      if (m.person === null || typeof m.person !== 'object' || typeof m.person.role !== 'string') {
        throw new Malformed('no person')
      }
      // A new role of one's own changes what one may see everywhere (people, invites).
      const before = snap.people[m.user_id]
      const myRoleChanged = m.user_id === snap.me && before !== undefined && before.role !== m.person.role
      own(snap, 'people')[m.user_id] = m.person
      return myRoleChanged ? { type: 'needs-resync' } : DONE
    }
    case 'access.people_changed': {
      const a = data<{ user_id: string }>(ev, ['user_id'])
      return a.user_id === snap.me ? { type: 'needs-resync' } : IGNORED
    }
    case 'invite.created':
    case 'invite.updated': {
      const i = data<Snapshot['invites'][string]>(ev, RECORD, ['projects'])
      own(snap, 'invites')[i.id] = i
      return DONE
    }
    case 'access.project_granted': {
      const a = data<{ user_id: string; project_id: string }>(ev, ACCESS)
      return a.user_id === snap.me ? { type: 'needs-project', project: a.project_id } : IGNORED
    }
    case 'access.project_revoked': {
      const a = data<{ user_id: string; project_id: string }>(ev, ACCESS)
      if (a.user_id === snap.me) removeProject(snap, a.project_id)
      return DONE
    }
    case 'project.created':
    case 'project.updated': {
      const p = data<Snapshot['projects'][string]>(ev, ['id', 'key', 'name', 'position'])
      own(snap, 'projects')[p.id] = p
      return DONE
    }
    case 'project.deleted':
      removeProject(snap, data<{ id: string }>(ev, RECORD).id)
      return DONE
    case 'project.member_set':
      setProjectMember(snap, data<ProjectMemberRecord>(ev, ['project_id', 'user_id', 'role']))
      return DONE
    case 'project.member_removed': {
      const m = data<{ user_id: string; project_id: string }>(ev, ACCESS)
      snap.project_members = snap.project_members.filter(
        (x) => !(x.project_id === m.project_id && x.user_id === m.user_id),
      )
      return DONE
    }
    case 'lane.created':
    case 'lane.updated': {
      const l = data<Snapshot['lanes'][string]>(ev, IN_PROJECT)
      own(snap, 'lanes')[l.id] = l
      return DONE
    }
    case 'lane.deleted':
      delete own(snap, 'lanes')[data<{ id: string }>(ev, RECORD).id]
      return DONE
    case 'label.created':
    case 'label.updated': {
      const l = data<Snapshot['labels'][string]>(ev, IN_PROJECT)
      own(snap, 'labels')[l.id] = l
      return DONE
    }
    case 'label.deleted':
      deleteLabel(snap, data<{ id: string }>(ev, RECORD).id)
      return DONE
    case 'module.created':
    case 'module.updated': {
      const m = data<Snapshot['modules'][string]>(ev, IN_PROJECT)
      own(snap, 'modules')[m.id] = m
      return DONE
    }
    case 'module.deleted':
      deleteModule(snap, data<{ id: string }>(ev, RECORD).id)
      return DONE
    case 'task.created':
    case 'task.updated': {
      const t = data<Snapshot['tasks'][string]>(ev, ['id', 'project_id', 'lane_id', 'position'], ['label_ids'])
      own(snap, 'tasks')[t.id] = t
      return DONE
    }
    case 'task.deleted':
      deleteTask(snap, data<{ id: string }>(ev, RECORD).id)
      return DONE
    case 'pin.created': {
      const p = data<Snapshot['pins'][string]>(ev, ['id', 'project_id', 'item_id', 'position'])
      own(snap, 'pins')[p.id] = p
      return DONE
    }
    case 'pin.deleted':
      delete own(snap, 'pins')[data<{ id: string }>(ev, RECORD).id]
      return DONE
    case 'import.done':
      return { type: 'needs-resync' }
    case 'channel.created': {
      const c = data<{ channel: Snapshot['channels'][string]; members: string[] }>(ev, [], ['members'])
      if (c.channel === null || typeof c.channel !== 'object' || typeof c.channel.id !== 'string') {
        throw new Malformed('no channel')
      }
      const id = c.channel.id
      snap.channel_members = snap.channel_members
        .filter((m) => m.channel_id !== id)
        .concat(c.members.map((user_id) => ({ channel_id: id, user_id })))
        .sort(compareChannelMembers)
      if (!(id in snap.reads)) own(snap, 'reads')[id] = newReadState(id)
      own(snap, 'channels')[id] = c.channel
      return DONE
    }
    // Events about a channel this replica doesn't have yet are covered by its bundle, which is
    // on its way (or access went again).
    case 'channel.updated': {
      const c = data<Snapshot['channels'][string]>(ev, RECORD)
      if (!(c.id in snap.channels)) return IGNORED
      own(snap, 'channels')[c.id] = c
      return DONE
    }
    case 'channel.member_added': {
      const m = data<ChannelMemberRecord>(ev, CHANNEL_MEMBER)
      if (!(m.channel_id in snap.channels)) return IGNORED
      if (!snap.channel_members.some((x) => x.channel_id === m.channel_id && x.user_id === m.user_id)) {
        snap.channel_members = snap.channel_members.concat(m).sort(compareChannelMembers)
      }
      return DONE
    }
    case 'channel.member_removed': {
      const m = data<ChannelMemberRecord>(ev, CHANNEL_MEMBER)
      snap.channel_members = snap.channel_members.filter(
        (x) => !(x.channel_id === m.channel_id && x.user_id === m.user_id),
      )
      return DONE
    }
    case 'access.channel_granted': {
      const a = data<{ user_id: string; channel_id: string }>(ev, CHANNEL_ACCESS)
      return a.user_id === snap.me ? { type: 'needs-channel', channel: a.channel_id } : IGNORED
    }
    case 'access.channel_revoked': {
      const a = data<{ user_id: string; channel_id: string }>(ev, CHANNEL_ACCESS)
      if (a.user_id !== snap.me) return IGNORED
      removeChannel(snap, a.channel_id)
      return DONE
    }
    case 'message.created': {
      const m = message(ev)
      const read = snap.reads[m.channel_id]
      if (read === undefined) return IGNORED
      // Counted already, by a bundle fetched after it.
      if (m.seq <= read.newest_seq) return IGNORED
      let next: ReadState = { ...read, newest_seq: m.seq }
      if (m.author_id === snap.me) {
        // Posting reads the channel up to one's own message, the newest (the server does the
        // same).
        next = { ...next, last_read_seq: m.seq, unread: 0, mentions: [], deleted: [] }
      } else if (m.seq > read.last_read_seq) {
        if (m.deleted_at == null) {
          next.unread = read.unread + 1
          if (m.mentions.includes(snap.me)) next.mentions = [...read.mentions, m.seq]
        } else {
          // Deleted since: the server rewrote this event. It is not counted, and its deletion,
          // which follows, is not taken off.
          next.deleted = [...read.deleted, m.seq].sort((a, b) => a - b)
        }
      }
      own(snap, 'reads')[m.channel_id] = next
      return DONE
    }
    case 'message.updated': {
      const m = message(ev)
      const read = snap.reads[m.channel_id]
      if (read === undefined) return IGNORED
      if (counted(read, m, snap.me)) {
        // An edit can add or take away a mention of this person.
        const mentionsMe = m.mentions.includes(snap.me)
        const listed = read.mentions.includes(m.seq)
        if (mentionsMe && !listed) {
          own(snap, 'reads')[m.channel_id] = { ...read, mentions: [...read.mentions, m.seq].sort((a, b) => a - b) }
        } else if (!mentionsMe && listed) {
          own(snap, 'reads')[m.channel_id] = { ...read, mentions: read.mentions.filter((s) => s !== m.seq) }
        }
      }
      return DONE
    }
    case 'message.deleted': {
      const m = message(ev)
      const read = snap.reads[m.channel_id]
      if (read === undefined) return IGNORED
      if (counted(read, m, snap.me)) {
        own(snap, 'reads')[m.channel_id] = {
          ...read,
          unread: Math.max(read.unread - 1, 0),
          mentions: read.mentions.filter((s) => s !== m.seq),
          deleted: [...read.deleted, m.seq].sort((a, b) => a - b),
        }
      }
      return DONE
    }
    case 'channel.read': {
      const r = data<ReadState>(ev, ['channel_id'], ['mentions', 'deleted'])
      if (!(r.channel_id in snap.channels)) return IGNORED
      own(snap, 'reads')[r.channel_id] = r
      return DONE
    }
    case 'doc.created':
    case 'doc.updated':
    case 'doc.content': {
      const d = data<Snapshot['docs'][string]>(ev, RECORD)
      own(snap, 'docs')[d.id] = d
      return DONE
    }
    case 'doc.deleted': {
      const id = data<{ id: string }>(ev, RECORD).id
      delete own(snap, 'docs')[id]
      if (id in snap.leases) delete own(snap, 'leases')[id]
      return DONE
    }
    default:
      return IGNORED
  }
}

/** Counted as unread until now: by someone else, after the read mark, known, and not deleted
 * already. (A deleted message's event carries its deletion; it counted until then.) */
function counted(read: ReadState, m: MessageRecord, me: string): boolean {
  return m.author_id !== me && m.seq > read.last_read_seq && m.seq <= read.newest_seq && !read.deleted.includes(m.seq)
}

export function deleteTask(snap: Snapshot, id: string): void {
  delete own(snap, 'tasks')[id]
  if (Object.values(snap.pins).some((p) => p.item_id === id)) removeFrom(own(snap, 'pins'), (p) => p.item_id !== id)
}

export function deleteLabel(snap: Snapshot, id: string): void {
  delete own(snap, 'labels')[id]
  for (const t of Object.values(snap.tasks)) {
    if (t.label_ids.includes(id)) own(snap, 'tasks')[t.id] = { ...t, label_ids: t.label_ids.filter((l) => l !== id) }
  }
}

export function deleteModule(snap: Snapshot, id: string): void {
  delete own(snap, 'modules')[id]
  if (Object.values(snap.pins).some((p) => p.item_id === id)) removeFrom(own(snap, 'pins'), (p) => p.item_id !== id)
  for (const t of Object.values(snap.tasks)) {
    if (t.module_id === id) own(snap, 'tasks')[t.id] = { ...t, module_id: null }
  }
}

function removeChannel(snap: Snapshot, id: string): void {
  if (id in snap.channels) delete own(snap, 'channels')[id]
  snap.channel_members = snap.channel_members.filter((m) => m.channel_id !== id)
  if (id in snap.reads) delete own(snap, 'reads')[id]
}

/** Takes a project away with everything in it: lanes, labels, modules, work items, pins, its
 * channel and its pages. */
export function removeProject(snap: Snapshot, id: string): void {
  const inIt = (x: { project_id: string | null }) => x.project_id === id
  const sweep = (table: 'lanes' | 'labels' | 'modules' | 'tasks' | 'pins') => {
    if (Object.values(snap[table]).some(inIt)) {
      removeFrom<{ id: string; project_id: string }>(own(snap, table), (x) => !inIt(x))
    }
  }
  if (id in snap.projects) delete own(snap, 'projects')[id]
  snap.project_members = snap.project_members.filter((m) => m.project_id !== id)
  for (const table of ['lanes', 'labels', 'modules', 'tasks', 'pins'] as const) sweep(table)
  for (const invite of Object.values(snap.invites)) {
    if (invite.projects.some((p) => p.project_id === id)) {
      own(snap, 'invites')[invite.id] = { ...invite, projects: invite.projects.filter((p) => p.project_id !== id) }
    }
  }
  for (const channel of Object.values(snap.channels)) if (channel.project_id === id) removeChannel(snap, channel.id)
  for (const doc of Object.values(snap.docs)) {
    if (doc.project_id === id) {
      delete own(snap, 'docs')[doc.id]
      if (doc.id in snap.leases) delete own(snap, 'leases')[doc.id]
    }
  }
}

/** Adds a project bundle fetched after access was granted. */
export function addBundle(snap: Snapshot, bundle: ProjectBundle): void {
  const id = bundle.project.id
  removeProject(snap, id)
  own(snap, 'projects')[id] = bundle.project
  snap.project_members = snap.project_members.concat(bundle.project_members).sort(compareProjectMembers)
  const put = <T extends { id: string }>(table: Record<string, T>, records: readonly T[]) => {
    for (const r of records) table[r.id] = r
  }
  put(own(snap, 'lanes'), bundle.lanes)
  put(own(snap, 'labels'), bundle.labels)
  put(own(snap, 'modules'), bundle.modules)
  put(own(snap, 'tasks'), bundle.tasks)
  if (bundle.channel !== null) {
    own(snap, 'reads')[bundle.channel.id] = bundle.read ?? newReadState(bundle.channel.id)
    own(snap, 'channels')[bundle.channel.id] = bundle.channel
  }
  put(own(snap, 'docs'), bundle.docs)
  const leases = own(snap, 'leases')
  for (const l of bundle.leases) leases[l.doc_id] = l
}

/** Adds a private channel or direct message fetched after this person was let in. */
export function addChannelBundle(snap: Snapshot, bundle: ChannelBundle): void {
  const id = bundle.channel.id
  removeChannel(snap, id)
  own(snap, 'channels')[id] = bundle.channel
  snap.channel_members = snap.channel_members.concat(bundle.members).sort(compareChannelMembers)
  own(snap, 'reads')[id] = bundle.read
}
