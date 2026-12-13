// Notes and messages in Markdown, as people read them (the prototype's `md()`, M2's formatted
// notes): headings, emphasis, lists and checklists, quotes, code, tables and links, with each block
// in the direction of its first letter. HTML and images show as their text. Only web and mail
// addresses are links; the app's own open in the app, other sites in a new tab. A work item's id
// (`WEB-12`) leads to it when the reader can see it, and mentions show as chips of what the reader
// can see.
//
// markdown-it is large, so the screens load this module when they first show notes or messages.
import MarkdownIt, { type Env, type MarkdownIt as Markdown, type StateCore, type Token } from 'markdown-it'
import { KIND_COLORS } from './colors'
import { iconHtml } from './icons'
import type { MentionKind } from './page-doc'
import { parseUuid, startsWord } from './state/chat-rules'
import { KIND_TITLES } from './state/model'
import type { TaskKind } from './types/TaskKind'

/** What the reader can see, and where the page is. */
export interface Reader {
  /** The page's origin: links to it open in the app, others in a new tab. */
  origin: string
  /** Where a work item's id leads (`?item=WEB-12`), or null when the reader can't see it. */
  taskLink(ref: string): string | null
  /** The person a mention names, as the reader knows them now; null for someone the reader can't
   * see, who shows by the name the mention was written with. */
  person(id: string): { name: string; me: boolean } | null
  /** The work item a mention names (`@WEB-14`), if the reader can see it. */
  task(key: string, number: number): MentionedTask | null
  /** The page a mention names, if the reader can see it: its title now, and its address. */
  page(id: string): { title: string; href: string } | null
}

/** A work item a mention names, as its chip shows it. */
export interface MentionedTask {
  ref: string
  title: string
  kind: TaskKind
  done: boolean
  href: string
}

// Links to people, pages and files (`user:<id>`, `doc:<id>`, `image:<id>`, `file:<id>`) are read
// too, for mentions; their ids stay
// as written (not percent-encoded), so they read as the server reads them (`ob_shared::chat`).
const MENTION_LINK = /^(user|doc|image|file):(?!\/)/

/** markdown-it reading Markdown as the app does, for the page and for the page's editor
 * (`page-doc.ts`) alike: HTML and images as their text, a line break where a line ends. */
export function markdownIt(): Markdown {
  const md = new MarkdownIt({ html: false, linkify: true, breaks: true, typographer: false })
  md.disable('image')
  // Bare addresses become links only with their scheme, and only web ones (as the prototype's):
  // markdown-it leaves `example.com` alone, and without the `mailto:` scheme `a@example.com` and
  // `mailto:a@example.com` stay text too (validateLink refuses `ftp:` and `//` addresses).
  md.linkify.add('mailto:', null)
  md.validateLink = (url) => /^(https?:|mailto:)/i.test(url) || MENTION_LINK.test(url)
  const normalizeLink = md.normalizeLink.bind(md)
  md.normalizeLink = (url) => (MENTION_LINK.test(url) ? url : normalizeLink(url))
  return md
}

const md = markdownIt()

/** Renders `text`, read by `reader`. */
export function renderMarkdown(text: string, reader: Reader): string {
  return md.render(text, { reader })
}

// --- Long text a block at a time (a page): typing changes one block, so only that block's HTML is
// made again, and only its part of the page drawn again. The text is cut only where markdown-it
// starts a block afresh, so the blocks' HTML, one after another, is the text's. A block keeps its
// HTML while its text stays, and the reader, and the link references the text defines, answer
// what rendering it asked as before. ---

/** A link reference, as markdown-it keeps one: `[label]: href "title"`. */
interface Reference {
  href: string
  title: string
}

/** What markdown-it's blocks do in a part of the text that ends with a blank line, after which a
 * line starts at the margin: fenced code still open carries on past it, to the line that closes its
 * fence; blocks nested past markdown-it's limit carry all the rest of the text, which it no longer
 * reads; nothing else does. Also the link references it defines (a label defined again keeps its
 * first). */
interface Shape {
  carries: { fence: string } | 'all' | null
  references: [string, Reference][]
}

const MAX_NESTING = md.options.maxNesting

