// A page's editor (W7): the page as it reads, edited in place, as in Notion. ProseMirror, in a chunk
// of its own (with its styles) that loads when editing first starts, so reading a page never loads
// it. The page stays Markdown: the editor shows what its text reads as (`page-doc.ts`), and each
// change is written back, the blocks it didn't touch as they were written. What typing does is in
// `page-rules.ts`; each block's direction and a checklist item's box (a click ticks it) in
// `page-blocks.ts`; the handle beside each block in `page-handles.ts`; what the menus do, and the
// keys in tables, in `page-commands.ts`. Mentions show as the formatted page shows them. Pasted
// Markdown is read as Markdown, and what is copied goes as Markdown. The menus are the page's
// (`/`'s, `@`'s, a block's, the bar over chosen text): what they show takes the keys it uses before
// the editor does. A table's first row is always its header's, as Markdown has it.
import './page-editor.css'
import { dropCursor } from 'prosemirror-dropcursor'
import { gapCursor } from 'prosemirror-gapcursor'
import { history } from 'prosemirror-history'
import { Fragment, Node, Slice, type Mark } from 'prosemirror-model'
import { keymap } from 'prosemirror-keymap'
import { EditorState, NodeSelection, Plugin, Selection, TextSelection, type Transaction } from 'prosemirror-state'
import {
  __pastedCells as pastedCells,
  cellAround,
  CellSelection,
  handlePaste as tablePaste,
  TableMap,
  tableEditing,
} from 'prosemirror-tables'
import { StepMap } from 'prosemirror-transform'
import { EditorView, type EditorProps, type NodeView } from 'prosemirror-view'
import { mentionChip, type Reader } from './markdown'
import { inAppTarget } from './route'
import type { Picked } from './mention-picker'
import { blocks, directed, placeholder, readAgain } from './page-blocks'
import {
  blockAt,
  chosenBlock,
  chosenMarks,
  deletedBlock,
  duplicated,
  inCell,
  kindOf,
  linesOf,
  linked,
  menuCell,
  movedBlock,
  slashed,
  tableActed,
  tableShapes,
  ticked,
  toggled,
  turnedInto,
  type Chosen,
  type MarkName,
  type TableAction,
} from './page-commands'
import { isMentionKind, readPage, schema, writePage } from './page-doc'
import { gripBox, handles, pickedAt, picking } from './page-handles'
import type { KindId } from './page-menus'
import { keys, shortcuts } from './page-rules'

const N = schema.nodes
const M = schema.marks

export interface EditorOptions {
  /** The page's text, as stored (Markdown). */
  text: string
  /** Who and what its mentions name, as this person sees them. */
  reader: Reader
  /** The text box's name (its aria-label). */
  label: string
  /** What an empty page says to write. */
  placeholder: string
  /** Whether it can be typed in now (not while offline). */
  editable: boolean
  /** A Mac's keys (Redo is Shift-Cmd-Z alone). */
  mac: boolean
  /** The person changed the page (typing, pasting, Undo): its whole text, as stored. */
  onchange(text: string): void
  /** The caret moved, or text was chosen, without the page changing. */
  oncaret(): void
  /** A key, before the editor takes it: true when it was used. */
  onkey(e: KeyboardEvent): boolean
  /** The keyboard came to the editor. */
  onfocus(): void
  /** The keyboard left the editor. */
  onblur(): void
  /** The menu of the block at `pos` asked for (its grip clicked, or Cmd-/ in it), by the place
   * drawn at `at` (the grip, else the caret); the block shows as chosen until it closes. */
  onmenu(pos: number, at: Box): void
  /** Cmd-K with text chosen: the bar over it, to link it. */
  onlink(): void
  /** The handle beside each block (`+` and the grip), where there is room for it in the margin: a
   * page's text; not a comment's or a message's. Default true. */
  handles?: boolean
  /** Files pasted or dropped in the text, to put in it where the caret is (`insertFiles`); without
   * it, they go nowhere. */
  onfiles?(files: File[]): void
  /** Opens an address in the app: a link into it Cmd-clicked (Ctrl elsewhere), a work item's id. */
  open?(address: string): void
}

/** A place drawn on the page, as the page measures it. */
export interface Box {
  left: number
  right: number
  top: number
  bottom: number
}

