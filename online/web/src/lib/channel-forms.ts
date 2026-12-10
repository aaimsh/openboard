// The chat dialogs' rules (the prototype's new-channel, new-dm and chan-members overlays, M4's chat
// sheets): what a new channel or a channel's new name and topic send, or which field is wrong and
// why; where a direct message with someone opens, and where the page goes while a new one is on its
// way; a private channel's people; and when a dialog closes because what it is about went.
import type { Overlay } from './overlay'
import { canEditChannel, canMakeChannels, channelById, channelMembers, dmCandidates, dmWith } from './state/chat'
import { channelName, topic as topicText } from './state/chat-rules'
import { Invalid } from './state/invalid'
import type { Op } from './state/ops'
import { members as everyone } from './state/query'
import type { ChannelRecord } from './types/ChannelRecord'
import type { PersonRecord } from './types/PersonRecord'
import type { Snapshot } from './types/Snapshot'

/** What a field holds that the server would refuse, and why. */
export interface FieldError {
  field: 'name' | 'topic'
  error: string
}

function fieldError(e: Invalid): FieldError {
  return { field: e.field === 'topic' ? 'topic' : 'name', error: e.message }
}

export interface ChannelForm {
  name: string
  topic: string
  private: boolean
  /** The people ticked, for a private channel. */
  members: readonly string[]
}

/** The new channel, made with `id`: public, or private with the people ticked who can still be
 * asked in (the maker is in it too). Or the field the server would refuse, and why. */
export function newChannel(snap: Snapshot, form: ChannelForm, id: string): { op: Op } | FieldError {
  const name = channelName(form.name)
  if (name instanceof Invalid) return fieldError(name)
  const topic = topicText(form.topic)
  if (topic instanceof Invalid) return fieldError(topic)
  const members = form.private
    ? dmCandidates(snap)
        .filter((p) => form.members.includes(p.id))
        .map((p) => p.id)
    : []
  const kind = form.private ? 'private' : 'public'
  return { op: { type: 'CreateChannel', channel: { id, kind, name, topic, members } } }
}

/** Saving a channel's name and topic: the change; null when they are what it has already; or the
 * field the server would refuse, and why. */
export function channelEdit(channel: ChannelRecord, name: string, topic: string): { op: Op } | FieldError | null {
  const named = channelName(name)
  if (named instanceof Invalid) return fieldError(named)
  const about = topicText(topic)
  if (about instanceof Invalid) return fieldError(about)
  if (named === channel.name && about === channel.topic) return null
  return { op: { type: 'UpdateChannel', id: channel.id, name: named, topic: about } }
}

/** Where a direct message with `user` opens: the one there is, or one made now with `id` (`op`). */
export function dmOpening(snap: Snapshot, user: string, id: string): { channel: string; op: Op | null } {
  const there = dmWith(snap, user)
  return there === undefined ? { channel: id, op: { type: 'OpenDm', id, user } } : { channel: there.id, op: null }
}

/** A direct message started here and not in the server's copy yet: whom it is with, and the id
 * made for it. */
export interface OpeningDm {
  user: string
  made: string
}

/** Where a direct message on its way stands after a change: still on its way; there; there under
 * another id, because the other person started one at the same moment and the server answered with
 * theirs (the page moves to it); or refused and taken back (the toast says why). */
export type DmFollow = { kind: 'wait' } | { kind: 'done' } | { kind: 'moved'; channel: string } | { kind: 'gone' }

export function followDm(opening: OpeningDm, shown: Snapshot, replica: Snapshot | null): DmFollow {
  const dm = dmWith(shown, opening.user)
  if (dm === undefined) return { kind: 'gone' }
  if (dm.id !== opening.made) return { kind: 'moved', channel: dm.id }
  return replica !== null && Object.hasOwn(replica.channels, opening.made) ? { kind: 'done' } : { kind: 'wait' }
}

/** Whether a chat dialog stays open: what it is about is still there, and the person may still do
 * what it does (someone made them a guest, took them out of the channel, or deleted it). */
export function chatDialogStays(snap: Snapshot, overlay: Overlay): boolean {
  switch (overlay.kind) {
    case 'new-channel':
      return canMakeChannels(snap)
    case 'channel-members':
      return channelById(snap, overlay.channel)?.kind === 'private'
    case 'edit-channel':
      return canEditChannel(snap, overlay.channel)
    default:
      return true
  }
}

/** The people in a private channel, by name. */
export function channelPeople(snap: Snapshot, channel: string): PersonRecord[] {
  const inside = channelMembers(snap, channel)
  return everyone(snap).filter((p) => inside.includes(p.id))
}
