// Chat in the client (ob-client's chat_tests.rs): the sidebar's channels, who may do what in them,
// messages a page at a time kept current by events, changes shown at once, unread counts, who is
// online and typing, and what @ offers. Then what the web adds: the requests, reading live frames
// and messages, and rows that keep their identity.
import { describe, expect, it } from 'vitest'
import { ApiError } from '../api'
import type { EventEnvelope } from '../types/EventEnvelope'
import type { JsonValue } from '../types/serde_json/JsonValue'
import type { MessageRecord } from '../types/MessageRecord'
import type { Snapshot } from '../types/Snapshot'
import spec from '../../../tests/spec/chat.json'
import {
  MESSAGE_PAGE,
  SUGGEST_TASKS,
  TYPING_EVERY,
  TYPING_SHOWS,
  Thread,
  canAddMembers,
  canEditChannel,
  canMakeChannels,
  canPostIn,
  canRemoveMember,
  channelAddable,
  channelById,
  channelMembers,
  channelPlace,
  channelTitle,
  dmCandidates,
  dmWith,
  firstNew,
  insertion,
  kindText,
  liveFrame,
  mentionPeople,
  mentionedInNotes,
  messageRecord,
  notePeople,
  parseLive,
  readers,
  sidebar,
  suggestions,
  taskByRef,
  typingLine,
  unread,
} from './chat'
import { namedPerson, personMention } from './chat-rules'
import {
  chatEvent,
  chatWorld,
  DM_OWNER_MEMBER,
  DONE,
  GENERAL,
  GUEST,
  LEADS,
  MEMBER,
  message,
  OWNER,
  SECRET,
  T0,
  t0,
  uid,
  VIEWER,
  WEB,
  WEB_CHANNEL,
} from './fixtures'
import { request, type NewChannel, type Op } from './ops'
import { taskRef } from './query'
import { newReadState } from './replica'
import { Store, type LiveCmd, type PerformCmd, type Update } from './store'
import { isolated } from './text'

function live(me: number, snap: Snapshot = chatWorld(me)): Store {
  const s = new Store()
  s.receive({ type: 'snapshot', snapshot: snap }, T0)
  s.receive({ type: 'status', conn: 'live' }, T0)
  return s
}

/** The command a change is sent with; the test fails if it was refused. */
function begun(s: Store, op: Op, now = T0): PerformCmd {
  const cmd = s.begin(op, now)
  if (typeof cmd === 'string') throw new Error(`refused: ${cmd}`)
  return cmd
}

function range(from: number, to: number): number[] {
  return Array.from({ length: to - from + 1 }, (_, i) => from + i)
}

/** Messages `from` to `to` of a channel, by the owner and the member in turn. */
function page(channel: number, from: number, to: number): MessageRecord[] {
  return range(from, to).map((n) => message(channel, n, n % 2 === 0 ? OWNER : MEMBER, `message ${n}`))
}

function seqs(s: Store, channel: number): number[] {
  const messages = s.messages(uid(channel))
  if (messages === null) throw new Error('not loaded')
  return messages.map((m) => m.record.seq)
}

/** Opens a channel and answers its newest page, as the session would. */
function open(s: Store, channel: number, newest: MessageRecord[]): void {
  expect(s.loadMessages(uid(channel))).toEqual({ type: 'fetch-messages', channel: uid(channel), before: null })
  s.receive({ type: 'messages', channel: uid(channel), before: null, result: newest }, T0)
}

function envelope(seq: number, kind: string, m: MessageRecord): EventEnvelope {
  return {
    seq,
    at: t0,
    actor: m.author_id,
    scope: 'channel',
    scope_id: m.channel_id,
    kind,
    data: structuredClone(m) as JsonValue,
  }
}

function ev(seq: number, kind: string, m: MessageRecord): Update {
  return { type: 'events', events: [envelope(seq, kind, m)] }
}

function hoursAfter(hours: number): string {
  return new Date(T0 + hours * 3_600_000).toISOString()
}

function refused(status: number): ApiError {
  return new ApiError(status, 'not_found', 'Not found.')
}

function lost(): ApiError {
  return new ApiError(0, 'offline', "Can't reach the server. Check the connection and try again.")
}

function archivedWeb(me: number): Snapshot {
  const snap = chatWorld(me)
  snap.projects[uid(WEB)] = { ...snap.projects[uid(WEB)]!, archived_at: t0 }
  return snap
}