function shapeOf(source: string): Shape {
  const env: Env = {}
  const tokens: Token[] = []
  md.block.parse(source, md, env, tokens)
  let lines = 0
  for (let at = source.indexOf('\n'); at !== -1; at = source.indexOf('\n', at + 1)) lines++
  // Fenced code open to the end ran over the blank line the part ends with, where closed code
  // can't end. (A fence is last only outside any other block, which closes after it.)
  const last = tokens.at(-1)
  const open = last?.type === 'fence' && last.map?.[1] === lines
  const carries = tokens.some((t) => t.level >= MAX_NESTING - 1) ? 'all' : open ? { fence: last.markup } : null
  return { carries, references: Object.entries(env.references ?? {}) }
}

/** Line ends and NULs as markdown-it reads them, first of all. */
function normalized(text: string): string {
  return text.replace(/\r\n?/g, '\n').replace(/\0/g, '\uFFFD')
}

const BLANK = /^[ \t]*$/
const INDENTED = /^[ \t]/
/** A line that may be a list item: a bullet or a number, then a space, a tab or the line's end. */
const ITEM = /^(?:[-+*]|[0-9]{1,9}[.)])(?:[ \t]|$)/
/** A line that closes fenced code at the margin, as markdown-it reads one: up to three spaces,
 * three or more backticks or tildes, then only spaces and tabs. (A tab before them makes four
 * columns, which no fence takes.) */