/** What is being written at the caret, for what `@` and `/` offer: its block's text up to the
 * caret (a mention as U+FFFC, a line break as `\n`, so each takes one place, as in the page), where
 * in the page that text starts, and whether it is a table's cell (where `/` offers nothing). */
export interface Typing {
  text: string
  start: number
  cell: boolean
}

/** What a block's menu does to it, other than turn it into another kind; a table's, to a row or a
 * column, by the cell it is for. */
export type BlockAction = 'duplicate' | 'up' | 'down' | 'delete' | TableAction

/** A block, as its menu shows it: what kind it is (null for a divider or a table), whether it can be
 * turned into another (it has lines), whether it is the first or last of its list or of the page,
 * whether it reads from the right (its menu opens that way, and a table's columns run that way);
 * and a table's rows and columns, and the cell its menu is for (the caret's, else its first). */
export interface BlockInfo {
  kind: KindId | null
  turnable: boolean
  first: boolean
  last: boolean
  rtl: boolean
  table: { row: number; column: number; rows: number; columns: number } | null
}

/** The bar over chosen text: which marks are on all of it, and its link; where the text is drawn. */
export interface ChosenText {
  marks: Chosen
  box: Box
}

export interface PageEditor {
  /** Shows `text`, replaced other than by typing (someone's save followed, a conflict settled): not
   * the person's change, and not something Undo takes back. The caret keeps its place in what
   * stayed the same. */
  set(text: string): void
  /** What is being written at the caret; null where `@` writes no mention: while text is chosen,
   * and in code. */
  typing(): Typing | null
  /** Writes what `@` picked over `from` up to the caret (the `@` and what was typed after it), and a
   * space after it, as the person's own change; the caret after them. */
  mention(from: number, what: Picked): void
  /** Picks `kind` from what `/` offers: the `/` at `from` and what was typed after it go, and the
   * caret's line turns into it (or a divider or an `@` goes in). */
  slash(from: number, kind: KindId): void
  /** The block that starts at `pos`, for its menu; null if none does. */
  block(pos: number): BlockInfo | null
  /** Turns the block whose menu is open into `kind`, or does `action` to it; the menu closes. */
  act(what: KindId | BlockAction): void
  /** The block's menu closed: the block no longer shows as chosen. With `back`, the keyboard comes
   * back to the editor (the caret in the block, if it was elsewhere). */
  closeMenu(back: boolean): void
  /** The text chosen, for the bar over it; null when none is (or code is). */
  chosen(): ChosenText | null
  /** Marks the chosen text `name`, or no longer, where all of it is. */
  toggle(name: MarkName): void
  /** Links the chosen text to `href` (an address the page can show), or unlinks it (null). */
  link(href: string | null): void
  /** Files put in the text where the caret is (over any text chosen), each an image shown or a file
   * linked to, with a space after each, as the person's own change. */
  insertFiles(files: readonly { kind: 'image' | 'file'; id: string; label: string }[]): void
  /** Whether the caret is in a list's item or in code, where Return writes a line of it (a message's
   * composer sends with Return elsewhere). */
  inListOrCode(): boolean
  /** Whether nothing is written (only empty lines). */
  isEmpty(): boolean
  /** Whether the keyboard is in the editor. */
  hasFocus(): boolean
  /** Who and what mentions name now: their chips show it. */
  setReader(reader: Reader): void
  /** Whether it can be typed in. */
  setEditable(on: boolean): void
  /** Names the box again, and says again what to write in it while it is empty. */
  setWords(label: string, placeholder: string): void
  focus(): void
  /** Gives it the keyboard with the caret at the end of its text (a message opened to edit). */
  focusEnd(): void
  /** Where the caret is drawn, as the page measures it. */
  caretBox(): { left: number; top: number; bottom: number } | null
  /** Sets (or, with null, removes) attributes of the text box: the list `@` offers, which it
   * controls, and which of its options is chosen. */
  attributes(attrs: Record<string, string | null>): void
  destroy(): void
}

/** A change that isn't the person's: the text was replaced (`set`). */
const REPLACED = 'page-replaced'

// --- Mentions, shown as the formatted page shows them ---

