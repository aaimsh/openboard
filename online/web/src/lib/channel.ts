// The channel page's rules (the prototype's channelView, M4's channel pane): the composer's words,
// which key sends, what a message sends, when what is shown counts as read, and how the list of
// messages follows its changes.
import { channelTitle, dmOther, firstNew, type ShownMessage } from './state/chat'
import { messageBody, storable, type Named } from './state/chat-rules'
import { Invalid } from './state/invalid'
import { trim } from './state/text'
import type { ChannelRecord } from './types/ChannelRecord'
import type { Snapshot } from './types/Snapshot'

/** How near the top of the list, in pixels, the page before it is asked for. */
export const OLDER_WITHIN = 400

/** The composer's placeholder, as the prototype words it, but naming only what `@` offers: pages
 * join people and work items in W4, with the pages themselves (the prototype's "and pages"). */
export function placeholder(snap: Snapshot, channel: ChannelRecord, canPost: boolean): string {
  if (!canPost) return 'Read-only'
  const to = channel.kind === 'dm' ? channelTitle(snap, channel) : `#${channel.name}`
  return `Message ${to} · @ mentions people and work items · Enter to send`
}

/** Where the New line goes: above the first message after `mark` by someone else (`firstNew`), but
 * only once what comes before that message is here too. At the top of a page with earlier ones still
 * to come, that message may not be the first new one, so the line waits for them. */
export function newLineAt(
  messages: readonly ShownMessage[],
  mark: number,
  me: string,
  hasOlder: boolean,
): string | null {
  const first = firstNew(messages, mark, me)
  return first !== null && hasOlder && messages[0]!.record.id === first ? null : first
}

/** What the top of the list says once the channel's first message is here. */
export function startText(snap: Snapshot, channel: ChannelRecord): string {
  if (channel.kind !== 'dm') return `This is the start of #${channel.name}.`
  const other = dmOther(snap, channel.id)
  return other === undefined
    ? 'This is the start of this conversation.'
    : `This is the start of your messages with ${other.name}.`
}

type Press = Pick<KeyboardEvent, 'key' | 'shiftKey' | 'altKey' | 'ctrlKey' | 'metaKey' | 'isComposing'>

/** Whether a key press in the composer sends: Enter alone, and not while an input method is still
 * composing a word. Shift+Enter starts a new line. */
export function sends(e: Press): boolean {
  return e.key === 'Enter' && !e.shiftKey && !e.altKey && !e.ctrlKey && !e.metaKey && !e.isComposing
}

/** What the composer's text sends: nothing for blank text; else the message as the server stores it
 * (the names picked as their mentions, trailing space trimmed), or why the server would refuse it,
 * while the composer keeps the text. */
export function outgoing(text: string, named: readonly Named[]): string | Invalid | null {
  return trim(text) === '' ? null : messageBody(storable(text, named))
}

/** Why an emptied message can't be saved: deleting is its own button. */
export const EMPTY_EDIT = "A message can't be empty. To remove it, delete it."

/** What saving an edit sends: the message as the server stores it, with the names in it as their
 * mentions; null when that is what it says already; or why it can't be saved, while the box keeps
 * the text. */
export function editedBody(text: string, named: readonly Named[], before: string): string | Invalid | null {
  if (trim(text) === '') return new Invalid(EMPTY_EDIT, 'body')
  const body = messageBody(storable(text, named))
  return body instanceof Invalid || body !== before ? body : null
}

/** Up to where the open channel is read now, if that moves its read mark: what is shown counts as
 * read while the person can see it (`seen`: the page is in front, live, nothing open over it) and
 * the channel's newest page has come. */
export function readUpTo(
  snap: Snapshot,
  channel: string,
  newest: number,
  loaded: boolean,
  seen: boolean,
): number | null {
  if (!seen || !loaded || !Object.hasOwn(snap.reads, channel)) return null
  return newest > snap.reads[channel]!.last_read_seq ? newest : null
}

/** Whether the list changed only at its start (an older page came): what is in sight then stays in
 * place, measured from the end. */
export function changedAtStart(before: readonly ShownMessage[], after: readonly ShownMessage[]): boolean {
  const [first, last] = [before[0], before.at(-1)]
  return (
    first !== undefined &&
    after.length !== before.length &&
    after[0]?.record.id !== first.record.id &&
    after.at(-1)?.record.id === last!.record.id
  )
}

/** Whether a list scrolled to `offset` shows its end, give or take the fraction of a pixel that
 * zoom leaves. */
export function atEnd(offset: number, viewport: number, size: number): boolean {
  return offset + viewport >= size - 1.5
}