const CLOSING = /^ {0,3}(`{3,}|~{3,})[ \t]*$/

/** Cuts `text` where a block starts after a blank line, unless what comes before carries on past
 * it. A list carries on with an item or an indented line, and indented code with an indented line:
 * the part since the last cut can end with either only if it has an item or an indented line (a
 * list starts with an item, maybe indented up to three spaces; indented code with four). Fenced
 * code and blocks nested too deep tell markdown-it (`shape`); fenced code still open is skipped to
 * the line that closes its fence, as markdown-it closes one at the margin. */
function cut(text: string, shape: (source: string) => Shape): string[] {
  const blocks: string[] = []
  let from = 0
  let blank = false
  let filled = false
  // Whether the part since the last cut has a list item or an indented line.
  let listy = false
  let fence: string | null = null
  for (let at = 0; at < text.length; ) {
    let end = text.indexOf('\n', at)
    if (end === -1) end = text.length
    const line = text.slice(at, end)
    const empty = BLANK.test(line)
    const item = ITEM.test(line)
    const indented = INDENTED.test(line)
    if (fence === null && blank && filled && !empty && !(listy && (item || indented))) {
      const { carries } = shape(text.slice(from, at))
      if (carries === 'all') break
      if (carries === null) {
        blocks.push(text.slice(from, at))
        from = at
        listy = false
      } else fence = carries.fence
    }
    if (fence !== null) {
      const closing = CLOSING.exec(line)
      if (closing !== null && closing[1]![0] === fence[0] && closing[1]!.length >= fence.length) fence = null
      blank = false
    } else if (empty) {
      blank = true
    } else {
      blank = false
      filled = true
      listy ||= item || indented
    }
    at = end + 1
  }
  blocks.push(text.slice(from))
  return blocks
}

/** The blocks `text` is cut into, one after another the text as markdown-it reads it. */
export function splitBlocks(text: string): string[] {
  return cut(normalized(text), shapeOf)
}

/** A block as the page shows it: its HTML, and a key that stays while the HTML does. */
export interface Block {
  key: string
  html: string
}

/** A run of a page's blocks, shown in an element of its own that the browser skips while it is out
 * of sight (`content-visibility`): on a long page, where a key changes one block, the browser then
 * lays out and paints only the runs in sight and the one that changed, not the whole text. */
export interface Chunk {
  /** Stays while the run does, as its blocks change, come and go. */
  key: number
  blocks: readonly Block[]
}

/** How many blocks a run has, about. A run of more than twice as many is cut into runs of as near
 * CHUNK as can be, and two runs side by side with CHUNK blocks or fewer between them are joined. */
export const CHUNK = 16

/** A run being made: its key, and its blocks so far. */
type Run = { key: number; blocks: Block[] }

/** A page's blocks in runs (see `Chunk`) that stay as the text changes, so that a change touches
 * only the runs where it is: a block keeps its run, a block made again (its text changed) takes the
 * run of the block it replaced, and a block added that of the block before it. A run whose blocks
 * all stay is given back as it was, so the page leaves it be. */
export class Chunker {
  #runs: readonly Chunk[] = []
  #keys = 0

  chunk(blocks: readonly Block[]): Chunk[] {
    // The blocks before: each one's run and place.
    const was = new Map<string, { run: number; at: number }>()
    const order: string[] = []
    for (const run of this.#runs) {
      for (const { key } of run.blocks) {
        was.set(key, { run: run.key, at: order.length })
        order.push(key)
      }
    }
    const staying = new Set(blocks.map(({ key }) => key))
    // Each block to its run. A run's blocks stay side by side: one that comes again after another
    // run (its text moved there) goes on under a new key.
    const runs: Run[] = []
    const used = new Set<number>()
    let at = -1 // the place, before, of the last block that stayed or was replaced
    for (const block of blocks) {
      let key: number | undefined
      const kept = was.get(block.key)
      if (kept !== undefined) {
        key = kept.run
        at = kept.at
      } else {
        const replaced = order[at + 1]
        if (replaced !== undefined && !staying.has(replaced)) {
          key = was.get(replaced)!.run
          at += 1
        }
      }
      const last = runs.at(-1)
      key ??= last?.key
      if (last !== undefined && key === last.key) {
        last.blocks.push(block)
      } else {
        if (key === undefined || used.has(key)) key = this.#keys++
        used.add(key)
        runs.push({ key, blocks: [block] })
      }
    }
    const before = new Map(this.#runs.map((run) => [run.key, run]))
    this.#runs = joined(runs.flatMap((run) => this.#cut(run))).map((run) => {
      const old = before.get(run.key)
      const same =
        old !== undefined &&
        old.blocks.length === run.blocks.length &&
        old.blocks.every((block, i) => block.key === run.blocks[i]!.key)
      return same ? old : run
    })
    return [...this.#runs]
  }

  /** `run` as it is, or, past twice CHUNK blocks, cut into runs of as near CHUNK as can be (the
   * longer first), the first keeping its key. */
  #cut(run: Run): Run[] {
    const length = run.blocks.length
    if (length <= 2 * CHUNK) return [run]
    const n = Math.ceil(length / CHUNK)
    const runs: Run[] = []
    for (let i = 0, from = 0; i < n; i++) {
      const to = from + Math.floor(length / n) + (i < length % n ? 1 : 0)
      runs.push({ key: i === 0 ? run.key : this.#keys++, blocks: run.blocks.slice(from, to) })
      from = to
    }
    return runs
  }
}

/** `runs`, each joined to the one before it where the two have CHUNK blocks or fewer, under the key
 * of the longer, whose blocks then stay where they are on the page. */
function joined(runs: Run[]): Run[] {
  const all: Run[] = []
  for (const run of runs) {
    const last = all.at(-1)
    if (last === undefined || last.blocks.length + run.blocks.length > CHUNK) {
      all.push(run)
    } else {
      if (run.blocks.length > last.blocks.length) last.key = run.key
      last.blocks.push(...run.blocks)
    }
  }
  return all
}

/** What a block is rendered by: the reader, and the link references the whole text defines. */
interface Context {
  reader: Reader
  references: Map<string, Reference>
  /** The references as JSON, or '' when there are none. */
  known: string
}

/** A block's HTML, and what rendering it asked, with the answers (as JSON). */
interface Rendered {
  id: number
  html: string
  asked: { ask: (context: Context) => unknown; answer: string }[]
}

const said = (answer: unknown) => JSON.stringify(answer) ?? 'undefined'

/** Renders text a block at a time, keeping the HTML of the blocks still there. */
export class BlockRenderer {
  #shapes = new Map<string, Shape>()
  #blocks = new Map<string, Rendered>()
  #context: Context | null = null
  #made = 0

  render(text: string, reader: Reader): Block[] {
    const shapes = new Map<string, Shape>()
    const shape = (source: string): Shape => {
      let known = shapes.get(source)
      if (known === undefined) {
        known = this.#shapes.get(source) ?? shapeOf(source)
        shapes.set(source, known)
      }
      return known
    }
    const sources = cut(normalized(text), shape)
    const references = new Map<string, Reference>()
    for (const source of sources) {
      for (const [label, reference] of shape(source).references) {
        if (!references.has(label)) references.set(label, reference)
      }
    }
    this.#shapes = shapes
    const context: Context = { reader, references, known: references.size === 0 ? '' : said([...references]) }
    const before = this.#context
    if (before !== null && (before.reader !== reader || before.known !== context.known)) {
      // A block whose answers changed is made again. Without references, markdown-it doesn't look
      // for them at all, so all are made again when the text comes to have some, or to have none.
      if ((before.known === '') !== (context.known === '')) this.#blocks.clear()
      for (const [source, { asked }] of this.#blocks) {
        if (asked.some(({ ask, answer }) => said(ask(context)) !== answer)) this.#blocks.delete(source)
      }
    }
    this.#context = context
    const next = new Map<string, Rendered>()
    const seen = new Map<string, number>()
    const blocks = sources.map((source): Block => {
      const rendered = next.get(source) ?? this.#blocks.get(source) ?? this.#rendered(source, context)
      next.set(source, rendered)
      const n = seen.get(source) ?? 0
      seen.set(source, n + 1)
      return { key: `${rendered.id}.${n}`, html: rendered.html }
    })
    this.#blocks = next
    return blocks
  }

  #rendered(source: string, context: Context): Rendered {
    const asked: Rendered['asked'] = []
    const asking = <T>(ask: (context: Context) => T): T => {
      const answer = ask(context)
      asked.push({ ask, answer: said(answer) })
      return answer
    }
    const reader: Reader = {
      get origin() {
        return asking((c) => c.reader.origin)
      },
      taskLink: (ref) => asking((c) => c.reader.taskLink(ref)),
      person: (id) => asking((c) => c.reader.person(id)),
      task: (key, number) => asking((c) => c.reader.task(key, number)),
      page: (id) => asking((c) => c.reader.page(id)),
    }
    const env: Env = { reader }
    if (context.references.size > 0) {
      // markdown-it reads `references[label]`, and writes only a label it can't find there.
      env.references = new Proxy<Record<string, Reference>>(
        {},
        {
          get: (_, label) => (typeof label === 'string' ? asking((c) => c.references.get(label)) : undefined),
          set: () => true,
        },
      )
    }
    return { id: ++this.#made, html: md.render(source, env), asked }
  }
}

function readerOf(state: StateCore): Reader {
  return (state.env as { reader: Reader }).reader
}

// --- Checklists: `- [ ] to do` and `- [x] done`. ---

const BOX = /^\[([ xX])\](?=\s|$)/

/** A checklist item's box: the list item opened at `tokens[i]` starts with a paragraph whose text
 * starts with `[ ]`, `[x]` or `[X]` as written (`\[ ]` is text), then a space or its end. Read
 * before markdown-it joins the letters escaped to the text around them (`text_join`). */
export function checklistBox(
  tokens: readonly Token[],
  i: number,
): { done: boolean; text: Token; length: number } | null {
  if (tokens[i]?.type !== 'list_item_open' || tokens[i + 1]?.type !== 'paragraph_open') return null
  const first = tokens[i + 2]?.children?.[0]
  const box = first?.type === 'text' ? BOX.exec(first.content) : null
  return box === null || first === undefined ? null : { done: box[1] !== ' ', text: first, length: box[0].length }
}

md.core.ruler.before('text_join', 'checklists', (state) => {
  const tokens = state.tokens
  for (let i = 0; i < tokens.length; i++) {
    const box = checklistBox(tokens, i)
    if (box === null) continue
    const mark = new state.Token('html_inline', '', 0)
    mark.content = box.done
      ? '<span class="check" role="img" aria-label="Done">☑</span>'
      : '<span class="check" role="img" aria-label="Not done">☐</span>'
    // The space after it goes too: the box keeps its own room, as the page's editor draws it.
    box.text.content = box.text.content.slice(box.length).replace(/^\s+/, '')
    tokens[i + 2]!.children!.unshift(mark)
    tokens[i]!.attrSet('class', 'task')
  }
})

// --- Mentions: a person or a page as `@` and a link to `user:<id>` or `doc:<id>` (written by the
// composer: `@[Maya Chen](user:<id>)`), and a work item as `@WEB-14` (below, with ids). Each starts
// a word, outside code and links, as in the desktop app's `markdown::mentions`. They show as chips
// of what the reader can see now: a person by their name now, a work item by its kind, id and
// title, a page by its title; what the reader can't see as "@Hidden work item" or "@Hidden page",
// which leaks no title. A chip doesn't decide its block's direction (as the prototype's, which are
// isolated). A link to `user:` or `doc:` that isn't a mention shows as its text. ---

const escape = md.utils.escapeHtml

/** Reads the mentions in each block's text as tokens `made` (a chip here, a node in the editor),
 * each with the name it was written with as its `meta.written`; what isn't one shows as its text. */
export function mentionsRule(
  made: (state: StateCore, kind: MentionKind, id: string, name: string) => Token,
): (state: StateCore) => void {
  return (state) => {
    for (const block of state.tokens) {
      if (block.type !== 'inline' || block.children === null) continue
      const children = block.children
      if (!children.some(isMentionLink)) continue
      const out: Token[] = []
      for (let i = 0; i < children.length; i++) {
        const open = children[i]!
        if (!isMentionLink(open)) {
          out.push(open)
          continue
        }
        const close = closing(children, i)
        const inside = children.slice(i + 1, close)
        i = close
        const href = String(open.attrGet('href'))
        const scheme = MENTION_LINK.exec(href)![1]
        const id = parseUuid(href.slice(scheme!.length + 1))
        const at = id === null ? null : atBefore(out)
        if (at === null || id === null) {
          out.push(...inside)
          continue
        }
        at.content = at.content.slice(0, -1)
        out.push(made(state, scheme as MentionKind, id, inside.map(written).join('')))
      }
      block.children = out.filter((t) => t.type !== 'text' || t.content !== '')
    }
  }
}

md.core.ruler.push(
  'mentions',
  mentionsRule((state, kind, id, name) => {
    const reader = readerOf(state)
    return chip(state, name, mentionChip(reader, kind, id, name))
  }),
)

/** A person or a page mentioned, as the formatted page shows it (`@[Name](user:<id>)`, written
 * `@Name`): its chip's HTML. A page's editor shows its mentions so too. */
export function mentionChip(reader: Reader, kind: MentionKind, id: string, written: string): string {
  switch (kind) {
    case 'user':
      return personChip(reader, id, written)
    case 'doc':
      return pageChip(reader, id)
    case 'image':
      return imageChip(id, written)
    case 'file':
      return fileChip(id, written)
  }
}

/** Where a file put in the workspace is read (the server checks who may), with its name after it
 * for people and for saving it. */
export function fileHref(id: string, name: string): string {
  return `/api/v1/files/${id}/${encodeURIComponent(name.replace(/[/\\]/g, '_') || 'file')}`
}

/** An image put in the text: shown, as wide as the text at most, opening on its own in a new tab.
 * One that can't be read (out of sight, gone) shows as a broken image with its name. */
function imageChip(id: string, name: string): string {
  const href = escape(fileHref(id, name))
  return (
    `<a class="att-img" href="${href}" target="_blank" rel="noopener" title="${escape(name)}">` +
    `<img src="/api/v1/files/${escape(id)}" alt="${escape(name)}" loading="lazy" decoding="async"></a>`
  )
}

/** Any other file put in the text: a chip with its name that downloads it. */
function fileChip(id: string, name: string): string {
  return (
    `<a class="mention obj att" href="${escape(fileHref(id, name))}" download>${iconHtml('clip')}` +
    `<bdi>${escape(name)}</bdi></a>`
  )
}

function isMentionLink(token: Token): boolean {
  return token.type === 'link_open' && MENTION_LINK.test(String(token.attrGet('href') ?? ''))
}

/** Where the link opened at `open` closes. */
function closing(tokens: readonly Token[], open: number): number {
  let depth = 0
  for (let i = open; i < tokens.length; i++) {
    if (tokens[i]!.type === 'link_open') depth++
    else if (tokens[i]!.type === 'link_close' && --depth === 0) return i
  }
  return tokens.length
}

/** The text a token stands for, as written: a chip's is the text it took the place of. */
function written(token: Token): string {
  switch (token.type) {
    case 'text':
    case 'code_inline':
      return token.content
    case 'softbreak':
    case 'hardbreak':
      return '\n'
    default:
      return (token.meta as { written?: string } | null)?.written ?? ''
  }
}

/** The text token that ends right before a mention with its `@`, if that `@` starts a word. */
function atBefore(tokens: readonly Token[]): Token | null {
  const last = tokens.at(-1)
  if (last?.type !== 'text' || !last.content.endsWith('@')) return null
  let before = last.content.slice(0, -1)
  for (let i = tokens.length - 2; i >= 0 && before === ''; i--) before = written(tokens[i]!)
  return startsWord(before, before.length) ? last : null
}

/** A chip, as HTML in place of the text it stands for. */
function chip(state: StateCore, text: string, html: string): Token {
  const token = new state.Token('html_inline', '', 0)
  token.content = html
  token.meta = { written: text }
  return token
}

function personChip(reader: Reader, id: string, written: string): string {
  const person = reader.person(id)
  const me = person?.me === true ? ' me' : ''
  return `<span class="mention${me}" dir="auto">@${escape(person?.name ?? written)}</span>`
}

function taskChip(reader: Reader, key: string, number: number): string {
  const task = reader.task(key, number)
  if (task === null) return hiddenChip('work item')
  return (
    `<a class="mention obj" href="${escape(task.href)}">${kindIcon(task)}<bdi class="mono">${escape(task.ref)}</bdi> ` +
    `${taskTitle(task)}</a>`
  )
}

/** A work item's kind, as its chip shows it. */
function kindIcon(task: MentionedTask): string {
  const color = KIND_COLORS[task.kind]
  const kind = escape(KIND_TITLES[task.kind])
  return (
    `<span class="kind" role="img" title="${kind}" aria-label="${kind}" ` +
    `style="background:${color}22;color:${color}">${iconHtml(task.kind === 'task' ? 'check' : task.kind)}</span>`
  )
}

/** A work item's title, and whether it is done, as its chip shows them. */
function taskTitle(task: MentionedTask): string {
  return `<bdi>${escape(task.title)}</bdi>${task.done ? ' <span class="faint">done</span>' : ''}`
}

/** A work item mentioned (`@WEB-12`), as a page's editor shows it around its id, which stays text
 * to edit there: the chip's kind to go before it, and its title after it, with the address and the
 * name of the chip's link. Null for one the reader can't see. */
export function taskChipParts(
  reader: Reader,
  key: string,
  number: number,
): { kind: string; title: string; href: string; name: string } | null {
  const task = reader.task(key, number)
  if (task === null) return null
  const name = `${KIND_TITLES[task.kind]} ${task.ref} ${task.title}${task.done ? ' done' : ''}`
  return { kind: kindIcon(task), title: taskTitle(task), href: task.href, name }
}

function pageChip(reader: Reader, id: string): string {
  const page = reader.page(id)
  if (page === null) return hiddenChip('page')
  return `<a class="mention obj" href="${escape(page.href)}">${iconHtml('doc')}<bdi>${escape(page.title)}</bdi></a>`
}

function hiddenChip(what: string): string {
  return `<span class="mention hid" title="You don't have access">@Hidden ${what}</span>`
}

// --- Links ---

md.core.ruler.push('links', (state) => {
  const reader = readerOf(state)
  for (const block of state.tokens) {
    for (const token of block.children ?? []) {
      if (token.type !== 'link_open') continue
      const href = token.attrGet('href')
      const own = typeof href === 'string' && sameOrigin(href, reader.origin)
      if (!own && typeof href === 'string' && /^https?:/i.test(href)) {
        token.attrSet('target', '_blank')
        token.attrSet('rel', 'noopener noreferrer')
      }
      // An address shown as itself (`https://…` or `<https://…>`) reads left to right, wherever it
      // stands.
      if (token.markup === 'linkify' || token.markup === 'autolink') token.attrSet('dir', 'ltr')
    }
  }
})