/** Who and what the page's mentions name, as the person sees them: the mentions the editor shows,
 * which show again when that changes (and the work items its text names, `page-blocks.ts`). */
class Chips {
  readonly shown = new Set<Chip>()
  constructor(public reader: Reader) {}

  read(reader: Reader): void {
    this.reader = reader
    for (const chip of this.shown) chip.draw()
  }
}

/** A mention: its chip, which can't be typed in; the page has its name and what it stands for. */
class Chip implements NodeView {
  readonly dom: HTMLElement
  private html = ''

  constructor(
    private node: Node,
    private readonly chips: Chips,
  ) {
    this.dom = document.createElement('span')
    this.dom.contentEditable = 'false'
    this.draw()
    chips.shown.add(this)
  }

  draw(): void {
    const { kind, id, label } = this.node.attrs as { kind: string; id: string; label: string }
    const html = mentionChip(this.chips.reader, isMentionKind(kind) ? kind : 'user', id, label)
    if (html === this.html) return
    this.html = html
    this.dom.innerHTML = html
  }

  update(node: Node): boolean {
    if (node.type !== this.node.type) return false
    this.node = node
    this.draw()
    return true
  }

  ignoreMutation(): boolean {
    return true
  }

  destroy(): void {
    this.chips.shown.delete(this)
  }
}

// --- Copying and pasting: Markdown ---

/** The block a slice is a part of the text of, if it is: its text and nothing around it. */
function inOneBlock(slice: Slice): Node | null {
  let content = slice.content
  for (let depth = 0; depth < Math.min(slice.openStart, slice.openEnd); depth++) {
    if (content.childCount !== 1) return null
    const node = content.firstChild!
    if (node.isTextblock) return node
    content = node.content
  }
  return null
}

/** What is copied (the part of the page a selection holds, its parents around it), as text: as the
 * page would write it, in Markdown. Part of one block's text is its text alone (code's as it is),
 * written as in a paragraph. */
export function copiedText(slice: Slice): string {
  try {
    const block = inOneBlock(slice)
    // Cells chosen in a table come as their rows: a table of them, its first row its header's.
    const rows = slice.content.firstChild?.type === N.table_row
    const doc =
      block === null
        ? N.doc.createChecked(null, rows ? N.table.create(null, slice.content) : slice.content)
        : block.type.spec.code === true
          ? null
          : N.doc.create(null, N.paragraph.create(null, block.content))
    const text = doc === null ? block!.textContent : writePage(doc)
    return text.replace(/[\r\n]+$/, '')
  } catch {
    // Not a part of a page that can be written alone: its text.
    return slice.content.textBetween(0, slice.content.size, '\n\n')
  }
}

/** Markdown pasted, as the blocks it reads as, to go into the page (their text written afresh). */
export function pastedSlice(text: string): Slice {
  return Slice.maxOpen(Node.fromJSON(schema, readPage(text).toJSON()).content)
}

/** What a slice says, on one line, as a table's cell holds it: its blocks' text one after another,
 * with a space between them and for each line break, marks and mentions kept. */
export function oneLine(slice: Slice): Slice {
  const parts: Node[] = []
  let gap = false
  slice.content.descendants((node) => {
    if (node.isTextblock) {
      gap = parts.length > 0
      return true
    }
    if (!node.isInline) return true
    if (gap) parts.push(schema.text(' '))
    gap = false
    if (node.type === N.hard_break) parts.push(schema.text(' '))
    else if (node.isText) parts.push(schema.text(node.text!.replace(/\s*\n\s*/g, ' '), node.marks))
    else parts.push(node)
    return false
  })
  return new Slice(Fragment.from(parts), 0, 0)
}

/** What is pasted into a table, while the selection is in its cells: cells copied go over its
 * cells from there (`cells`: prosemirror-tables pastes them); anything else is pasted as a line
 * (`oneLine`) where the caret is, or in each chosen cell. Null where the selection isn't in a
 * cell, or goes on past its cell. */
export function tablePasted(state: EditorState, slice: Slice): { slice: Slice; cells: boolean } | null {
  const { selection } = state
  const cells = pastedCells(slice) !== null
  if (selection instanceof CellSelection) return { slice: cells ? slice : oneLine(slice), cells: true }
  const $cell = cellAround(selection.$from)
  if ($cell === null || selection.to > $cell.pos + $cell.nodeAfter!.nodeSize) return null
  return cells ? { slice, cells } : { slice: oneLine(slice), cells }
}

