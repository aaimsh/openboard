// The Rust tests of ob_shared::chat, ported, and the Rust rules' answers to the cases in
// tests/spec/chat.json.
import { describe, expect, it } from 'vitest'
import spec from '../../../tests/spec/chat.json'
import {
  MAX_CHANNEL_NAME,
  MAX_MESSAGE,
  channelName,
  complete,
  docMention,
  mentionQuery,
  mentionedPeople,
  messageBody,
  namedPage,
  namedPerson,
  personMention,
  plainText,
  readable,
  scan,
  storable,
  topic,
  type Mention,
} from './chat-rules'
import { uid } from './fixtures'
import { Invalid } from './invalid'

const ok = (value: string | Invalid) => (value instanceof Invalid ? null : value)
/** What a mention covers, and what it is, as the spec writes them. */
const found = (text: string) => scan(text).map((f) => [text.slice(f.start, f.end), f.mention] as const)

describe('chat rules', () => {
  it('channel names are trimmed, lower case and dashed', () => {
    expect(channelName('  Design Review ')).toBe('design-review')
    expect(channelName('#general')).toBe('general')
    expect(channelName('فريق   التصميم')).toBe('فريق-التصميم')
    expect(channelName('   ')).toBeInstanceOf(Invalid)
    expect(channelName('#')).toEqual(new Invalid('A channel needs a name.', 'name'))
    expect(ok(channelName('a'.repeat(MAX_CHANNEL_NAME)))).not.toBeNull()
    expect(channelName('a'.repeat(MAX_CHANNEL_NAME + 1))).toBeInstanceOf(Invalid)
  })

  it('a message has text and keeps its indentation', () => {
    expect(messageBody('  \n ')).toBeInstanceOf(Invalid)
    expect(messageBody('    let x = 1;\n')).toBe('    let x = 1;')
    expect(messageBody('مرحبا  ')).toBe('مرحبا')
    expect(messageBody('x'.repeat(MAX_MESSAGE + 1))).toEqual(
      new Invalid(`A message has at most ${MAX_MESSAGE} characters.`, 'body'),
    )
    // Characters, not UTF-16 units: an emoji is one.
    expect(ok(messageBody('🙂'.repeat(MAX_MESSAGE)))).not.toBeNull()
  })

  it('search reads mentions by their names', () => {
    const text =
      `${personMention(uid(1), 'Lina Haddad')} see @WEB-14 and ${docMention(uid(2), 'خطة الإطلاق')} ` +
      `\`@[x](user:${uid(3)})\``
    expect(plainText(text)).toBe(`@Lina Haddad see @WEB-14 and @خطة الإطلاق \`@[x](user:${uid(3)})\``)
    expect(plainText('no mentions')).toBe('no mentions')
  })

  it('mentions of people, work items and pages are found with their place', () => {
    const maya = uid(7)
    const page = uid(9)
    const text = `${personMention(maya, 'Maya Chen')} can you look at @WEB-14 and ${docMention(page, 'Release [v2]')}?`
    expect(found(text)).toEqual([
      [personMention(maya, 'Maya Chen'), { kind: 'person', id: maya, name: 'Maya Chen' }],
      ['@WEB-14', { kind: 'task', key: 'WEB', number: 14 }],
      [docMention(page, 'Release v2'), { kind: 'doc', id: page, title: 'Release v2' }],
    ])
    expect(mentionedPeople(text)).toEqual([maya])
  })

  it('Arabic names and the text around mentions keep their offsets', () => {
    const noura = uid(3)
    const text = `شكراً يا ${personMention(noura, 'نورة العتيبي')} وانظر @HOME-13.`
    const all = found(text)
    expect(all).toHaveLength(2)
    expect(all[0]![1]).toEqual({ kind: 'person', id: noura, name: 'نورة العتيبي' })
    expect(all[1]![0]).toBe('@HOME-13')
  })

  it('what only looks like a mention is not one', () => {
    // An email, a lower-case key, a key that runs on, a bad id, an unknown kind of link.
    for (const text of [
      'write to rami@WEB-14.example',
      '@web-14',
      '@WEB-14x',
      '@WEBSITE-1',
      '@[Maya](user:not-a-uuid)',
      '@[Maya](mailto:maya@acme.test)',
      `[Maya](user:${uid(7)})`,
    ]) {
      expect(scan(text), text).toEqual([])
    }
    expect(scan('(@OB-7)'), 'punctuation around a mention is fine').toHaveLength(1)
  })

  it('mentions in code are code', () => {
    const maya = personMention(uid(7), 'Maya')
    const text = `\`\`\`\n${maya} @WEB-1\n\`\`\`\nsee \`@WEB-2\` and @WEB-3 ${maya}`
    const all = found(text)
    expect(all).toHaveLength(2)
    expect(all[0]![1]).toEqual({ kind: 'task', key: 'WEB', number: 3 })
    expect(all[1]![0]).toBe(maya)
    // An unclosed backtick is just a character.
    expect(scan('it`s @WEB-4')).toHaveLength(1)
  })

  it('the composer shows mentions by name and stores them with their ids', () => {
    const [maya, sam1, sam2, page] = [uid(7), uid(8), uid(9), uid(10)]
    const named = [namedPerson(maya, 'Maya Chen'), namedPerson(sam1, 'Sam'), namedPage(page, 'خطة')]
    const text = '@Maya Chen and @Sam, see @خطة and @WEB-2. Not @Maya Chenko, `@Sam`, or sam@Sam.'
    const stored = storable(text, named)
    expect(stored).toBe(
      `${personMention(maya, 'Maya Chen')} and ${personMention(sam1, 'Sam')}, see ${docMention(page, 'خطة')} and ` +
        '@WEB-2. Not @Maya Chenko, `@Sam`, or sam@Sam.',
    )
    // Back to the composer to edit: the same text, the same names.
    expect(readable(stored)).toEqual([text, named])
    // The longest name wins; of two with one name, the one picked last.
    const both = [namedPerson(sam1, 'Sam'), namedPerson(sam2, 'Sam Lee'), namedPerson(sam2, 'Sam')]
    expect(storable('@Sam Lee @Sam', both)).toBe(`${personMention(sam2, 'Sam Lee')} ${personMention(sam2, 'Sam')}`)
    expect(storable('@Maya Chen', []), 'a name typed, not picked, is text').toBe('@Maya Chen')
    const work = [namedPerson(maya, 'Ana @Work'), namedPerson(sam1, 'Work')]
    expect(storable('@Ana @Work', work), 'a mention is not read again for names inside it').toBe(
      personMention(maya, 'Ana @Work'),
    )
    expect(storable('```\n@Maya Chen\n``` @Maya Chen\n@Maya Chen', named), 'code, its fences included').toBe(
      `\`\`\`\n@Maya Chen\n\`\`\` @Maya Chen\n${personMention(maya, 'Maya Chen')}`,
    )
  })

  it('typing after an at sign asks for suggestions until a space', () => {
    expect(mentionQuery('hi @ma', 6)).toEqual([3, 'ma'])
    expect(mentionQuery('hi @', 4)).toEqual([3, ''])
    expect(mentionQuery('hi @مها', 'hi @مها'.length)).toEqual([3, 'مها'])
    expect(mentionQuery('hi @ma x', 8), 'a space ends it').toBeNull()
    expect(mentionQuery('mail rami@acme', 14), "an email address isn't a mention").toBeNull()
    expect(mentionQuery('@ma', 2), 'only what is before the caret').toEqual([0, 'm'])
    expect(mentionQuery('x', 9)).toBeNull()
    expect(complete('hi @ma there', 3, 6, '@Maya Chen')).toEqual(['hi @Maya Chen  there', 14])
  })

  it('link text drops brackets so the mention stays whole', () => {
    expect(scan(personMention(uid(1), 'A [team] lead'))[0]!.mention).toEqual({
      kind: 'person',
      id: uid(1),
      name: 'A team lead',
    })
  })
})