function sameOrigin(href: string, origin: string): boolean {
  try {
    return new URL(href).origin === origin
  } catch {
    return false
  }
}

// --- Work item ids and mentions: `WEB-12` and `@WEB-12`, outside code and links, starting a word.
// As `ob_shared::chat::task_ref`: a key of up to five capitals and digits, a dash, up to nine
// digits, and no letter or digit after. ---

const REF = /([A-Z][A-Z0-9]{0,4})-([0-9]{1,9})(?![\p{Alphabetic}\p{N}_])/gu

md.core.ruler.push('task_ids', (state) => {
  const reader = readerOf(state)
  for (const block of state.tokens) {
    if (block.type !== 'inline' || block.children === null) continue
    const out: Token[] = []
    // The text written before the token at hand (its end is what counts).
    let before = ''
    let inLink = 0
    for (const token of block.children) {
      if (token.type === 'link_open') inLink++
      if (token.type === 'link_close') inLink--
      if (token.type === 'text' && inLink === 0) out.push(...ids(state, token, before, reader))
      else out.push(token)
      const text = written(token)
      if (text !== '') before = text
    }
    block.children = out
  }
})

/** Whether position `i` of `text` starts a word, `before` being what was written before `text`. */
function wordAt(text: string, i: number, before: string): boolean {
  return i > 0 ? startsWord(text, i) : startsWord(before, before.length)
}