/** Whether a document has anything plain text doesn't: a block other than a paragraph, a mark, a
 * mention. */
function formatted(doc: Node): boolean {
  let found = false
  doc.descendants((node) => {
    if (found) return false
    if (node.isText) found = node.marks.length > 0
    else found = node.type !== N.paragraph && node.type !== N.hard_break
    return !found
  })
  return found
}

/** Tags of formatted HTML: what a rich text copied from a page or a document has. */
const FORMATTED_HTML = /<(h[1-6]|p|ul|ol|li|table|blockquote|pre|code|strong|b|em|i|a|s|del|img|hr)[\s>/]/i

/** Whether a paste that has HTML is Markdown all the same: HTML with no formatting of its own (a
 * code editor's, which colors the Markdown it copies), whose text reads as more than plain text.
 * Not what was copied from a page's editor (ProseMirror marks it). */
export function markdownPasted(html: string, text: string): boolean {
  if (html === '' || text === '' || html.includes('data-pm-slice') || FORMATTED_HTML.test(html)) return false
  return formatted(readPage(text))
}

/** The page's way with the clipboard: Markdown in and out. */
const clipboard: EditorProps = {
  clipboardTextSerializer: (slice) => copiedText(slice),
  // Pasted as plain text (Shift), the editor's own way: each line a paragraph, as written.
  clipboardTextParser: ((text: string, _$context: unknown, plain: boolean) =>
    plain ? undefined : pastedSlice(text)) as EditorProps['clipboardTextParser'],
  handlePaste(view, event, given) {
    const data = event.clipboardData
    if (view.state.selection.$from.parent.type.spec.code === true) return false
    const text = data?.getData('text/plain') ?? ''
    const markdown = data !== null && markdownPasted(data.getData('text/html'), text)
    let slice = markdown ? pastedSlice(text) : given
    const table = tablePasted(view.state, slice)
    if (table?.cells === true) return tablePaste(view, event, table.slice)
    if (table === null && !markdown) return false
    slice = table?.slice ?? slice
    const single = slice.openStart === 0 && slice.openEnd === 0 && slice.content.childCount === 1
    const tr = single
      ? view.state.tr.replaceSelectionWith(slice.content.firstChild!)
      : view.state.tr.replaceSelection(slice)
    view.dispatch(tr.scrollIntoView().setMeta('paste', true).setMeta('uiEvent', 'paste'))
    return true
  },
}

// --- Replacing the text ---

/** How positions in `before` move to `after`: those in the part they start and end with alike stay
 * with it, those between go to where that part starts. */
export function moves(before: Node, after: Node): StepMap {
  const start = before.content.findDiffStart(after.content)
  if (start === null) return StepMap.empty
  let { a: endA, b: endB } = before.content.findDiffEnd(after.content)!
  // What they start and end with can overlap (a letter typed twice): the change starts no later.
  const overlap = start - Math.min(endA, endB)
  if (overlap > 0) {
    endA += overlap
    endB += overlap
  }
  return new StepMap([start, endA - start, endB - start])
}

/** The person's change: the page's text was replaced (`set`) without it. */
function replaced(tr: Transaction): boolean {
  return tr.getMeta(REPLACED) === true
}

/** The page replaced by `text` (`set`), or null when it reads as that already. The whole page, so
 * each block is the one read from the text (and is written as it); the caret goes by what changed. */
export function replacing(state: EditorState, text: string): Transaction | null {
  if (writePage(state.doc) === text) return null
  const next = readPage(text)
  const map = moves(state.doc, next)
  const tr = state.tr.replaceWith(0, state.doc.content.size, next.content)
  // A caret in what changed goes to where that starts.
  const at = (pos: number) => tr.doc.resolve(Math.min(map.map(pos, -1), tr.doc.content.size))
  tr.setSelection(TextSelection.between(at(state.selection.anchor), at(state.selection.head)))
  return tr.setMeta(REPLACED, true).setMeta('addToHistory', false)
}

