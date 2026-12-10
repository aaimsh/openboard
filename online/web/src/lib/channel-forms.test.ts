// The chat dialogs' rules: a new channel, a channel's name and topic, where a direct message opens,
// and a private channel's people (M4's chat sheets).
import { describe, expect, it } from 'vitest'
import {
  channelEdit,
  channelPeople,
  chatDialogStays,
  dmOpening,
  followDm,
  newChannel,
  type ChannelForm,
} from './channel-forms'
import { MAX_CHANNEL_NAME, MAX_TOPIC } from './state/chat-rules'
import {
  channel,
  chatWorld,
  DM_OWNER_MEMBER,
  GENERAL,
  GUEST,
  LEADS,
  MEMBER,
  OWNER,
  person,
  uid,
  VIEWER,
} from './state/fixtures'
import type { Snapshot } from './types/Snapshot'

const NEW = uid(900)

function form(change: Partial<ChannelForm>): ChannelForm {
  return { name: 'design-review', topic: '', private: false, members: [], ...change }
}

describe('a new channel', () => {
  it('says which field is wrong, and why', () => {
    const snap = chatWorld(OWNER)
    expect(newChannel(snap, form({ name: '  # ' }), NEW)).toEqual({ field: 'name', error: 'A channel needs a name.' })
    expect(newChannel(snap, form({ name: 'x'.repeat(MAX_CHANNEL_NAME + 1) }), NEW)).toEqual({
      field: 'name',
      error: `A channel name has at most ${MAX_CHANNEL_NAME} characters.`,
    })
    expect(newChannel(snap, form({ topic: 'y'.repeat(MAX_TOPIC + 1) }), NEW)).toEqual({
      field: 'topic',
      error: `A topic has at most ${MAX_TOPIC} characters.`,
    })
    // The name is looked at first, as the server does.
    expect(newChannel(snap, form({ name: '', topic: 'y'.repeat(MAX_TOPIC + 1) }), NEW)).toMatchObject({ field: 'name' })
  })

  it('names it as stored, and a public one has no members', () => {
    const typed = form({ name: ' #Design Review ', topic: ' Weekly ', members: [uid(MEMBER)] })
    expect(newChannel(chatWorld(OWNER), typed, NEW)).toEqual({
      op: {
        type: 'CreateChannel',
        channel: { id: NEW, kind: 'public', name: 'design-review', topic: 'Weekly', members: [] },
      },
    })
  })

  it('a private one has the people ticked who can still be asked in, in the list’s order', () => {
    const snap = chatWorld(OWNER)
    snap.people[uid(VIEWER)]!.deactivated = true
    // Ticked: the member, the guest, the maker (in it anyway), someone deactivated meanwhile, and
    // someone who is gone.
    const ticked = [uid(MEMBER), uid(OWNER), uid(VIEWER), uid(77), uid(GUEST)]
    expect(newChannel(snap, form({ private: true, members: ticked }), NEW)).toEqual({
      op: {
        type: 'CreateChannel',
        channel: { id: NEW, kind: 'private', name: 'design-review', topic: '', members: [uid(GUEST), uid(MEMBER)] },
      },
    })
    expect(newChannel(snap, form({ private: true }), NEW), 'only the maker').toMatchObject({
      op: { channel: { kind: 'private', members: [] } },
    })
  })
})

describe('a channel’s name and topic', () => {
  it('saves a change, nothing when there is none, and says what is wrong', () => {
    const snap = chatWorld(OWNER)
    const general = { ...snap.channels[uid(GENERAL)]!, topic: 'Everyone' }
    expect(channelEdit(general, ' #General ', 'Everyone '), 'the same once stored').toBeNull()
    expect(channelEdit(general, 'all hands', 'Everyone')).toEqual({
      op: { type: 'UpdateChannel', id: uid(GENERAL), name: 'all-hands', topic: 'Everyone' },
    })
    expect(channelEdit(general, 'general', '')).toEqual({
      op: { type: 'UpdateChannel', id: uid(GENERAL), name: 'general', topic: '' },
    })
    expect(channelEdit(general, '', 'Everyone')).toEqual({ field: 'name', error: 'A channel needs a name.' })
    expect(channelEdit(general, 'general', 'y'.repeat(MAX_TOPIC + 1))).toMatchObject({ field: 'topic' })
  })
})