/** A text token with the ids in it made links (or isolated, for one the reader can't see), and
 * the mentions chips. */
function ids(state: StateCore, token: Token, before: string, reader: Reader): Token[] {
  const text = token.content
  const out: Token[] = []
  let done = 0
  const plain = (content: string) => {
    const t = new state.Token('text', '', 0)
    t.content = content
    out.push(t)
  }
  for (const match of text.matchAll(REF)) {
    const at = match.index
    if (at > 0 && text[at - 1] === '@') {
      // A mention, if its `@` starts a word; else neither a mention nor an id (`a@WEB-3`).
      if (!wordAt(text, at - 1, before)) continue
      plain(text.slice(done, at - 1))
      out.push(chip(state, `@${match[0]}`, taskChip(reader, match[1]!, Number(match[2]))))
      done = at + match[0].length
      continue
    }
    // After a letter or digit, or an `@` before this token (`**@**WEB-3`), it's no id.
    if (!wordAt(text, at, before) || (at === 0 && before.endsWith('@'))) continue
    plain(text.slice(done, at))
    const ref = match[0]
    const href = reader.taskLink(ref)
    const open = new state.Token(href === null ? 'bdi_open' : 'link_open', href === null ? 'bdi' : 'a', 1)
    if (href !== null) {
      open.attrSet('href', href)
      open.attrSet('dir', 'ltr')
    }
    out.push(open)
    plain(ref)
    out.push(new state.Token(href === null ? 'bdi_close' : 'link_close', href === null ? 'bdi' : 'a', -1))
    done = at + ref.length
  }
  if (done === 0) return [token]
  if (done < text.length) plain(text.slice(done))
  return out.filter((t) => t.type !== 'text' || t.content !== '')
}