/** What is being written at the caret (`typing`). */
export function typingAt(state: EditorState): Typing | null {
  const { selection } = state
  if (!(selection instanceof TextSelection) || !selection.empty) return null
  const $at = selection.$head
  const block = $at.parent
  const marks: readonly Mark[] = state.storedMarks ?? $at.marks()
  if (!block.isTextblock || block.type.spec.code === true || marks.some((m) => m.type === M.code)) return null
  const text = block.textBetween(0, $at.parentOffset, undefined, (leaf) =>
    leaf.type === N.hard_break ? '\n' : '\ufffc',
  )
  return { text, start: $at.start(), cell: inCell($at) }
}

/** The block that starts at `pos`, as its menu shows it (`block`), but for its direction. */
export function blockInfo(state: EditorState, pos: number): Omit<BlockInfo, 'rtl'> | null {
  const block = blockAt(state.doc, pos)
  if (block === null) return null
  const $pos = state.doc.resolve(pos)
  let table: BlockInfo['table'] = null
  if (block.node.type === N.table) {
    const { row, column } = menuCell(state, pos)
    const map = TableMap.get(block.node)
    table = { row, column, rows: map.height, columns: map.width }
  }
  return {
    kind: kindOf(state.doc, block),
    turnable: linesOf(block) !== null,
    first: $pos.index() === 0,
    last: $pos.index() === $pos.parent.childCount - 1,
    table,
  }
}

/** What a block's menu does (`act`), to the block at `pos`; null where it changes nothing. */
export function acted(state: EditorState, pos: number, what: KindId | BlockAction): Transaction | null {
  switch (what) {
    case 'duplicate':
      return duplicated(state, pos)
    case 'up':
      return movedBlock(state, pos, -1)
    case 'down':
      return movedBlock(state, pos, 1)
    case 'delete':
      return deletedBlock(state, pos)
    case 'row-above':
    case 'row-below':
    case 'column-before':
    case 'column-after':
    case 'delete-row':
    case 'delete-column':
      return tableActed(state, pos, what)
    default:
      return turnedInto(state, pos, what)
  }
}

/** The caret put in the block at `pos` when it isn't there: at the end of its first line, a table's
 * in its first cell (the one its menu is for, then), or the block chosen when it has no line (a
 * divider). Null when it is there, or no block starts there. */
export function caretInto(state: EditorState, pos: number): Transaction | null {
  const block = blockAt(state.doc, pos)
  const { from, to } = state.selection
  if (block === null || (from >= pos && to <= pos + block.node.nodeSize)) return null
  if (block.node.type === N.table) {
    // Its first row's first cell's line: where it ends.
    const cell = block.node.firstChild!.firstChild!
    return state.tr.setSelection(TextSelection.create(state.doc, pos + 2 + cell.nodeSize - 2))
  }
  const lines = linesOf(block)
  const selection = lines === null ? NodeSelection.create(state.doc, pos) : TextSelection.create(state.doc, lines.to)
  return state.tr.setSelection(selection)
}

/** The chosen text's place, for the bar over it: the line it is on (from its start to its end), or
 * the lines it takes, all of the editor's width. */
function chosenBox(view: EditorView): Box {
  const { from, to } = view.state.selection
  const start = view.coordsAtPos(from, 1)
  const end = view.coordsAtPos(to, -1)
  const top = Math.min(start.top, end.top)
  const bottom = Math.max(start.bottom, end.bottom)
  // On one line when each end is within the other's height.
  if (start.top < end.bottom && end.top < start.bottom) {
    return { left: Math.min(start.left, end.left), right: Math.max(start.right, end.right), top, bottom }
  }
  const all = view.dom.getBoundingClientRect()
  return { left: all.left, right: all.right, top, bottom }
}

/** What `@` picked written over `from` up to the caret, and a space (`mention`): with the marks
 * the `@` had, a mention without a link's or code's. Null unless the caret is after `from` in its
 * block. */