describe('a direct message', () => {
  it('opens the one there is, or makes one', () => {
    const snap = chatWorld(OWNER)
    expect(dmOpening(snap, uid(MEMBER), NEW)).toEqual({ channel: uid(DM_OWNER_MEMBER), op: null })
    expect(dmOpening(snap, uid(GUEST), NEW)).toEqual({
      channel: NEW,
      op: { type: 'OpenDm', id: NEW, user: uid(GUEST) },
    })
  })
})

describe('a direct message on its way', () => {
  /** `snap` with a direct message between the owner and the guest, made as `n`. */
  function withDm(snap: Snapshot, n: number): Snapshot {
    const next = structuredClone(snap)
    next.channels[uid(n)] = channel(n, 'dm', '', null, OWNER)
    next.channel_members.push({ channel_id: uid(n), user_id: uid(OWNER) }, { channel_id: uid(n), user_id: uid(GUEST) })
    return next
  }

  it('waits for the server, opens the one the other person started meanwhile, or goes when refused', () => {
    const before = chatWorld(OWNER)
    const opening = { user: uid(GUEST), made: uid(900) }
    const shown = withDm(before, 900)
    expect(followDm(opening, shown, before), 'shown at once, not in the server’s copy yet').toEqual({ kind: 'wait' })
    expect(followDm(opening, shown, shown)).toEqual({ kind: 'done' })
    expect(followDm(opening, shown, null)).toEqual({ kind: 'wait' })
    // The guest started one at the same moment: the server answered with theirs.
    const theirs = withDm(before, 901)
    expect(followDm(opening, theirs, theirs)).toEqual({ kind: 'moved', channel: uid(901) })
    expect(followDm(opening, before, before), 'refused, and taken back').toEqual({ kind: 'gone' })
  })
})

describe('chat’s dialogs', () => {
  it('stay while what they are about is there and the person may still do what they do', () => {
    const owner = chatWorld(OWNER)
    expect(chatDialogStays(owner, { kind: 'new-channel' })).toBe(true)
    expect(chatDialogStays(chatWorld(GUEST), { kind: 'new-channel' }), 'someone made a guest').toBe(false)
    expect(chatDialogStays(chatWorld(GUEST), { kind: 'new-dm' })).toBe(true)
    expect(chatDialogStays(owner, { kind: 'channel-members', channel: uid(LEADS) })).toBe(true)
    expect(chatDialogStays(owner, { kind: 'channel-members', channel: uid(GENERAL) })).toBe(false)
    expect(chatDialogStays(chatWorld(VIEWER), { kind: 'channel-members', channel: uid(LEADS) }), 'not in it').toBe(
      false,
    )
    expect(chatDialogStays(owner, { kind: 'edit-channel', channel: uid(LEADS) })).toBe(true)
    expect(chatDialogStays(chatWorld(MEMBER), { kind: 'edit-channel', channel: uid(LEADS) }), 'not its maker').toBe(
      false,
    )
    expect(chatDialogStays(owner, { kind: 'edit-channel', channel: uid(999) }), 'gone').toBe(false)
    expect(chatDialogStays(owner, { kind: 'palette' }), 'not chat’s').toBe(true)
  })
})

describe('a private channel’s people', () => {
  it('by name, the deactivated too, and only the people in it', () => {
    const snap = chatWorld(OWNER)
    snap.people[uid(8)] = person(8, 'Ada Early', 'member')
    snap.people[uid(MEMBER)]!.deactivated = true
    snap.channel_members.push({ channel_id: uid(LEADS), user_id: uid(8) })
    expect(channelPeople(snap, uid(LEADS)).map((p) => p.name)).toEqual(['Ada Early', 'Maya Owner', 'Omar Member'])
    expect(channelPeople(snap, uid(GENERAL)), 'a public channel has no list').toEqual([])
  })
})