// --- Directions: each block takes the direction of its first strong letter; one without any
// takes its parent's (a quote's, a list's or a table's is that of the first letter inside). ---

const RTL = /[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF\u200F]/u
const STRONG = /[\p{L}\u200E\u200F]/u

/** The direction of the first strong letter in `text`, if it has one. */
export function firstStrong(text: string): 'rtl' | 'ltr' | null {
  for (const c of text) {
    if (STRONG.test(c)) return RTL.test(c) ? 'rtl' : 'ltr'
  }
  return null
}

function inlineDirection(inline: Token): 'rtl' | 'ltr' | null {
  for (const child of inline.children ?? []) {
    if (child.type !== 'text' && child.type !== 'code_inline') continue
    const dir = firstStrong(child.content)
    if (dir !== null) return dir
  }
  return null
}

const DIRECTED = new Set([
  'paragraph_open',
  'heading_open',
  'blockquote_open',
  'bullet_list_open',
  'ordered_list_open',
  'list_item_open',
  'table_open',
  'th_open',
  'td_open',
])

md.core.ruler.push('directions', (state) => {
  // The blocks open around this point that have no direction yet.
  const waiting: Token[] = []
  for (const token of state.tokens) {
    if (token.nesting === 1 && DIRECTED.has(token.type)) {
      waiting.push(token)
    } else if (token.nesting === -1) {
      const open = waiting.at(-1)
      if (open !== undefined && open.level === token.level && open.tag === token.tag) waiting.pop()
    } else if (token.type === 'inline') {
      const dir = inlineDirection(token)
      if (dir === null) continue
      for (const open of waiting) open.attrSet('dir', dir)
      waiting.length = 0
    }
  }
})

// --- Tables: each in a box of its own that scrolls it when it is wider than the text (where a
// page's runs show nothing past their edges), from the table's start: an Arabic one's right. ---

md.renderer.rules.table_open = (tokens, i, options, _env, self) => {
  const dir = tokens[i]!.attrGet('dir')
  return `<div class="table-wrap"${dir === null ? '' : ` dir="${dir}"`}>\n${self.renderToken(tokens, i, options)}`
}
md.renderer.rules.table_close = (tokens, i, options, _env, self) => `${self.renderToken(tokens, i, options)}</div>\n`