export function mentionWritten(state: EditorState, from: number, what: Picked): Transaction | null {
  const { $head } = state.selection
  const to = $head.pos
  if (!state.selection.empty || from > to || from < $head.start()) return null
  const at = state.doc.resolve(from).nodeAfter
  const marks = at?.isText === true ? at.marks : $head.marks()
  const written =
    'text' in what
      ? [schema.text(`${what.text} `, marks)]
      : [
          N.mention.create(
            { kind: what.kind, id: what.id, label: what.label },
            null,
            marks.filter((m) => m.type !== M.link && m.type !== M.code),
          ),
          schema.text(' ', marks),
        ]
  const tr = state.tr.replaceWith(from, to, written)
  return tr.setSelection(TextSelection.create(tr.doc, from + Fragment.from(written).size)).scrollIntoView()
}

/** A checklist item's box clicked (`page-blocks.ts` draws it): the item's box ticked, or unticked. */
function tickedAt(view: EditorView, box: Element): Transaction | null {
  const $at = view.state.doc.resolve(view.posAtDOM(box, 0))
  for (let d = $at.depth; d > 0; d--) {
    if ($at.node(d).type === N.list_item) return ticked(view.state, $at.before(d))
  }
  return null
}

/** Whether a document holds anything but text: a mention, a file, a divider, a table. */
function hasAtoms(doc: Node): boolean {
  let found = false
  doc.descendants((node) => {
    if (found) return false
    if (node.isAtom || node.type === N.table) found = true
    return !found
  })
  return found
}

