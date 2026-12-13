// The page editor's menus (W7), as rules that need no editor: the kinds of block `/` offers (typed
// at a line's start or after a space, the words typed after it finding them, in English or in
// Arabic) and a block's menu turns a block into (its handle, Cmd-/); where the bar over chosen text
// goes; the address a link typed there goes to. The page's screen uses them before the editor's
// code is here; what picking does is the editor's (`page-commands.ts`).
import type { At } from './mention-picker'
import { fold } from './state/fold'

export type KindId =
  | 'text'
  | 'h1'
  | 'h2'
  | 'h3'
  | 'bullets'
  | 'numbers'
  | 'checklist'
  | 'quote'
  | 'code'
  | 'table'
  | 'rule'
  | 'mention'
  | 'file'

export interface Kind {
  readonly id: KindId
  /** Its name in the menus. */
  readonly label: string
  /** What stands for it before its name. */
  readonly glyph: string
  /** The Markdown typed at a line's start that makes it too, shown after its name. */
  readonly hint: string
  /** What else finds it: other English words, and Arabic ones. */
  readonly words: string
}

export const KINDS: readonly Kind[] = [
  { id: 'text', label: 'Text', glyph: 'Aa', hint: '', words: 'paragraph plain نص فقرة' },
  { id: 'h1', label: 'Heading 1', glyph: 'H1', hint: '#', words: 'title h1 عنوان رئيسي' },
  { id: 'h2', label: 'Heading 2', glyph: 'H2', hint: '##', words: 'subtitle h2 عنوان فرعي' },
  { id: 'h3', label: 'Heading 3', glyph: 'H3', hint: '###', words: 'h3 عنوان صغير' },
  { id: 'bullets', label: 'Bulleted list', glyph: '•', hint: '-', words: 'bullets unordered ul قائمة نقطية تعداد' },
  { id: 'numbers', label: 'Numbered list', glyph: '1.', hint: '1.', words: 'ordered ol numbers قائمة مرقمة ترقيم' },
  {
    id: 'checklist',
    label: 'Checklist',
    glyph: '☐',
    hint: '[ ]',
    words: 'to-do todo tasks list checkbox قائمة مهام مربع اختيار',
  },
  { id: 'quote', label: 'Quote', glyph: '❝', hint: '>', words: 'blockquote citation اقتباس' },
  { id: 'code', label: 'Code', glyph: '</>', hint: '```', words: 'snippet block كود شيفرة برمجة' },
  { id: 'table', label: 'Table', glyph: '▦', hint: '', words: 'grid rows cells spreadsheet جدول صفوف خلايا' },
  { id: 'rule', label: 'Divider', glyph: '—', hint: '---', words: 'rule line separator hr فاصل خط' },
  {
    id: 'mention',
    label: 'Mention',
    glyph: '@',
    hint: '@',
    words: 'person people page work item link إشارة ذكر شخص صفحة مهمة',
  },
  {
    id: 'file',
    label: 'Image or file',
    glyph: '📎',
    hint: '',
    words: 'upload picture photo attachment صورة ملف مرفق رفع',
  },
]

/** What a block's menu can turn a block into (a table, a divider, a mention and a file are put in by
 * `/` alone). */
export const TURN_INTO: readonly Kind[] = KINDS.filter(
  (k) => k.id !== 'table' && k.id !== 'rule' && k.id !== 'mention' && k.id !== 'file',
)

/** The kinds `/` offers where only some blocks are written (a comment or a message: no tables), and
 * whether files can be put there. */
export function kindsWhere(kinds: readonly Kind[], tables: boolean, files: boolean): Kind[] {
  return kinds.filter((k) => (tables || k.id !== 'table') && (files || k.id !== 'file'))
}

const FOUND = new Map(KINDS.map((k) => [k.id, fold(`${k.label} ${k.words}`).split(/\s+/)]))

