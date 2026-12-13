// Chat's rules (ob_shared::chat): channel names and topics, message text, and the mentions in it.
//
// A message stores its mentions as text, so it reads the same everywhere it is shown:
// - a person: `@[Maya Chen](user:<uuid>)`; the page shows "@Maya Chen";
// - a work item: `@WEB-14`; the page shows its kind, id and title to people who can see it, and
//   "@Hidden work item" to others;
// - a page: `@[Release checklist](doc:<uuid>)`.
//
// Mentions inside code (a fenced block or a `code span`) are code, not mentions. Offsets here are
// JavaScript's, in UTF-16 units where Rust's are bytes; the tests compare the text a mention
// covers, which is the same either way.
import { Invalid } from './invalid'
import { isSpace, trim, trimEnd, trimStart, words } from './text'

export const MAX_CHANNEL_NAME = 80
export const MAX_TOPIC = 250
export const MAX_MESSAGE = 20_000

/** Characters, as Rust counts them (code points). */
function length(text: string): number {
  let n = 0
  for (const _ of text) n++
  return n
}

/** A channel's name as stored: trimmed, without a leading `#`, lower case, spaces as dashes. */
export function channelName(value: string): string | Invalid {
  const name = words(trim(trim(value).replace(/^#+/, '')))
    .join('-')
    .toLowerCase()
  if (name === '') return new Invalid('A channel needs a name.', 'name')
  if (length(name) > MAX_CHANNEL_NAME) {
    return new Invalid(`A channel name has at most ${MAX_CHANNEL_NAME} characters.`, 'name')
  }
  return name
}

export function topic(value: string): string | Invalid {
  const text = trim(value)
  if (length(text) > MAX_TOPIC) return new Invalid(`A topic has at most ${MAX_TOPIC} characters.`, 'topic')
  return text
}

/** A message's text as stored: not empty, trailing space trimmed, at most `MAX_MESSAGE`
 * characters. Leading spaces stay (an indented code line). */
export function messageBody(value: string): string | Invalid {
  const body = trimEnd(value)
  if (trim(body) === '') return new Invalid("A message can't be empty.", 'body')
  if (length(body) > MAX_MESSAGE) return new Invalid(`A message has at most ${MAX_MESSAGE} characters.`, 'body')
  return body
}

export type Mention =
  | { kind: 'person'; id: string; name: string }
  | { kind: 'task'; key: string; number: number }
  | { kind: 'doc'; id: string; title: string }
  /** A file put in the workspace: an image shown in the text (`image:`), or a file linked to. */
  | { kind: 'file'; id: string; name: string; image: boolean }

/** A mention and where it sits in the text: from `start` up to `end`. */
export interface Found {
  start: number
  end: number
  mention: Mention
}

/** The mentions in a message, in order, outside code. */
export function scan(text: string): Found[] {
  const out: Found[] = []
  for (const [start, piece] of outsideCode(text)) scanPlain(piece, start, out)
  return out
}

/** The people a message mentions, each once, in order. */
export function mentionedPeople(text: string): string[] {
  const out: string[] = []
  for (const { mention } of scan(text)) {
    if (mention.kind === 'person' && !out.includes(mention.id)) out.push(mention.id)
  }
  return out
}

/** The text as people read it, mentions shown by their names (`@Lina Haddad`), for search: the
 * markup around a mention is not something anyone typed. */
export function plainText(text: string): string {
  let out = ''
  let at = 0
  for (const found of scan(text)) {
    out += text.slice(at, found.start)
    const m = found.mention
    out +=
      m.kind === 'person'
        ? `@${m.name}`
        : m.kind === 'doc'
          ? `@${m.title}`
          : m.kind === 'file'
            ? m.name
            : text.slice(found.start, found.end)
    at = found.end
  }
  return out + text.slice(at)
}

/** The text to insert for a person mention. */
export function personMention(id: string, name: string): string {
  return `@[${linkText(name)}](user:${id})`
}

/** The text to insert for a page mention. */
export function docMention(id: string, title: string): string {
  return `@[${linkText(title)}](doc:${id})`
}

/** The text to insert for a file: shown in the text when it is an image, else linked to. */
export function fileMention(id: string, name: string, image: boolean): string {
  return `@[${linkText(name)}](${image ? 'image' : 'file'}:${id})`
}

/** A person or page mention as the composer shows it, by name (`@Maya Chen`), and as it is
 * stored (`@[Maya Chen](user:<uuid>)`). */
export interface Named {
  shown: string
  stored: string
}

export function namedPerson(id: string, name: string): Named {
  return { shown: `@${linkText(name)}`, stored: personMention(id, name) }
}

export function namedPage(id: string, title: string): Named {
  return { shown: `@${linkText(title)}`, stored: docMention(id, title) }
}

/** A message as the composer shows it, to edit: person and page mentions by their names, with
 * what each name stands for. */
export function readable(text: string): [string, Named[]] {
  let out = ''
  const named: Named[] = []
  let at = 0
  for (const found of scan(text)) {
    const m = found.mention
    if (m.kind === 'task' || m.kind === 'file') continue
    const n = m.kind === 'person' ? namedPerson(m.id, m.name) : namedPage(m.id, m.title)
    out += text.slice(at, found.start) + n.shown
    at = found.end
    if (!named.some((x) => x.shown === n.shown && x.stored === n.stored)) named.push(n)
  }
  return [out + text.slice(at), named]
}

/** The composer's text as stored: each name in `named` written after `@` (outside code, and not
 * running on into a letter or digit) becomes its mention. When two share a name, the one picked
 * last wins. A name typed by hand, not picked, stays text. */
export function storable(text: string, named: readonly Named[]): string {
  // Longest first, so "@Sam Lee" isn't taken for "@Sam". (Rust sorts by bytes, here by UTF-16
  // units: only names of which one starts the other can both fit at a place, and those order
  // alike either way.)
  // Typing a long page asks this at each key: without a name or an `@`, nothing changes.
  if (named.length === 0 || !text.includes('@')) return text
  const order = [...named].reverse().sort((a, b) => b.shown.length - a.shown.length)
  let out = ''
  let at = 0
  for (const [start, piece] of outsideCode(text)) {
    let i = piece.indexOf('@')
    while (i !== -1) {
      const hit = startsWord(piece, i)
        ? order.find((n) => piece.startsWith(n.shown, i) && !wordChar(charAt(piece, i + n.shown.length)))
        : undefined
      if (hit === undefined) {
        i = piece.indexOf('@', i + 1)
        continue
      }
      out += text.slice(at, start + i) + hit.stored
      at = start + i + hit.shown.length
      i = piece.indexOf('@', i + hit.shown.length)
    }
  }
  return out + text.slice(at)
}

/** What the caret is typing after `@`, if it is typing a mention: where the `@` is and the words
 * after it, which have no space yet. */
export function mentionQuery(text: string, caret: number): [number, string] | null {
  if (caret > text.length) return null
  const before = text.slice(0, caret)
  const at = before.lastIndexOf('@')
  if (at < 0) return null
  const query = before.slice(at + 1)
  for (const c of query) if (isSpace(c) || c === '@') return null
  return startsWord(before, at) ? [at, query] : null
}

/** The text after picking: the `@query` before the caret replaced by `insert` and a space, and
 * where the caret goes. */
export function complete(text: string, at: number, caret: number, insert: string): [string, number] {
  const head = `${text.slice(0, at)}${insert} `
  return [head + text.slice(caret), head.length]
}

/** A work item's id at the start of `s` (`WEB-14`): its length, key and number. */
export function taskRef(s: string): [number, string, number] | null {
  let keyLength = 0
  while (keyLength < s.length && /[A-Z0-9]/.test(s[keyLength]!)) keyLength++
  if (keyLength === 0 || keyLength > 5 || !/[A-Z]/.test(s[0]!) || s[keyLength] !== '-') return null
  let digits = 0
  while (keyLength + 1 + digits < s.length && /[0-9]/.test(s[keyLength + 1 + digits]!)) digits++
  if (digits === 0 || digits > 9) return null
  const end = keyLength + 1 + digits
  if (wordChar(charAt(s, end))) return null
  return [end, s.slice(0, keyLength), Number(s.slice(keyLength + 1, end))]
}

// --- Helpers ---

/** `char::is_alphanumeric`, or `_`: what a mention can't run into. */
function wordChar(char: string | undefined): boolean {
  return char !== undefined && (char === '_' || /^[\p{Alphabetic}\p{N}]$/u.test(char))
}

/** The character starting at `i`, if any. */
function charAt(text: string, i: number): string | undefined {
  const code = text.codePointAt(i)
  return code === undefined ? undefined : String.fromCodePoint(code)
}

/** The character ending at `i`, if any. */
function charBefore(text: string, i: number): string | undefined {
  if (i <= 0) return undefined
  const low = text.charCodeAt(i - 1)
  if (low >= 0xdc00 && low <= 0xdfff && i >= 2) {
    const high = text.charCodeAt(i - 2)
    if (high >= 0xd800 && high <= 0xdbff) return text.slice(i - 2, i)
  }
  return text[i - 1]
}

/** Whether position `i` of `text` starts a word: an `@` there starts a mention, an id there is an
 * id (not inside a word, as in an email address). */
export function startsWord(text: string, i: number): boolean {
  return !wordChar(charBefore(text, i))
}

/** Brackets would end the link text early, so they are left out. */
function linkText(text: string): string {
  return text.replace(/[[\]]/g, '')
}

/** The parts of the text outside fenced code blocks and code spans, with their offsets. */
function outsideCode(text: string): [number, string][] {
  const out: [number, string][] = []
  let inFence = false
  // Each line with its `\n`; a long page has many, so they are found, not split off.
  for (let start = 0; start < text.length; ) {
    const end = text.indexOf('\n', start)
    const offset = end === -1 ? text.length : end + 1
    const line = text.slice(start, offset)
    if (trimStart(line).startsWith('```')) {
      inFence = !inFence
    } else if (!inFence) {
      // Code spans: text between backticks on one line.
      let rest = start
      let inside = false
      for (let i = line.indexOf('`'); i !== -1; i = line.indexOf('`', i + 1)) {
        if (!inside && i > rest - start) out.push([rest, text.slice(rest, start + i)])
        inside = !inside
        rest = start + i + 1
      }
      // After the last backtick: text, whether it closed a span or (unclosed) is just a character.
      if (rest < offset) out.push([rest, text.slice(rest, offset)])
    }
    start = offset
  }
  return out
}

function scanPlain(piece: string, base: number, out: Found[]): void {
  let i = 0
  while (i < piece.length) {
    if (piece[i] !== '@' || !startsWord(piece, i)) {
      i++
      continue
    }
    const rest = piece.slice(i)
    const hit = linkMention(rest) ?? taskMention(rest)
    if (hit === null) {
      i++
      continue
    }
    const [length, mention] = hit
    out.push({ start: base + i, end: base + i + length, mention })
    i += length
  }
}

/** `@[text](user:<uuid>)`, `@[text](doc:<uuid>)`, `@[name](image:<uuid>)` or `@[name](file:<uuid>)`. */
function linkMention(s: string): [number, Mention] | null {
  if (!s.startsWith('@[')) return null
  const rest = s.slice(2)
  const close = rest.indexOf(']')
  if (close < 0) return null
  const label = rest.slice(0, close)
  if (label.includes('\n') || rest[close + 1] !== '(') return null
  const after = rest.slice(close + 2)
  const end = after.indexOf(')')
  if (end < 0) return null
  const target = after.slice(0, end)
  const length = 2 + close + 2 + end + 1
  if (target.startsWith('user:')) {
    const id = parseUuid(target.slice('user:'.length))
    return id === null ? null : [length, { kind: 'person', id, name: label }]
  }
  if (target.startsWith('doc:')) {
    const id = parseUuid(target.slice('doc:'.length))
    return id === null ? null : [length, { kind: 'doc', id, title: label }]
  }
  for (const scheme of ['image', 'file'] as const) {
    if (target.startsWith(`${scheme}:`)) {
      const id = parseUuid(target.slice(scheme.length + 1))
      return id === null ? null : [length, { kind: 'file', id, name: label, image: scheme === 'image' }]
    }
  }
  return null
}

/** `@KEY-N`: a project key (`[A-Z][A-Z0-9]{0,4}`), a dash and a number, not followed by a letter
 * or digit. */
function taskMention(s: string): [number, Mention] | null {
  const ref = taskRef(s.slice(1))
  return ref === null ? null : [ref[0] + 1, { kind: 'task', key: ref[1], number: ref[2] }]
}

/** An id in any of the ways `Uuid::parse_str` reads one (plain hex, hyphenated, in braces, or as
 * a URN, in either case), written the one way the server writes ids; null if it isn't one. */
export function parseUuid(text: string): string | null {
  let hex: string
  if (text.length === 32) hex = text
  else {
    let s = text
    if (s.length === 38 && s.startsWith('{') && s.endsWith('}')) s = s.slice(1, -1)
    else if (s.length === 45 && s.slice(0, 9).toLowerCase() === 'urn:uuid:') s = s.slice(9)
    if (s.length !== 36 || s[8] !== '-' || s[13] !== '-' || s[18] !== '-' || s[23] !== '-') return null
    hex = s.slice(0, 8) + s.slice(9, 13) + s.slice(14, 18) + s.slice(19, 23) + s.slice(24)
  }
  if (!/^[0-9a-fA-F]{32}$/.test(hex)) return null
  const h = hex.toLowerCase()
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`
}