export function createEditor(parent: HTMLElement, options: EditorOptions): PageEditor {
  const chips = new Chips(options.reader)
  let editable = options.editable
  // The box's name and what it says while empty, which can change (`setWords`).
  let words = { label: options.label, placeholder: options.placeholder }

  /** Where a table's menu opens, under the cell it is for (the menu leaves it in sight): the part of
   * the cell its box shows, if the page shows that part. */
  function cellBox(pos: number): Box | null {
    const table = view.state.doc.nodeAt(pos)
    if (table === null || table.type !== N.table) return null
    const { row, column } = menuCell(view.state, pos)
    const map = TableMap.get(table)
    const cell = view.nodeDOM(pos + 1 + map.map[row * map.width + column]!)
    const wrap = view.nodeDOM(pos)
    if (!(cell instanceof HTMLElement) || !(wrap instanceof HTMLElement)) return null
    const box = cell.getBoundingClientRect()
    const sight = wrap.getBoundingClientRect()
    const left = Math.max(box.left, sight.left)
    const right = Math.min(box.right, sight.right)
    const shown = left < right && box.bottom > 0 && box.top < window.innerHeight
    return shown ? { left, right, top: box.top, bottom: box.bottom } : null
  }

  /** The menu of the block at `pos`: shown as chosen, the handle beside it, the menu by its grip (a
   * table's under the cell it is for, while that shows). */
  function menuFor(pos: number) {
    view.dispatch(picking(view.state.tr, pos))
    let at: Box | null = cellBox(pos) ?? gripBox(view)
    if (at === null) {
      try {
        at = view.coordsAtPos(view.state.selection.head)
      } catch {
        return
      }
    }
    options.onmenu(pos, { left: at.left, right: at.right, top: at.top, bottom: at.bottom })
  }

  /** The menus' keys: Cmd-/ opens the menu of the block the caret is in, Cmd-K the bar's link
   * field while text is chosen (else the app's search, as everywhere). */
  const menuKeys = keymap({
    'Mod-/': (state) => {
      const block = chosenBlock(state)
      if (block === null) return false
      menuFor(block.pos)
      return true
    },
    'Mod-k': (state) => {
      if (chosenMarks(state) === null) return false
      options.onlink()
      return true
    },
  })

  function takeFiles(list: FileList | undefined): boolean {
    if (options.onfiles === undefined || list === undefined || list.length === 0 || !editable) return false
    options.onfiles([...list])
    return true
  }

  const view: EditorView = new EditorView(parent, {
    state: EditorState.create({
      doc: readPage(options.text),
      plugins: [
        shortcuts(),
        menuKeys,
        ...keys(options.mac),
        history(),
        blocks(() => chips.reader),
        placeholder(() => words.placeholder),
        dropCursor({ color: 'var(--acc)', width: 2 }),
        gapCursor(),
        new Plugin({ props: clipboard }),
        ...(options.handles === false ? [] : [handles({ mac: options.mac, onmenu: menuFor, text: copiedText })]),
        tableShapes(),
        // Last, as its guide says: it takes keys and the mouse in tables broadly.
        tableEditing(),
      ],
    }),
    nodeViews: { ...directed, mention: (node) => new Chip(node, chips) },
    editable: () => editable,
    attributes: () => ({
      class: 'md pm',
      role: 'textbox',
      'aria-multiline': 'true',
      'aria-label': words.label,
      'aria-autocomplete': 'list',
      // Read-only (offline), it still takes the caret and keys, as a read-only text field: typing
      // there is not the app's shortcuts.
      ...(editable ? {} : { 'aria-readonly': 'true', tabindex: '0' }),
    }),
    handleKeyDown: (_view, e) => options.onkey(e),
    // Files pasted or dropped: the page puts them in where the caret is (dropped, where they fell).
    handlePaste: (_view, e) => takeFiles(e.clipboardData?.files),
    handleDrop: (_view, e) => {
      const files = (e as DragEvent).dataTransfer?.files
      if (options.onfiles === undefined || files === undefined || files.length === 0) return false
      const at = view.posAtCoords({ left: (e as DragEvent).clientX, top: (e as DragEvent).clientY })
      if (at !== null) view.dispatch(view.state.tr.setSelection(TextSelection.near(view.state.doc.resolve(at.pos))))
      return takeFiles(files)
    },
    handleDOMEvents: {
      // Escape that nothing of the editor's own uses goes on to the page (the sheet around a work
      // item's notes closes), which ProseMirror would otherwise stop.
      keydown: (_view, e) => {
        if (e.key !== 'Escape' || e.isComposing) return false
        if (options.onkey(e)) e.preventDefault()
        return true
      },
      focus: () => {
        options.onfocus()
        return false
      },
      blur: () => {
        options.onblur()
        return false
      },
      // A checklist item's box ticks with a click, and the caret stays where it was.
      mousedown: (_view, e) => {
        const box = e.target instanceof Element ? e.target.closest('.check') : null
        if (box === null || e.button !== 0 || !editable) return false
        e.preventDefault()
        const tr = tickedAt(view, box)
        if (tr !== null) view.dispatch(tr)
        return true
      },
      // A link in the text is text to edit there, not a way to leave the page (a mention's chip is).
      // Cmd-click (Ctrl elsewhere) follows it, as in Notion: one into the app opens there (a work
      // item's id, its sheet), one elsewhere in a new tab.
      click: (_view, e) => {
        const mod = options.mac ? e.metaKey : e.ctrlKey
        const ref = e.target instanceof Element ? e.target.closest<HTMLElement>('.ref-link[data-ref]') : null
        if (ref !== null && mod) {
          e.preventDefault()
          options.open?.(`${location.pathname}?item=${ref.dataset.ref}`)
          return true
        }
        const link = e.target instanceof Element ? e.target.closest('a') : null
        if (link === null || link.closest('[contenteditable="false"]') !== null) return false
        if (!mod) {
          e.preventDefault()
          return false
        }
        const plain = { button: e.button, metaKey: false, ctrlKey: false, shiftKey: e.shiftKey, altKey: e.altKey, defaultPrevented: false }
        const address = inAppTarget(plain, { href: link.href, target: '', download: false }, location.origin)
        if (address !== null && options.open !== undefined) {
          e.preventDefault()
          options.open(address)
        }
        return false
      },
    },
    dispatchTransaction(tr) {
      const before = view.state
      view.updateState(before.apply(tr))
      if (view.state.doc !== before.doc && !replaced(tr)) options.onchange(writePage(view.state.doc))
      else if (!view.state.selection.eq(before.selection)) options.oncaret()
    },
  })

  return {
    set(text) {
      const tr = replacing(view.state, text)
      if (tr !== null) view.dispatch(tr)
    },
    typing() {
      return typingAt(view.state)
    },
    mention(from, what) {
      const tr = mentionWritten(view.state, from, what)
      if (tr !== null) view.dispatch(tr)
    },
    slash(from, kind) {
      const tr = slashed(view.state, from, kind)
      if (tr !== null) view.dispatch(tr)
    },
    block(pos) {
      const info = blockInfo(view.state, pos)
      if (info === null) return null
      const dom = view.nodeDOM(pos)
      return { ...info, rtl: dom instanceof HTMLElement && getComputedStyle(dom).direction === 'rtl' }
    },
    act(what) {
      const pos = pickedAt(view.state)
      if (pos === null) return
      // From the block, so what it does goes on from there.
      const into = caretInto(view.state, pos)
      if (into !== null) view.dispatch(into)
      view.dispatch(picking(acted(view.state, pos, what) ?? view.state.tr, null))
      view.focus()
    },
    closeMenu(back) {
      const pos = pickedAt(view.state)
      const into = back && pos !== null ? caretInto(view.state, pos) : null
      view.dispatch(picking(into ?? view.state.tr, null))
      if (back) view.focus()
    },
    chosen() {
      const marks = chosenMarks(view.state)
      if (marks === null) return null
      try {
        return { marks, box: chosenBox(view) }
      } catch {
        return null
      }
    },
    toggle(name) {
      const tr = toggled(view.state, name)
      if (tr !== null) view.dispatch(tr)
    },
    link(href) {
      const tr = linked(view.state, href)
      if (tr !== null) view.dispatch(tr)
    },
    insertFiles(files) {
      const tr = filesInserted(view.state, files)
      if (tr !== null) view.dispatch(tr.scrollIntoView())
    },
    inListOrCode() {
      const { $head } = view.state.selection
      if ($head.parent.type.spec.code === true) return true
      for (let d = $head.depth; d > 0; d--) if ($head.node(d).type === N.list_item) return true
      return false
    },
    isEmpty() {
      return view.state.doc.textContent.trim() === '' && !hasAtoms(view.state.doc)
    },
    hasFocus() {
      return view.hasFocus()
    },
    setReader(reader) {
      if (reader === chips.reader) return
      chips.read(reader)
      view.dispatch(readAgain(view.state.tr))
    },
    setWords(label, placeholder) {
      if (label === words.label && placeholder === words.placeholder) return
      words = { label, placeholder }
      view.dispatch(view.state.tr.setMeta('words', true))
    },
    setEditable(on) {
      if (on === editable) return
      editable = on
      // Able to have the keyboard first: the browser takes it from text that stops being editable
      // unless it can still have it (then it stays, as in a read-only field).
      if (!on) view.dom.tabIndex = 0
      view.setProps({ editable: () => editable })
    },
    focusEnd() {
      view.dispatch(view.state.tr.setSelection(Selection.atEnd(view.state.doc)))
      view.focus()
    },
    focus() {
      view.focus()
    },
    caretBox() {
      try {
        const at = view.coordsAtPos(view.state.selection.head)
        return { left: at.left, top: at.top, bottom: at.bottom }
      } catch {
        return null
      }
    },
    attributes(attrs) {
      for (const [name, value] of Object.entries(attrs)) {
        if (value === null) view.dom.removeAttribute(name)
        else view.dom.setAttribute(name, value)
      }
    },
    destroy() {
      view.destroy()
    },
  }
}

/** Files put in the text where the caret is: each as its mention (an image shows, a file is a chip),
 * then a space. In code they go after the code's block; an image, as Notion's, on a line of its own
 * after the caret's block, unless that block is empty. */
export function filesInserted(
  state: EditorState,
  files: readonly { kind: 'image' | 'file'; id: string; label: string }[],
): Transaction | null {
  if (files.length === 0) return null
  const { $from } = state.selection
  const marks = $from.marks().filter((m) => m.type !== M.link && m.type !== M.code)
  const nodes: Node[] = []
  for (const f of files) {
    nodes.push(N.mention.create({ kind: f.kind, id: f.id, label: f.label }, null, marks), schema.text(' ', marks))
  }
  const tr = state.tr
  const image = files.some((f) => f.kind === 'image')
  const empty = $from.parent.content.size === 0
  if ($from.parent.type.spec.code === true || (image && !empty)) {
    const after = $from.after()
    tr.insert(after, N.paragraph.create(null, nodes))
    tr.setSelection(TextSelection.create(tr.doc, after + 1 + Fragment.from(nodes).size))
  } else {
    tr.replaceWith(state.selection.from, state.selection.to, nodes)
  }
  return tr
}