describe('chat in the client', () => {
  it('lists made channels, then project channels, and direct messages apart', () => {
    const snap = chatWorld(OWNER)
    const [named, dms] = sidebar(snap)
    expect(named.map((c) => channelTitle(snap, c))).toEqual(['general', 'leads', 'web'])
    expect(
      dms.map((c) => channelTitle(snap, c)),
      'a direct message is called after the other person',
    ).toEqual(['Omar Member'])
    expect([...named, ...dms].map((c) => channelPlace(snap, c)), 'in a line of text').toEqual([
      '#general',
      '#leads',
      '#web',
      'Omar Member',
    ])

    const guest = chatWorld(GUEST)
    const [guestNamed, guestDms] = sidebar(guest)
    expect(
      guestNamed.map((c) => c.name),
      'only their project’s channel',
    ).toEqual(['web'])
    expect(guestDms).toEqual([])
    expect(canMakeChannels(guest)).toBe(false)
    expect(canMakeChannels(chatWorld(MEMBER))).toBe(true)
  })

  it('puts project channels in project order, archived projects last', () => {
    const snap = chatWorld(OWNER)
    const secret = { ...snap.channels[uid(WEB_CHANNEL)]!, id: uid(304), name: 'sec', project_id: uid(SECRET) }
    snap.channels[secret.id] = secret
    snap.reads[secret.id] = newReadState(secret.id)
    expect(sidebar(snap)[0].map((c) => c.name)).toEqual(['general', 'leads', 'web', 'sec'])
    snap.projects[uid(WEB)] = { ...snap.projects[uid(WEB)]!, archived_at: t0 }
    expect(sidebar(snap)[0].map((c) => c.name)).toEqual(['general', 'leads', 'sec', 'web'])
    // Made channels in the order they were made, whatever their names.
    snap.channels[uid(GENERAL)] = { ...snap.channels[uid(GENERAL)]!, created_at: hoursAfter(1) }
    expect(sidebar(snap)[0].map((c) => c.name)).toEqual(['leads', 'general', 'sec', 'web'])
  })

  it('says what kind of channel it is', () => {
    const snap = chatWorld(OWNER)
    const kind = (n: number) => kindText(snap, snap.channels[uid(n)]!)
    expect(kind(GENERAL)).toBe('Public: every member (not guests) can read and join')
    expect(kind(LEADS)).toBe('Private: members only')
    expect(kind(WEB_CHANNEL)).toBe('Project channel: follows access to Website')
    expect(kind(DM_OWNER_MEMBER)).toBe('Direct message')
    // An id from the address that names nothing (not even what every object has).
    expect(channelById(snap, 'constructor')).toBeUndefined()
    expect(canPostIn(snap, 'toString')).toBe(false)
  })

  it('knows who can post, edit the channel and change its people', () => {
    const owner = chatWorld(OWNER)
    const member = chatWorld(MEMBER)
    const [general, leads, web, dm] = [uid(GENERAL), uid(LEADS), uid(WEB_CHANNEL), uid(DM_OWNER_MEMBER)]
    expect(canPostIn(member, general) && canPostIn(member, web) && canPostIn(member, dm)).toBe(true)
    // The maker, the owner and admins rename public and private channels; nobody renames the
    // others (a project's channel follows its project).
    expect(canEditChannel(owner, general)).toBe(true)
    expect(canEditChannel(member, general)).toBe(false)
    expect(canEditChannel(owner, web)).toBe(false)
    expect(canEditChannel(owner, dm)).toBe(false)
    // Anyone in a private channel who isn't a guest lets people in; only oneself leaves, unless
    // one made it or runs the workspace.
    expect(canAddMembers(member, leads)).toBe(true)
    expect(canAddMembers(member, general)).toBe(false)
    expect(canRemoveMember(member, leads, uid(MEMBER))).toBe(true)
    expect(canRemoveMember(member, leads, uid(OWNER))).toBe(false)
    expect(canRemoveMember(owner, leads, uid(MEMBER))).toBe(true)
    expect(channelAddable(member, leads).map((p) => p.name)).toEqual(['Gus Guest', 'Vera Viewer'])

    // A member who made a channel renames it and takes people out of it; an admin who didn't, too.
    const made = chatWorld(MEMBER)
    made.channels[leads] = { ...made.channels[leads]!, created_by: uid(MEMBER) }
    made.channel_members.push({ channel_id: leads, user_id: uid(GUEST) })
    expect(canEditChannel(made, leads) && canRemoveMember(made, leads, uid(OWNER))).toBe(true)
    const admin = chatWorld(OWNER)
    admin.channels[leads] = { ...admin.channels[leads]!, created_by: uid(MEMBER) }
    expect(canEditChannel(admin, leads) && canRemoveMember(admin, leads, uid(MEMBER))).toBe(true)
    // A guest in a private channel can leave it, not let others in.
    const guest = { ...made, me: uid(GUEST) }
    expect(canAddMembers(guest, leads)).toBe(false)
    expect(canRemoveMember(guest, leads, uid(GUEST)) && !canRemoveMember(guest, leads, uid(OWNER))).toBe(true)
    // Nobody deactivated is let in.
    made.people[uid(VIEWER)] = { ...made.people[uid(VIEWER)]!, deactivated: true }
    expect(channelAddable(made, leads).map((p) => p.name)).toEqual([])

    // A project's channel is read-only while the project is archived.
    const archived = archivedWeb(MEMBER)
    expect(canPostIn(archived, web)).toBe(false)
    const s = live(MEMBER, archived)
    expect(s.begin({ type: 'PostMessage', id: uid(900), channel_id: web, body: 'hi' }, T0)).toBe('not-allowed')
  })

  it('starts a direct message only with people one can see, and never with oneself', () => {
    const s = live(MEMBER)
    expect(s.begin({ type: 'OpenDm', id: uid(901), user: uid(MEMBER) }, T0)).toBe('not-allowed')
    expect(
      s.begin({ type: 'OpenDm', id: uid(901), user: uid(77) }, T0),
      'someone this person can’t see',
    ).toBe('not-allowed')

    // It shows at once, with its two people, and opening it again keeps the one there.
    begun(s, { type: 'OpenDm', id: uid(901), user: uid(VIEWER) })
    const shown = s.shown!
    expect(dmWith(shown, uid(VIEWER))?.id).toBe(uid(901))
    expect(channelTitle(shown, shown.channels[uid(901)]!)).toBe('Vera Viewer')
    expect(dmWith(shown, uid(OWNER))?.id).toBe(uid(DM_OWNER_MEMBER))
    begun(s, { type: 'OpenDm', id: uid(902), user: uid(OWNER) })
    expect(uid(902) in s.shown!.channels, 'the existing one is kept').toBe(false)

    // Candidates: everyone one can see who is active, not oneself.
    const snap = chatWorld(MEMBER)
    snap.people[uid(VIEWER)] = { ...snap.people[uid(VIEWER)]!, deactivated: true }
    expect(dmCandidates(snap).map((p) => p.name)).toEqual(['Gus Guest', 'Maya Owner'])
  })

  it('shows a channel made here at once, with no page to fetch', () => {
    const s = live(MEMBER)
    const cmd = begun(s, {
      type: 'CreateChannel',
      channel: { id: uid(910), kind: 'private', name: 'Design Review', topic: ' Weekly ', members: [uid(VIEWER)] },
    })
    const shown = s.shown!
    const c = shown.channels[uid(910)]!
    expect([c.name, c.topic]).toEqual(['design-review', 'Weekly'])
    expect(channelMembers(shown, uid(910))).toEqual([uid(MEMBER), uid(VIEWER)])
    expect(shown.reads[uid(910)]).toEqual(newReadState(uid(910)))
    // The server doesn't have it yet: nothing to ask for, nothing said in it, nobody to tell.
    expect(s.loadMessages(uid(910))).toBeNull()
    expect(s.messages(uid(910))).toEqual([])
    expect(s.typing(uid(910), T0)).toBeNull()

    // Refused: it goes, with its messages.
    s.receive({ type: 'failed', op: cmd.op, error: new ApiError(409, 'conflict', 'Taken.') }, T0)
    expect(uid(910) in s.shown!.channels).toBe(false)
    expect(s.thread(uid(910))).toBeUndefined()

    // A guest makes no channels; a public channel takes no list of people.
    const g = live(GUEST)
    const pub: NewChannel = { id: uid(911), kind: 'public', name: 'x', topic: '', members: [] }
    expect(g.begin({ type: 'CreateChannel', channel: pub }, T0)).toBe('not-allowed')
    expect(s.begin({ type: 'CreateChannel', channel: { ...pub, members: [uid(OWNER)] } }, T0)).toBe('not-allowed')
    // Nor is a project's channel or a direct message made this way, or one with someone deactivated.
    expect(s.begin({ type: 'CreateChannel', channel: { ...pub, kind: 'project' } }, T0)).toBe('not-allowed')
    expect(s.begin({ type: 'CreateChannel', channel: { ...pub, kind: 'dm' } }, T0)).toBe('not-allowed')
    const gone = chatWorld(MEMBER)
    gone.people[uid(VIEWER)] = { ...gone.people[uid(VIEWER)]!, deactivated: true }
    const priv: NewChannel = { ...pub, kind: 'private', members: [uid(VIEWER)] }
    expect(live(MEMBER, gone).begin({ type: 'CreateChannel', channel: priv }, T0)).toBe('not-allowed')
    expect(live(MEMBER, gone).begin({ type: 'CreateChannel', channel: { ...priv, members: [uid(77)] } }, T0)).toBe(
      'not-allowed',
    )
  })

  it('takes the newest page once, and older pages join the front', () => {
    const s = live(OWNER)
    expect(s.messages(uid(GENERAL)), 'nothing until a page comes').toBeNull()
    expect(s.loadMessages(uid(GENERAL))).not.toBeNull()
    expect(s.thread(uid(GENERAL))!.loading).toBe(true)
    expect(s.loadMessages(uid(GENERAL)), 'asked once').toBeNull()
    s.receive({ type: 'messages', channel: uid(GENERAL), before: null, result: page(GENERAL, 51, 100) }, T0)
    expect(seqs(s, GENERAL)).toEqual(range(51, 100))
    expect(s.loadMessages(uid(GENERAL)), 'here already').toBeNull()

    expect(s.loadOlder(uid(GENERAL))).toEqual({ type: 'fetch-messages', channel: uid(GENERAL), before: 51 })
    expect(s.loadOlder(uid(GENERAL)), 'one older page at a time').toBeNull()
    s.receive({ type: 'messages', channel: uid(GENERAL), before: 51, result: page(GENERAL, 1, 50) }, T0)
    expect(seqs(s, GENERAL)).toEqual(range(1, 100))
    expect(s.thread(uid(GENERAL))!.hasOlder()).toBe(false)
    expect(s.loadOlder(uid(GENERAL)), 'nothing before the first message').toBeNull()
    expect(MESSAGE_PAGE).toBe(50)
  })

  it('takes events into open channels; an edit before the first message here waits for its page', () => {
    const s = live(OWNER)
    open(s, GENERAL, page(GENERAL, 51, 100))
    s.receive(ev(11, 'message.created', message(GENERAL, 101, MEMBER, 'new')), T0)
    expect(seqs(s, GENERAL).at(-1)).toBe(101)

    // An edit of a message here replaces it; of one before the first here, it is left for its
    // page (adding it would leave a gap that "load older" would never fill).
    s.receive(ev(12, 'message.updated', { ...message(GENERAL, 60, MEMBER, 'edited'), edited_at: hoursAfter(2) }), T0)
    const early = { ...message(GENERAL, 10, MEMBER, 'early, edited'), edited_at: hoursAfter(2) }
    s.receive(ev(13, 'message.updated', early), T0)
    let ms = s.messages(uid(GENERAL))!
    expect(ms.find((m) => m.record.seq === 60)!.record.body).toBe('edited')
    expect(ms[0]!.record.seq, 'no message 10 in a run that starts at 51').toBe(51)
    expect(s.loadOlder(uid(GENERAL))).toEqual({ type: 'fetch-messages', channel: uid(GENERAL), before: 51 })

    // A deletion wins over an older copy that comes later (a page read before it).
    const deleted = { ...message(GENERAL, 70, OWNER, ''), deleted_at: hoursAfter(3) }
    s.receive(ev(14, 'message.deleted', deleted), T0)
    s.receive({ type: 'messages', channel: uid(GENERAL), before: 51, result: page(GENERAL, 1, 50) }, T0)
    ms = s.messages(uid(GENERAL))!
    expect(ms.find((m) => m.record.seq === 70)!.record.deleted_at).not.toBeNull()
    expect(ms.length).toBe(101)

    // Events for channels not open change nothing shown here.
    s.receive(ev(15, 'message.created', message(LEADS, 1, MEMBER, 'psst')), T0)
    expect(s.thread(uid(LEADS))).toBeUndefined()
  })

  it('drops an older page that no longer reaches the messages here', () => {
    const s = live(OWNER)
    open(s, GENERAL, page(GENERAL, 81, 130))
    expect(s.loadOlder(uid(GENERAL))).toEqual({ type: 'fetch-messages', channel: uid(GENERAL), before: 81 })
    // The replica is loaded again meanwhile; the newest page replaces the messages.
    s.receive({ type: 'snapshot', snapshot: chatWorld(OWNER) }, T0)
    open(s, GENERAL, page(GENERAL, 151, 200))
    s.receive({ type: 'messages', channel: uid(GENERAL), before: 81, result: page(GENERAL, 31, 80) }, T0)
    expect(seqs(s, GENERAL), 'no gap between 80 and 151').toEqual(range(151, 200))
  })

  it('asks for the newest page again after a reload, and it replaces the messages', () => {
    const s = live(OWNER)
    open(s, GENERAL, page(GENERAL, 1, 10))
    s.receive({ type: 'snapshot', snapshot: chatWorld(OWNER) }, T0)
    expect(seqs(s, GENERAL).length, 'still shown while the page comes').toBe(10)
    // Events may have been missed: a message posted meanwhile, another deleted.
    const newest = page(GENERAL, 1, 12)
    newest[4] = { ...newest[4]!, deleted_at: t0 }
    open(s, GENERAL, newest)
    const ms = s.messages(uid(GENERAL))!
    expect(ms.length).toBe(12)
    expect(ms[4]!.record.deleted_at).not.toBeNull()
  })

  it('asks for a refused page again only after the next load, and for a lost one once back', () => {
    const s = live(OWNER)
    expect(s.loadMessages(uid(GENERAL))).not.toBeNull()
    s.receive({ type: 'messages', channel: uid(GENERAL), before: null, result: refused(404) }, T0)
    expect(s.loadMessages(uid(GENERAL)), 'the channel went; its event is on the way').toBeNull()
    s.receive({ type: 'snapshot', snapshot: chatWorld(OWNER) }, T0)
    expect(s.loadMessages(uid(GENERAL))).not.toBeNull()
    s.receive({ type: 'messages', channel: uid(GENERAL), before: null, result: lost() }, T0)
    expect(s.thread(uid(GENERAL))!.refused, 'lost, not refused').toBe(false)
    s.receive({ type: 'status', conn: 'offline', retryAt: T0 + 1000 }, T0)
    expect(s.loadMessages(uid(GENERAL)), 'not while offline').toBeNull()
    s.receive({ type: 'status', conn: 'live' }, T0)
    expect(s.loadMessages(uid(GENERAL)), 'asked again once back').not.toBeNull()
    // A page still on its way when the connection drops is lost with it.
    s.receive({ type: 'status', conn: 'offline', retryAt: T0 + 1000 }, T0)
    expect(s.thread(uid(GENERAL))!.loading).toBe(false)
    s.receive({ type: 'status', conn: 'live' }, T0)
    expect(s.loadMessages(uid(GENERAL))).not.toBeNull()
    expect(s.loadOlder(uid(GENERAL)), 'nothing older before the newest page').toBeNull()
  })

  it('shows my message at once as sending, and once when its event arrives', () => {
    const s = live(OWNER)
    open(s, GENERAL, page(GENERAL, 1, 3))
    const cmd = begun(s, { type: 'PostMessage', id: uid(920), channel_id: uid(GENERAL), body: ' hello all ' })
    const last = s.messages(uid(GENERAL))!.at(-1)!
    // As the server stores it: the trailing space goes, the leading one stays (ob-client trimmed
    // both, so the text moved when the server's copy came).
    expect([last.record.body, last.record.author_id, last.sending]).toEqual([' hello all', uid(OWNER), true])
    s.receive({ type: 'done', op: cmd.op, seq: 11 }, T0)
    expect(s.messages(uid(GENERAL))!.at(-1)!.sending, 'accepted').toBe(false)
    const mine = { ...message(GENERAL, 4, OWNER, ' hello all'), id: uid(920) }
    s.receive(ev(11, 'message.created', mine), T0)
    const ms = s.messages(uid(GENERAL))!
    expect(ms.filter((m) => m.record.id === uid(920)).length).toBe(1)
    expect(ms.at(-1)!.record.seq).toBe(4)
    expect(s.pendingCount).toBe(0)

    // Its event can come before the server's answer: shown once still, the server's copy.
    const next = begun(s, { type: 'PostMessage', id: uid(921), channel_id: uid(GENERAL), body: 'again' })
    s.receive(ev(12, 'message.created', { ...message(GENERAL, 5, OWNER, 'again'), id: uid(921) }), T0)
    expect(s.pendingCount).toBe(1)
    const shown = s.messages(uid(GENERAL))!.filter((m) => m.record.id === uid(921))
    expect(shown.map((m) => [m.record.seq, m.sending])).toEqual([[5, false]])
    s.receive({ type: 'done', op: next.op, seq: 12 }, T0)
    expect(s.pendingCount).toBe(0)
  })

  it('edits or deletes only one’s own messages, and shows it at once', () => {
    const s = live(OWNER)
    open(s, GENERAL, page(GENERAL, 1, 4))
    const theirs = message(GENERAL, 3, MEMBER, '')
    const mine = message(GENERAL, 4, OWNER, '')
    const general = uid(GENERAL)
    expect(s.begin({ type: 'EditMessage', id: theirs.id, channel_id: general, body: 'no' }, T0)).toBe('not-allowed')
    expect(s.begin({ type: 'DeleteMessage', id: theirs.id, channel_id: general }, T0)).toBe('not-allowed')

    begun(s, { type: 'EditMessage', id: mine.id, channel_id: general, body: 'fixed' })
    let shown = s.messages(general)!.at(-1)!
    expect([shown.record.body, shown.record.edited_at !== null, shown.sending]).toEqual(['fixed', true, true])
    begun(s, { type: 'DeleteMessage', id: mine.id, channel_id: general })
    shown = s.messages(general)!.at(-1)!
    expect(shown.record.deleted_at !== null && shown.record.body === '').toBe(true)
    expect(
      s.begin({ type: 'EditMessage', id: mine.id, channel_id: general, body: 'back' }, T0),
      'a deleted message stays deleted',
    ).toBe('not-allowed')

    // A message still on its way can't be changed yet.
    begun(s, { type: 'PostMessage', id: uid(921), channel_id: general, body: 'soon' })
    expect(s.begin({ type: 'EditMessage', id: uid(921), channel_id: general, body: 'sooner' }, T0)).toBe('not-allowed')
    // A message deleted elsewhere while an edit of it is on its way shows deleted.
    const other = live(OWNER)
    open(other, GENERAL, page(GENERAL, 1, 2))
    const two = message(GENERAL, 2, OWNER, '')
    begun(other, { type: 'EditMessage', id: two.id, channel_id: general, body: 'late' })
    other.receive(ev(11, 'message.deleted', { ...two, body: '', deleted_at: hoursAfter(1) }), T0)
    const gone = other.messages(general)!.at(-1)!.record
    expect([gone.body, gone.deleted_at !== null]).toEqual(['', true])
    // Nor one in a channel that is read-only now.
    const archived = live(OWNER, archivedWeb(OWNER))
    open(archived, WEB_CHANNEL, page(WEB_CHANNEL, 1, 2))
    const old = message(WEB_CHANNEL, 2, OWNER, '')
    expect(archived.begin({ type: 'DeleteMessage', id: old.id, channel_id: uid(WEB_CHANNEL) }, T0)).toBe('not-allowed')
  })

  it('follows messages and reading with unread counts and mention badges', () => {
    const s = live(MEMBER)
    const mention = `${personMention(uid(MEMBER), 'Omar')} look`
    s.receive(ev(11, 'message.created', message(GENERAL, 1, OWNER, 'hello')), T0)
    s.receive(ev(12, 'message.created', message(GENERAL, 2, OWNER, mention)), T0)
    expect(unread(s.shown!, uid(GENERAL))).toEqual([2, 1])
    // Reading shows at once; the server's state follows as an event.
    begun(s, { type: 'MarkRead', channel_id: uid(GENERAL), seq: 2 })
    expect(unread(s.shown!, uid(GENERAL))).toEqual([0, 0])
    const read = { ...newReadState(uid(GENERAL)), last_read_seq: 2, newest_seq: 2 }
    s.receive({ type: 'events', events: [chatEvent(13, MEMBER, 'channel.read', GENERAL, read)] }, T0)
    expect(unread(s.replica!, uid(GENERAL))).toEqual([0, 0])
    // Posting reads the channel too.
    s.receive(ev(14, 'message.created', message(GENERAL, 3, OWNER, 'more')), T0)
    expect(unread(s.shown!, uid(GENERAL))).toEqual([1, 0])
    const cmd = begun(s, { type: 'PostMessage', id: uid(930), channel_id: uid(GENERAL), body: 'ok' })
    expect(unread(s.shown!, uid(GENERAL))).toEqual([0, 0])
    // Once it is in, a mention after it is unread, and posting reads that too.
    s.receive({ type: 'done', op: cmd.op, seq: 15 }, T0)
    s.receive(ev(15, 'message.created', { ...message(GENERAL, 4, MEMBER, 'ok'), id: uid(930) }), T0)
    s.receive(ev(16, 'message.created', message(GENERAL, 5, OWNER, mention)), T0)
    expect(unread(s.shown!, uid(GENERAL))).toEqual([1, 1])
    begun(s, { type: 'PostMessage', id: uid(931), channel_id: uid(GENERAL), body: 'seen' })
    expect(unread(s.shown!, uid(GENERAL))).toEqual([0, 0])
    expect(s.shown!.reads[uid(GENERAL)]!.last_read_seq).toBe(5)
  })

  it('reads up to a mark, never back and never past the newest message', () => {
    const s = live(MEMBER)
    for (const n of range(1, 4)) s.receive(ev(10 + n, 'message.created', message(GENERAL, n, OWNER, `m ${n}`)), T0)
    begun(s, { type: 'MarkRead', channel_id: uid(GENERAL), seq: 2 })
    expect(s.shown!.reads[uid(GENERAL)]!.last_read_seq).toBe(2)
    expect(unread(s.shown!, uid(GENERAL)), 'still unread after the mark').toEqual([4, 0])
    begun(s, { type: 'MarkRead', channel_id: uid(GENERAL), seq: 1 })
    expect(s.shown!.reads[uid(GENERAL)]!.last_read_seq, 'never back').toBe(2)
    begun(s, { type: 'MarkRead', channel_id: uid(GENERAL), seq: 99 })
    expect(s.shown!.reads[uid(GENERAL)]!.last_read_seq, 'never past the newest').toBe(4)
    expect(unread(s.shown!, uid(GENERAL))).toEqual([0, 0])
    expect(s.begin({ type: 'MarkRead', channel_id: uid(LEADS + 50), seq: 1 }, T0), 'not a channel here').toBe(
      'not-allowed',
    )
  })

  it('lets people online and typing come and go', () => {
    const s = live(MEMBER)
    s.receive({ type: 'live', live: { kind: 'online', users: [uid(OWNER), uid(MEMBER)] } }, T0)
    expect(s.isOnline(uid(OWNER)) && !s.isOnline(uid(VIEWER))).toBe(true)
    s.receive({ type: 'live', live: { kind: 'presence', user_id: uid(VIEWER), online: true } }, T0)
    s.receive({ type: 'live', live: { kind: 'presence', user_id: uid(OWNER), online: false } }, T0)
    expect(s.isOnline(uid(VIEWER)) && !s.isOnline(uid(OWNER))).toBe(true)

    const typing = (who: number): Update => ({
      type: 'live',
      live: { kind: 'typing', channel_id: uid(GENERAL), user_id: uid(who) },
    })
    s.receive(typing(OWNER), T0)
    s.receive(typing(VIEWER), T0 + 2000)
    s.receive(typing(MEMBER), T0)
    expect(s.typingIn(uid(GENERAL), T0 + 1000), 'not oneself').toEqual([uid(OWNER), uid(VIEWER)])
    const line = typingLine(s.shown!, s.typingIn(uid(GENERAL), T0))
    expect(line).toBe(`${isolated('Maya Owner')} and ${isolated('Vera Viewer')} are typing…`)
    // It shows for a few seconds after the last word that someone is typing.
    const later = T0 + TYPING_SHOWS + 500
    s.tick(later)
    expect(s.typingIn(uid(GENERAL), later)).toEqual([uid(VIEWER)])
    // Their message ends it.
    s.receive(ev(11, 'message.created', message(GENERAL, 1, VIEWER, 'done')), later)
    expect(s.typingIn(uid(GENERAL), later)).toEqual([])

    // Offline, nobody is known to be online or typing.
    s.receive(typing(OWNER), later)
    s.receive({ type: 'status', conn: 'offline', retryAt: later + 1000 }, later)
    expect(!s.isOnline(uid(VIEWER)) && s.typingIn(uid(GENERAL), later).length === 0).toBe(true)
  })

  it('says who is typing in a line', () => {
    const snap = chatWorld(OWNER)
    expect(typingLine(snap, [])).toBeNull()
    expect(typingLine(snap, [uid(77)]), 'someone this person can’t see').toBeNull()
    expect(typingLine(snap, [uid(MEMBER)])).toBe(`${isolated('Omar Member')} is typing…`)
    expect(typingLine(snap, [uid(MEMBER), uid(GUEST), uid(VIEWER)])).toBe('Several people are typing…')
  })

  it('keeps one line per person typing, for as long as they keep typing, and leaves going away', () => {
    const s = live(MEMBER)
    const typing = (at: number) =>
      s.receive({ type: 'live', live: { kind: 'typing', channel_id: uid(GENERAL), user_id: uid(OWNER) } }, at)
    typing(T0)
    typing(T0 + 4000)
    expect(s.typingIn(uid(GENERAL), T0 + 5000), 'one line').toEqual([uid(OWNER)])
    expect(s.typingIn(uid(GENERAL), T0 + 9000), 'the second word counts from then').toEqual([uid(OWNER)])
    s.receive({ type: 'live', live: { kind: 'presence', user_id: uid(OWNER), online: false } }, T0 + 5000)
    expect(s.typingIn(uid(GENERAL), T0 + 5000), 'gone, so not typing').toEqual([])

    // A channel that goes takes its typing and messages with it.
    typing(T0 + 6000)
    open(s, LEADS, page(LEADS, 1, 2))
    s.receive(
      { type: 'live', live: { kind: 'typing', channel_id: uid(LEADS), user_id: uid(OWNER) } },
      T0 + 6000,
    )
    const revoked = chatEvent(11, OWNER, 'access.channel_revoked', LEADS, {
      user_id: uid(MEMBER),
      channel_id: uid(LEADS),
    })
    s.receive({ type: 'events', events: [revoked] }, T0 + 6000)
    expect(s.typingIn(uid(LEADS), T0 + 6000)).toEqual([])
    expect(s.thread(uid(LEADS))).toBeUndefined()
    expect(s.typingIn(uid(GENERAL), T0 + 6000)).toEqual([uid(OWNER)])
  })

  it('says this person is typing every few seconds while they are', () => {
    const s = live(MEMBER)
    const frame: LiveCmd = { type: 'live', live: { kind: 'typing', channel_id: uid(GENERAL), user_id: uid(MEMBER) } }
    expect(s.typing(uid(GENERAL), T0)).toEqual(frame)
    expect(s.typing(uid(GENERAL), T0 + 1000)).toBeNull()
    expect(s.typing(uid(GENERAL), T0 + TYPING_EVERY)).toEqual(frame)
    // Sending the message ends it for the others; the next words say so again at once.
    const at = T0 + TYPING_EVERY + 1000
    begun(s, { type: 'PostMessage', id: uid(940), channel_id: uid(GENERAL), body: 'hi' }, at)
    expect(s.typing(uid(GENERAL), at)).toEqual(frame)
    // Not where they can't post, and not offline.
    s.receive({ type: 'snapshot', snapshot: archivedWeb(MEMBER) }, T0)
    expect(s.typing(uid(WEB_CHANNEL), T0 + 60_000)).toBeNull()
    s.receive({ type: 'status', conn: 'offline', retryAt: T0 + 1000 }, T0)
    expect(s.typing(uid(GENERAL), T0 + 120_000)).toBeNull()
  })

  it('forgets the messages of a private channel one leaves, and lets in only who isn’t in it', () => {
    let s = live(MEMBER)
    open(s, LEADS, page(LEADS, 1, 3))
    begun(s, { type: 'RemoveChannelMember', channel_id: uid(LEADS), user: uid(MEMBER) })
    expect(uid(LEADS) in s.shown!.channels).toBe(false)
    expect(uid(LEADS) in s.shown!.reads).toBe(false)
    expect(s.thread(uid(LEADS))).toBeUndefined()
    expect(s.messages(uid(LEADS))).toBeNull()

    // Someone else can't be taken out by a member who didn't make it.
    s = live(MEMBER)
    expect(s.begin({ type: 'RemoveChannelMember', channel_id: uid(LEADS), user: uid(OWNER) }, T0)).toBe('not-allowed')
    begun(s, { type: 'AddChannelMember', channel_id: uid(LEADS), user: uid(VIEWER) })
    expect(channelMembers(s.shown!, uid(LEADS))).toEqual([uid(OWNER), uid(MEMBER), uid(VIEWER)])
    // Rows in Rust's order (by channel, then person), so the server's event changes nothing shown.
    const rows = s.shown!.channel_members.map((m) => `${m.channel_id} ${m.user_id}`)
    expect(rows).toEqual([...rows].sort())
    expect(rows).toContain(`${uid(LEADS)} ${uid(VIEWER)}`)
    expect(
      live(OWNER).begin({ type: 'RemoveChannelMember', channel_id: uid(LEADS), user: uid(GUEST) }, T0),
      'not in it',
    ).toBe('not-allowed')
    expect(
      s.begin({ type: 'AddChannelMember', channel_id: uid(LEADS), user: uid(VIEWER) }, T0),
      'in it already',
    ).toBe('not-allowed')
    // Nor someone deactivated, or anyone into a channel that isn't private.
    const snap = chatWorld(MEMBER)
    snap.people[uid(GUEST)] = { ...snap.people[uid(GUEST)]!, deactivated: true }
    s = live(MEMBER, snap)
    expect(s.begin({ type: 'AddChannelMember', channel_id: uid(LEADS), user: uid(GUEST) }, T0)).toBe('not-allowed')
    expect(s.begin({ type: 'AddChannelMember', channel_id: uid(GENERAL), user: uid(VIEWER) }, T0)).toBe('not-allowed')
  })

  it('renames a channel at once, keeping the old name when the new one is refused', () => {
    const s = live(OWNER)
    begun(s, { type: 'UpdateChannel', id: uid(GENERAL), name: '#All Hands', topic: '  Everyone  ' })
    let c = s.shown!.channels[uid(GENERAL)]!
    expect([c.name, c.topic]).toEqual(['all-hands', 'Everyone'])
    begun(s, { type: 'UpdateChannel', id: uid(GENERAL), name: '   ', topic: '' })
    c = s.shown!.channels[uid(GENERAL)]!
    expect([c.name, c.topic]).toEqual(['all-hands', ''])
    expect(live(MEMBER).begin({ type: 'UpdateChannel', id: uid(GENERAL), name: 'mine', topic: '' }, T0)).toBe(
      'not-allowed',
    )
  })

  it('suggests after @ the people who can read the channel', () => {
    const snap = chatWorld(OWNER)
    const names = (c: number) => mentionPeople(snap, snap.channels[uid(c)]!).map((p) => p.name)
    expect(names(GENERAL), 'not guests, not oneself').toEqual(['Omar Member', 'Vera Viewer'])
    expect(names(LEADS)).toEqual(['Omar Member'])
    expect(names(WEB_CHANNEL)).toEqual(['Gus Guest', 'Omar Member', 'Vera Viewer'])
    const changed = chatWorld(OWNER)
    changed.people[uid(VIEWER)] = { ...changed.people[uid(VIEWER)]!, role: 'guest' }
    const general = changed.channels[uid(GENERAL)]!
    expect(readers(changed, general).map((p) => p.name)).toEqual(['Maya Owner', 'Omar Member'])
    changed.people[uid(MEMBER)] = { ...changed.people[uid(MEMBER)]!, deactivated: true }
    expect(readers(changed, general).map((p) => p.name), 'not deactivated people').toEqual(['Maya Owner'])
    expect(readers(changed, changed.channels[uid(LEADS)]!).map((p) => p.name)).toEqual(['Maya Owner'])
  })

  it('offers after @ people who can read it, then work items near it, open ones first', () => {
    const snap = chatWorld(OWNER)
    // Footer is done; the logo (done already) stays after open ones.
    snap.tasks[uid(12)] = { ...snap.tasks[uid(12)]!, lane_id: uid(DONE) }
    const general = snap.channels[uid(GENERAL)]!
    const pool = mentionPeople(snap, general)
    const all = suggestions(snap, pool, uid(WEB), '')
    expect(all.slice(0, 2)).toEqual([
      { kind: 'person', id: uid(MEMBER) },
      { kind: 'person', id: uid(VIEWER) },
    ])
    const tasks = all.slice(2).map((s) => {
      if (s.kind !== 'task') throw new Error(`not a work item: ${s.kind}`)
      return taskRef(snap, snap.tasks[s.id]!)
    })
    expect(tasks.length).toBe(SUGGEST_TASKS)
    expect(tasks.slice(0, 2).sort(), 'open ones first').toEqual(['WEB-1', 'WEB-3'])
    expect(tasks.slice(2).sort()).toEqual(['WEB-2', 'WEB-4'])

    // By name or email, folding Arabic; by id or title.
    expect(suggestions(snap, pool, null, 'vera')).toEqual([{ kind: 'person', id: uid(VIEWER) }])
    expect(suggestions(snap, pool, null, 'omar.member@')).toEqual([{ kind: 'person', id: uid(MEMBER) }])
    expect(suggestions(snap, pool, null, 'web-3')).toEqual([{ kind: 'task', id: uid(13) }])
    expect(suggestions(snap, pool, null, 'الصفحه')).toEqual([{ kind: 'task', id: uid(13) }])
    expect(suggestions(snap, pool, null, 'sec-1')).toEqual([{ kind: 'task', id: uid(21) }])
    // A guest is offered only what they can see.
    expect(suggestions(chatWorld(GUEST), [], null, 'sec')).toEqual([])
    // At most four people.
    const many = range(1, 6).map((n) => ({ ...snap.people[uid(MEMBER)]!, id: uid(500 + n), name: `Sam ${n}` }))
    expect(suggestions(snap, many, null, 'sam').map((x) => x.id)).toEqual(range(1, 4).map((n) => uid(500 + n)))

    // Picking writes the name, or the id.
    const [text, named] = insertion(snap, { kind: 'person', id: uid(VIEWER) })!
    expect(text).toBe('@Vera Viewer')
    expect(named!.stored).toBe(personMention(uid(VIEWER), 'Vera Viewer'))
    expect(insertion(snap, { kind: 'task', id: uid(13) })).toEqual(['@WEB-3', null])
  })

  it('offers no archived work items and none the server hasn’t numbered yet', () => {
    const snap = chatWorld(OWNER)
    snap.tasks[uid(11)] = { ...snap.tasks[uid(11)]!, archived_at: t0 }
    snap.tasks[uid(12)] = { ...snap.tasks[uid(12)]!, number: 0 }
    const ids = suggestions(snap, [], uid(WEB), '').map((s) => s.id)
    expect(ids).toEqual([uid(13), uid(14), uid(21)])
    // The newest first among equals.
    snap.tasks[uid(21)] = { ...snap.tasks[uid(21)]!, updated_at: hoursAfter(1) }
    expect(suggestions(snap, [], null, '').map((s) => s.id)).toEqual([uid(21), uid(13), uid(14)])
  })

  it('lists the notes that mention a work item, and finds work items by id', () => {
    const snap = chatWorld(OWNER)
    const notes = (n: number, text: string, archived = false) => {
      snap.tasks[uid(n)] = { ...snap.tasks[uid(n)]!, notes: text, archived_at: archived ? t0 : null }
    }
    notes(11, 'Blocked by @WEB-3, not `@WEB-3`')
    notes(12, 'see @WEB-30 and @WEB-3.')
    notes(14, '@WEB-3', true)
    notes(13, '@WEB-3 myself')
    const ids = mentionedInNotes(snap, snap.tasks[uid(13)]!).map((t) => t.id)
    expect(ids.length).toBe(2)
    expect(ids.includes(uid(11)) && ids.includes(uid(12)), 'not archived ones, not itself').toBe(true)
    expect(taskByRef(snap, 'WEB', 3)?.id).toBe(uid(13))
    expect(taskByRef(snap, 'WEB', 99)).toBeUndefined()
    expect(taskByRef(chatWorld(GUEST), 'SEC', 1), 'a project the guest can’t see').toBeUndefined()

    // Newest first; only code hides a mention.
    notes(11, 'Blocked by `@WEB-3` only in code')
    snap.tasks[uid(14)] = { ...snap.tasks[uid(14)]!, archived_at: null, updated_at: hoursAfter(1) }
    expect(mentionedInNotes(snap, snap.tasks[uid(13)]!).map((t) => t.id)).toEqual([uid(14), uid(12)])
  })

  it('puts the New line above the first message by someone else after the mark', () => {
    const ms = [
      message(GENERAL, 1, MEMBER, 'old'),
      message(GENERAL, 2, OWNER, 'mine'),
      message(GENERAL, 3, MEMBER, 'new'),
    ].map((record) => ({ record, sending: false }))
    expect(firstNew(ms, 1, uid(OWNER)), 'not my own').toBe(ms[2]!.record.id)
    expect(firstNew(ms, 3, uid(OWNER))).toBeNull()
  })

  it('counts every message event, even in channels not open, so mention lists can be read again', () => {
    const s = live(OWNER)
    const start = s.messageEvents
    s.receive(ev(11, 'message.created', message(LEADS, 1, MEMBER, 'about @WEB-3')), T0)
    expect(s.messageEvents, 'a channel that isn’t open counts too').toBe(start + 1)
    const edited = { ...message(LEADS, 1, MEMBER, 'about nothing'), edited_at: hoursAfter(1) }
    s.receive(ev(12, 'message.updated', edited), T0)
    s.receive(ev(13, 'message.deleted', { ...message(LEADS, 1, MEMBER, ''), deleted_at: hoursAfter(2) }), T0)
    expect(s.messageEvents).toBe(start + 3)
    // A reload may have missed any number of them.
    s.receive({ type: 'snapshot', snapshot: chatWorld(OWNER) }, T0)
    expect(s.messageEvents).toBe(start + 4)
  })

  it('suggests in notes everyone who can see the project, and writes people by name', () => {
    const s = live(OWNER)
    const snap = s.shown!
    const ids = (project: number) => notePeople(snap, uid(project)).map((p) => p.id)
    // The open project: every member, oneself too, and the guest who is on it.
    const web = ids(WEB)
    for (const who of [OWNER, MEMBER, GUEST, VIEWER]) expect(web, `${who} can see WEB`).toContain(uid(who))
    // The private one: only who can see it.
    expect(ids(SECRET)).toEqual([uid(OWNER)])

    // As in a message: a person goes in by name, standing for their mention; a work item by id.
    const named = namedPerson(uid(MEMBER), 'Omar Member')
    expect(insertion(snap, { kind: 'person', id: uid(MEMBER) })).toEqual(['@Omar Member', named])
    expect(named.stored).toBe(personMention(uid(MEMBER), 'Omar Member'))
    expect(insertion(snap, { kind: 'task', id: uid(11) })).toEqual(['@WEB-1', null])
  })
})

