import { describe, expect, it } from 'vitest'
import {
  atEnd,
  changedAtStart,
  editedBody,
  EMPTY_EDIT,
  newLineAt,
  outgoing,
  placeholder,
  readUpTo,
  sends,
  startText,
} from './channel'
import type { ShownMessage } from './state/chat'
import {
  DM_OWNER_MEMBER,
  GENERAL,
  LEADS,
  MEMBER,
  OWNER,
  WEB_CHANNEL,
  chatWorld,
  message,
  uid,
} from './state/fixtures'
import { Invalid } from './state/invalid'
import { MAX_MESSAGE, namedPerson, personMention, readable } from './state/chat-rules'

const shown = (...seqs: number[]): ShownMessage[] =>
  seqs.map((seq) => ({ record: message(GENERAL, seq, OWNER, `m${seq}`), sending: false }))

describe('the channel page', () => {
  it('words the composer as the prototype does, offering only what @ offers (pages come in W4)', () => {
    const snap = chatWorld(OWNER)
    const at = (n: number) => snap.channels[uid(n)]!
    const tail = ' · @ mentions people, work items and pages · Enter to send'
    expect(placeholder(snap, at(GENERAL), true)).toBe(`Message #general${tail}`)
    expect(placeholder(snap, at(WEB_CHANNEL), true)).toBe(`Message #web${tail}`)
    expect(placeholder(snap, at(DM_OWNER_MEMBER), true), 'a direct message, by the other person').toBe(
      `Message Omar Member${tail}`,
    )
    expect(placeholder(snap, at(LEADS), false)).toBe('Read-only')
  })

  it('puts the New line above the first new message only once what comes before it is here', () => {
    const others = shown(5, 6, 7)
    expect(newLineAt(others, 5, uid(MEMBER), true)).toBe(others[1]!.record.id)
    expect(newLineAt(others, 5, uid(MEMBER), false)).toBe(others[1]!.record.id)
    expect(newLineAt(others, 4, uid(MEMBER), true), 'earlier messages may be new too').toBeNull()
    expect(newLineAt(others, 4, uid(MEMBER), false), 'the channel starts here').toBe(others[0]!.record.id)
    expect(newLineAt(others, 7, uid(MEMBER), false), 'nothing new').toBeNull()
    expect(newLineAt(others, 4, uid(OWNER), false), 'what this person wrote is not new').toBeNull()
    expect(newLineAt([], 0, uid(MEMBER), true)).toBeNull()
  })

  it('says where the channel starts, once its first message is here', () => {
    const snap = chatWorld(OWNER)
    const at = (n: number) => snap.channels[uid(n)]!
    expect(startText(snap, at(GENERAL))).toBe('This is the start of #general.')
    expect(startText(snap, at(WEB_CHANNEL))).toBe('This is the start of #web.')
    expect(startText(snap, at(DM_OWNER_MEMBER))).toBe('This is the start of your messages with Omar Member.')
    snap.channel_members = snap.channel_members.filter((m) => m.channel_id !== uid(DM_OWNER_MEMBER))
    expect(startText(snap, at(DM_OWNER_MEMBER)), 'the other person unknown').toBe(
      'This is the start of this conversation.',
    )
  })

  it('sends on Enter alone, not while an input method composes', () => {
    const press = { key: 'Enter', shiftKey: false, altKey: false, ctrlKey: false, metaKey: false, isComposing: false }
    expect(sends(press)).toBe(true)
    expect(sends({ ...press, shiftKey: true }), 'a new line').toBe(false)
    expect(sends({ ...press, isComposing: true })).toBe(false)
    expect(sends({ ...press, altKey: true })).toBe(false)
    expect(sends({ ...press, ctrlKey: true })).toBe(false)
    expect(sends({ ...press, metaKey: true })).toBe(false)
    expect(sends({ ...press, key: 'a' })).toBe(false)
  })

  it('sends what the server stores, nothing for blank text, and keeps what it would refuse', () => {
    expect(outgoing('  \n\t ', [])).toBeNull()
    expect(outgoing('  indented code  \n', [])).toBe('  indented code')
    expect(outgoing('مرحبا', [])).toBe('مرحبا')
    const long = outgoing('x'.repeat(MAX_MESSAGE + 1), [])
    expect(long).toBeInstanceOf(Invalid)
    expect((long as Invalid).message).toBe(`A message has at most ${MAX_MESSAGE} characters.`)
    expect(outgoing('x'.repeat(MAX_MESSAGE), [])).toHaveLength(MAX_MESSAGE)
    // A name picked from the suggestions goes as its mention; one typed by hand stays text.
    const omar = namedPerson(uid(MEMBER), 'Omar Member')
    expect(outgoing('Thanks @Omar Member ', [omar])).toBe(`Thanks ${personMention(uid(MEMBER), 'Omar Member')}`)
    expect(outgoing('Thanks @Omar Member', [])).toBe('Thanks @Omar Member')
  })

  it('saves an edit as the server stores it, nothing when it is the same, and not an emptied one', () => {
    const before = `Ask ${personMention(uid(MEMBER), 'Omar Member')} about it`
    const [text, named] = readable(before)
    expect(text).toBe('Ask @Omar Member about it')
    expect(editedBody(text, named, before), 'unchanged').toBeNull()
    expect(editedBody(`${text}  \n`, named, before), 'only trailing space added').toBeNull()
    expect(editedBody(`${text} today`, named, before)).toBe(`${before} today`)
    expect(editedBody(' \n ', named, before)).toEqual(new Invalid(EMPTY_EDIT, 'body'))
    expect((editedBody(' \n ', named, before) as Invalid).message).toBe(
      "A message can't be empty. To remove it, delete it.",
    )
    const long = editedBody('x'.repeat(MAX_MESSAGE + 1), [], before)
    expect((long as Invalid).message).toBe(`A message has at most ${MAX_MESSAGE} characters.`)
  })

  it('reads up to the newest message only while the person can see it and the page has come', () => {
    const snap = chatWorld(MEMBER)
    snap.reads[uid(GENERAL)]!.last_read_seq = 4
    expect(readUpTo(snap, uid(GENERAL), 6, true, true)).toBe(6)
    expect(readUpTo(snap, uid(GENERAL), 6, true, false), 'not seen').toBeNull()
    expect(readUpTo(snap, uid(GENERAL), 6, false, true), 'the newest page has not come').toBeNull()
    expect(readUpTo(snap, uid(GENERAL), 4, true, true), 'read already').toBeNull()
    expect(readUpTo(snap, uid(GENERAL), 3, true, true)).toBeNull()
    expect(readUpTo(snap, uid(9999), 6, true, true), 'a channel without a read state').toBeNull()
  })

  it('keeps what is in sight in place only when an older page came', () => {
    expect(changedAtStart(shown(51, 52, 53), shown(1, 2, 51, 52, 53)), 'an older page').toBe(true)
    expect(changedAtStart(shown(1, 2, 51, 52, 53), shown(51, 52, 53)), 'loaded again: older ones gone').toBe(true)
    expect(changedAtStart(shown(51, 52), shown(51, 52, 53)), 'a new message').toBe(false)
    expect(changedAtStart(shown(51, 52), shown(53, 54)), 'loaded again with new ones').toBe(false)
    expect(changedAtStart(shown(51, 52), shown(51, 52)), 'an edit').toBe(false)
    expect(changedAtStart(shown(51, 52), shown(1, 2, 51, 52, 53)), 'an older page and a new message').toBe(false)
    expect(changedAtStart([], shown(1, 2)), 'the first page').toBe(false)
  })

  it('knows when the list shows its end', () => {
    expect(atEnd(500, 300, 800)).toBe(true)
    expect(atEnd(498.6, 300, 800), 'a fraction of a pixel short').toBe(true)
    expect(atEnd(498, 300, 800)).toBe(false)
    expect(atEnd(0, 300, 200), 'a list shorter than the page').toBe(true)
  })
})