/** The kinds what is typed after `/` finds: each of its words starts a word of a kind's name or of
 * its other words (in either language, as search folds them: case, Arabic marks and letter forms,
 * digits); all of them, in order, for nothing typed. */
export function kindsFor(query: string): Kind[] {
  const asked = fold(query).split(/\s+/).filter(Boolean)
  return KINDS.filter((k) => asked.every((w) => FOUND.get(k.id)!.some((word) => word.startsWith(w))))
}

/** At most this much is typed after `/` while the menu follows it. */
const LONGEST = 24

/** Words (letters, digits, `-`) with a space between each, and perhaps one after the last; or
 * nothing. One way only to match each text: a pattern that could split a word into parts would try
 * every way when the text doesn't match, which takes ages for a long word. */
const QUERY = /^(?:[\p{L}\p{M}\p{N}-]+(?: [\p{L}\p{M}\p{N}-]+)* ?)?$/u

/** What is being typed after a `/` that asks for the block menu, at the end of `text` (a block's
 * text up to the caret): where the `/` is (the last one, as the words have none, at the start of
 * the text or after a space) and the words after it. */
export function slashQuery(text: string): { at: number; query: string } | null {
  const at = text.lastIndexOf('/')
  const query = text.slice(at + 1)
  if (at < 0 || query.length > LONGEST || (at > 0 && !/\s/.test(text[at - 1]!)) || !QUERY.test(query)) return null
  return { at, query }
}

/** The menu `/` opens: where the `/` is in the text, the kinds that match, one of them chosen. */
export interface Slash {
  readonly at: number
  readonly items: readonly Kind[]
  /** The one Enter or Tab would pick. */
  readonly selected: number
}

/** The menu for the text before the caret, if it is typing after a `/` and anything matches; none
 * for the `/` at `dismissed` (Escape closed its menu). `where` says whether tables and files can be
 * put there. */
export function slashFor(
  text: string,
  dismissed: number | null = null,
  where: { tables: boolean; files: boolean } = { tables: true, files: true },
): Slash | null {
  const typed = slashQuery(text)
  if (typed === null || typed.at === dismissed) return null
  const items = kindsWhere(kindsFor(typed.query), where.tables, where.files)
  return items.length === 0 ? null : { at: typed.at, items, selected: 0 }
}

/** Where the bar over chosen text goes, in the box it is drawn in (as `placeBy`): over the middle
 * of the text chosen (`chosen`, as the page measures it), `width` and `height` in size, inside the
 * box `margin` from its edges; under the text when there is no room for it above in sight. */
export function placeOver(
  chosen: { left: number; right: number; top: number; bottom: number },
  box: { left: number; top: number; width: number },
  size: { width: number; height: number },
  sight: { top: number },
  margin = 8,
): At {
  const middle = (chosen.left + chosen.right) / 2 - box.left
  const x = Math.min(Math.max(middle - size.width / 2, margin), Math.max(box.width - size.width - margin, margin))
  const up = chosen.top - sight.top >= size.height + 2 * margin
  return { x: Math.round(x), y: Math.round((up ? chosen.top : chosen.bottom) - box.top + (up ? -6 : 6)), up }
}

const EMAIL = /^[^\s@/:]+@[^\s@/]+\.[^\s@/]+$/

/** The address a link typed in the bar goes to: as typed, with `https://` before one without a
 * scheme (a port isn't one: `example.com:8080`), or `mailto:` before an email address; '' for
 * nothing typed (no link); null for what can't be a link the page shows (only web and email
 * addresses are, without spaces). */
export function linkAddress(typed: string): string | null {
  const text = typed.trim()
  if (text === '') return ''
  if (/\s/.test(text)) return null
  const schemed = /^[a-z][a-z0-9+.-]*:(?!\d)/i.test(text)
  const href = schemed ? text : EMAIL.test(text) ? `mailto:${text}` : `https://${text}`
  return /^(https?:\/\/[^/?#]|mailto:.)/i.test(href) ? href : null
}