describe('chat on the web', () => {
  it('asks the server for each chat change at its address', () => {
    const ws = uid(9)
    const [general, leads, viewer] = [uid(GENERAL), uid(LEADS), uid(VIEWER)]
    const req = (op: Op) => request(op, ws)
    expect(req({ type: 'PostMessage', id: uid(920), channel_id: general, body: 'hi' })).toEqual({
      method: 'POST',
      path: `/channels/${general}/messages`,
      body: { id: uid(920), body: 'hi' },
    })
    expect(req({ type: 'EditMessage', id: uid(920), channel_id: general, body: 'yo' })).toEqual({
      method: 'PATCH',
      path: `/messages/${uid(920)}`,
      body: { body: 'yo' },
    })
    expect(req({ type: 'DeleteMessage', id: uid(920), channel_id: general })).toEqual({
      method: 'DELETE',
      path: `/messages/${uid(920)}`,
    })
    expect(req({ type: 'MarkRead', channel_id: general, seq: 7 })).toEqual({
      method: 'POST',
      path: `/channels/${general}/read`,
      body: { seq: 7 },
    })
    const c: NewChannel = { id: uid(910), kind: 'private', name: 'Design', topic: 'Weekly', members: [viewer] }
    expect(req({ type: 'CreateChannel', channel: c })).toEqual({
      method: 'POST',
      path: `/workspaces/${ws}/channels`,
      body: { id: uid(910), kind: 'private', name: 'Design', topic: 'Weekly', members: [viewer] },
    })
    expect(req({ type: 'UpdateChannel', id: general, name: 'all', topic: 'Everyone' })).toEqual({
      method: 'PATCH',
      path: `/channels/${general}`,
      body: { name: 'all', topic: 'Everyone' },
    })
    expect(req({ type: 'OpenDm', id: uid(901), user: viewer })).toEqual({
      method: 'POST',
      path: `/workspaces/${ws}/dms`,
      body: { user_id: viewer, id: uid(901) },
    })
    expect(req({ type: 'AddChannelMember', channel_id: leads, user: viewer })).toEqual({
      method: 'PUT',
      path: `/channels/${leads}/members/${viewer}`,
      body: {},
    })
    expect(req({ type: 'RemoveChannelMember', channel_id: leads, user: viewer })).toEqual({
      method: 'DELETE',
      path: `/channels/${leads}/members/${viewer}`,
    })
  })

  it('reads live frames as the server writes them, and anything else as unknown', () => {
    const id = (n: number) => uid(n)
    expect(parseLive('online', { users: [id(OWNER), id(MEMBER)] })).toEqual({
      kind: 'online',
      users: [id(OWNER), id(MEMBER)],
    })
    expect(parseLive('presence', { user_id: id(OWNER), online: false })).toEqual({
      kind: 'presence',
      user_id: id(OWNER),
      online: false,
    })
    expect(parseLive('typing', { channel_id: id(GENERAL), user_id: id(OWNER) })).toEqual({
      kind: 'typing',
      channel_id: id(GENERAL),
      user_id: id(OWNER),
    })
    // As serde reads them: ids in any form `Uuid::parse_str` takes, a left-out typist as nobody.
    const plain = id(OWNER).replaceAll('-', '').toUpperCase()
    expect(parseLive('presence', { user_id: plain, online: true })).toEqual({
      kind: 'presence',
      user_id: id(OWNER),
      online: true,
    })
    expect(parseLive('typing', { channel_id: id(GENERAL) })).toEqual({
      kind: 'typing',
      channel_id: id(GENERAL),
      user_id: '00000000-0000-0000-0000-000000000000',
    })
    // A page's lease and text, its time as the server's records hold one.
    expect(parseLive('doc.lease', { doc_id: id(GENERAL), user_id: id(OWNER), until: '2026-12-05T09:00:30.5+00:00' }))
      .toEqual({ kind: 'doc.lease', doc_id: id(GENERAL), user_id: id(OWNER), until: '2026-12-05T09:00:30.500Z' })
    expect(parseLive('doc.lease', { doc_id: id(GENERAL), user_id: null, until: null })).toEqual({
      kind: 'doc.lease',
      doc_id: id(GENERAL),
      user_id: null,
      until: null,
    })
    expect(parseLive('doc.frame', { doc_id: id(GENERAL), user_id: id(OWNER), content: 'x', until: null })).toEqual({
      kind: 'doc.frame',
      doc_id: id(GENERAL),
      user_id: id(OWNER),
      content: 'x',
      until: null,
    })
    for (const [kind, data] of [
      ['online', { users: ['nope'] }],
      ['online', {}],
      ['presence', { user_id: id(OWNER), online: 'yes' }],
      ['presence', { online: true }],
      ['typing', { channel_id: id(GENERAL), user_id: null }],
      ['typing', null],
      ['typing', [id(GENERAL)]],
      ['doc.frame', { doc_id: id(GENERAL) }],
      ['doc.frame', { doc_id: id(GENERAL), content: 'x', until: 'soon' }],
      ['doc.lease', { doc_id: id(GENERAL), user_id: id(OWNER), until: 30 }],
      ['doc.edit', { doc_id: id(GENERAL), editing: 'yes' }],
      ['shout', {}],
    ] as const) {
      expect(parseLive(kind, data), `${kind} ${JSON.stringify(data)}`).toEqual({ kind: 'unknown' })
    }
    // An unknown frame changes nothing shown.
    const s = live(OWNER)
    const revision = s.revision
    s.receive({ type: 'live', live: parseLive('shout', {}) }, T0)
    expect(s.revision).toBe(revision)
  })

  it('reads live frames and writes them as ob-shared does (tests/spec/chat.json)', () => {
    expect(spec.lives.length).toBeGreaterThan(10)
    for (const [kind, data, readKind, readData] of spec.lives as [string, unknown, string, JsonValue][]) {
      expect(liveFrame(parseLive(kind, data)), `${kind} ${JSON.stringify(data)}`).toEqual({
        kind: readKind,
        data: readData,
      })
    }
    // What this client sends when its person types: the server fills in who.
    const typing = { kind: 'typing', channel_id: uid(GENERAL), user_id: uid(OWNER) } as const
    expect(liveFrame(typing)).toEqual({ kind: 'typing', data: { channel_id: uid(GENERAL), user_id: uid(OWNER) } })
  })

  it('reads a message only when every field is there and of its kind', () => {
    const m = message(GENERAL, 3, OWNER, `${personMention(uid(MEMBER), 'Omar')} hi`)
    expect(messageRecord(structuredClone(m))).toEqual(m)
    // Left-out times read as none, as serde reads an `Option`.
    const { edited_at: _edited, deleted_at: _deleted, ...bare } = m
    expect(messageRecord(bare)).toEqual(m)
    for (const broken of [
      { ...m, body: null },
      { ...m, seq: '3' },
      { ...m, seq: 3.5 },
      { ...m, id: 'x' },
      { ...m, mentions: ['x'] },
      { ...m, mentions: null },
      { ...m, created_at: 'yesterday' },
      { ...m, edited_at: 5 },
      null,
      [m],
    ]) {
      expect(messageRecord(broken), JSON.stringify(broken)).toBeNull()
    }
  })

  it('leaves a thread alone for a malformed message, and reloads the replica', () => {
    const s = live(OWNER)
    open(s, GENERAL, page(GENERAL, 1, 3))
    const bad = chatEvent(11, MEMBER, 'message.created', GENERAL, { id: uid(5), channel_id: uid(GENERAL) })
    expect(s.receive({ type: 'events', events: [bad] }, T0)).toEqual([{ type: 'reload' }])
    expect(seqs(s, GENERAL)).toEqual([1, 2, 3])
  })

  it('never lets an older copy of a message replace a newer one, wherever it comes from', () => {
    const t = new Thread()
    const m = (seq: number, edited: number | null, deleted: number | null): MessageRecord => ({
      ...message(GENERAL, seq, OWNER, `v${edited ?? 0}`),
      edited_at: edited === null ? null : hoursAfter(edited),
      deleted_at: deleted === null ? null : hoursAfter(deleted),
    })
    t.takeNewest([m(7, null, 2), m(5, 1, null), m(6, null, null)])
    expect(t.messages.map((x) => x.seq), 'ordered by seq').toEqual([5, 6, 7])
    // An older page that overlaps: its copies of 5 (older) and 7 (not deleted) lose; 6 (edited
    // since) wins; 1 to 4 join the front.
    t.takeOlder([m(1, null, null), m(2, null, null), m(3, null, null), m(4, null, null), m(5, null, null)])
    t.takeOlder([m(4, null, null), m(5, null, null), m(6, 3, null), m(7, null, null)])
    expect(t.messages.map((x) => [x.seq, x.edited_at !== null, x.deleted_at !== null])).toEqual([
      [1, false, false],
      [2, false, false],
      [3, false, false],
      [4, false, false],
      [5, true, false],
      [6, true, false],
      [7, false, true],
    ])
    // An edit that comes after a deletion is older than it.
    expect(t.changed(m(7, 4, null))).toBe(false)
    expect(t.changed(m(5, 1, null)), 'the same copy again').toBe(false)
    expect(t.changed(m(5, 2, null))).toBe(true)
    // A message created twice (an event the page had) is kept once.
    t.created(m(8, null, null))
    t.created(m(8, null, null))
    expect(t.messages.map((x) => x.seq)).toEqual([1, 2, 3, 4, 5, 6, 7, 8])
  })

  it('keeps the rows that didn’t change the same, so a long channel redraws only what did', () => {
    const s = live(OWNER)
    open(s, GENERAL, page(GENERAL, 1, 3))
    const first = s.messages(uid(GENERAL))!
    expect(s.messages(uid(GENERAL)), 'nothing changed: the same list').toBe(first)
    s.receive(ev(11, 'message.created', message(GENERAL, 4, MEMBER, 'new')), T0)
    const second = s.messages(uid(GENERAL))!
    expect(second).not.toBe(first)
    expect(second.slice(0, 3)).toEqual(first)
    for (const i of [0, 1, 2]) expect(second[i], `row ${i}`).toBe(first[i])

    // A change on its way makes a new row only for its message.
    const mine = message(GENERAL, 2, OWNER, 'message 2')
    const cmd = begun(s, { type: 'EditMessage', id: mine.id, channel_id: uid(GENERAL), body: 'x' })
    const third = s.messages(uid(GENERAL))!
    expect(third[1]).not.toBe(second[1])
    for (const i of [0, 2, 3]) expect(third[i], `row ${i}`).toBe(second[i])
    // Accepted, it is no longer sending; its event brings the server's copy.
    s.receive({ type: 'done', op: cmd.op, seq: 12 }, T0)
    expect(s.messages(uid(GENERAL))![1]!.sending).toBe(false)
    s.receive(ev(12, 'message.updated', { ...mine, body: 'x', edited_at: hoursAfter(1) }), T0)
    const fourth = s.messages(uid(GENERAL))!
    expect([fourth[1]!.record.body, fourth[1]!.sending, s.pendingCount]).toEqual(['x', false, 0])
    // Events elsewhere leave the list as it was.
    s.receive(ev(13, 'message.created', message(LEADS, 1, MEMBER, 'psst')), T0)
    expect(s.messages(uid(GENERAL))).toBe(fourth)
  })

  it('tells the page when who is online or the messages change, and only then', () => {
    const s = live(MEMBER)
    let calls = 0
    s.listen(() => calls++)
    const online = (users: number[]) => s.receive({ type: 'live', live: { kind: 'online', users: users.map(uid) } }, T0)
    online([OWNER])
    expect(calls).toBe(1)
    online([OWNER])
    expect(calls, 'the same people').toBe(1)
    s.receive({ type: 'live', live: { kind: 'presence', user_id: uid(OWNER), online: true } }, T0)
    expect(calls, 'online already').toBe(1)
    online([MEMBER])
    expect(calls, 'as many people, not the same').toBe(2)
    online([])
    expect(calls).toBe(3)
    // Typing that stops redraws once.
    s.receive({ type: 'live', live: { kind: 'typing', channel_id: uid(GENERAL), user_id: uid(OWNER) } }, T0)
    expect(calls).toBe(4)
    s.tick(T0 + 1000)
    expect(calls, 'still typing').toBe(4)
    s.tick(T0 + TYPING_SHOWS + 1000)
    s.tick(T0 + TYPING_SHOWS + 2000)
    expect(calls).toBe(5)
    // A message whose event the replica had already (it came again after a bundle) still reaches
    // an open channel.
    open(s, GENERAL, page(GENERAL, 1, 2))
    calls = 0
    s.receive(ev(5, 'message.created', message(GENERAL, 3, OWNER, 'again')), T0)
    expect(seqs(s, GENERAL)).toEqual([1, 2, 3])
    expect(calls).toBe(1)
  })

  it('says at once that this person is typing again after the connection comes back', () => {
    const s = live(MEMBER)
    expect(s.typing(uid(GENERAL), T0)).not.toBeNull()
    s.receive({ type: 'status', conn: 'offline', retryAt: T0 + 1000 }, T0 + 500)
    s.receive({ type: 'status', conn: 'live' }, T0 + 1000)
    expect(s.typing(uid(GENERAL), T0 + 1500), 'the others lost it with the connection').not.toBeNull()
  })

  it('stops showing a change whose event the replica went past without', () => {
    const s = live(OWNER)
    open(s, GENERAL, page(GENERAL, 1, 2))
    const mine = message(GENERAL, 2, OWNER, 'message 2')
    const cmd = begun(s, { type: 'EditMessage', id: mine.id, channel_id: uid(GENERAL), body: 'x' })
    s.receive({ type: 'done', op: cmd.op, seq: 12 }, T0)
    expect(s.messages(uid(GENERAL))![1]!.record.body).toBe('x')
    // Seq 12 was filtered away from this person: the server's copy shows (as in ob-client).
    s.receive(ev(13, 'message.created', message(LEADS, 1, MEMBER, 'psst')), T0)
    expect([s.messages(uid(GENERAL))![1]!.record.body, s.pendingCount]).toEqual(['message 2', 0])
  })
})