describe('chat rules, as the Rust rules answer', () => {
  /** A mention as the spec writes it. */
  const written = (m: Mention) =>
    m.kind === 'person'
      ? { person: m.id, name: m.name }
      : m.kind === 'task'
        ? { task: m.key, number: m.number }
        : m.kind === 'doc'
          ? { doc: m.id, title: m.title }
          : { file: m.id, name: m.name, image: m.image }

  it('names, topics and messages', () => {
    for (const [name, stored] of spec.names) expect(ok(channelName(name!)), JSON.stringify(name)).toBe(stored)
    for (const [text, stored] of spec.topics) expect(ok(topic(text!)), JSON.stringify(text)).toBe(stored)
    for (const [text, stored] of spec.bodies) expect(ok(messageBody(text!)), JSON.stringify(text)).toBe(stored)
  })

  it('the mentions in text, and the text as search reads it', () => {
    for (const [text, mentions, plain] of spec.scans as [string, [string, unknown][], string][]) {
      expect(
        found(text).map(([covers, m]) => [covers, written(m)]),
        text,
      ).toEqual(mentions)
      expect(plainText(text), text).toBe(plain)
    }
    expect(spec.scans.length).toBeGreaterThan(20)
  })

  it('the composer: mentions by name, stored with their ids', () => {
    for (const [text, shown, named] of spec.readable as [string, string, [string, string][]][]) {
      const [s, n] = readable(text)
      expect([s, n.map((x) => [x.shown, x.stored])], text).toEqual([shown, named])
    }
    const named = (spec.named as [string, string][]).map(([shown, stored]) => ({ shown, stored }))
    for (const [text, stored] of spec.storable) expect(storable(text!, named), text).toBe(stored)
  })

  it('what `@` is typing', () => {
    for (const [before, answer] of spec.queries as [string, [string, string] | null][]) {
      const q = mentionQuery(before, before.length)
      expect(q === null ? null : [before.slice(0, q[0]), q[1]], JSON.stringify(before)).toEqual(answer)
    }
  })
})
