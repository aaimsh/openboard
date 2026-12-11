// A page's editor (W7): the page as it reads, edited in place, as in Notion. ProseMirror, in a chunk
// of its own (with its styles) that loads when editing first starts, so reading a page never loads
// it. The page stays Markdown: the editor shows what its text reads as (`page-doc.ts`), and each
// change is written back, the blocks it didn't touch as they were written. What typing does is in
// `page-rules.ts`; each block's direction and a checklist item's box in `page-blocks.ts`. Mentions
// show as the formatted page shows them. Pasted Markdown is read as Markdown, and what is copied
// goes as Markdown. What `@` offers takes the keys it uses before the editor does.
import './page-editor.css'
import { dropCursor } from 'prosemirror-dropcursor'
import { gapCursor } from 'prosemirror-gapcursor'
import { history } from 'prosemirror-history'
import { Fragment, Node, Slice, type Mark } from 'prosemirror-model'
import { EditorState, Plugin, TextSelection, type Transaction } from 'prosemirror-state'
import { tableEditing } from 'prosemirror-tables'
import { StepMap } from 'prosemirror-transform'
import { EditorView, type EditorProps, type NodeView } from 'prosemirror-view'
import { mentionChip, type Reader } from './markdown'
import type { Picked } from './mention-picker'
import { blocks, directed, placeholder, readAgain } from './page-blocks'
import { readPage, schema, writePage } from './page-doc'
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
  /** The keyboard left the editor. */
  onblur(): void
}

/** What is being written at the caret, for what `@` offers: its block's text up to the caret (a
 * mention as U+FFFC, a line break as `\n`, so each takes one place, as in the page), and where in
 * the page that text starts. */
export interface Typing {
  text: string
  start: number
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
  /** Who and what mentions name now: their chips show it. */
  setReader(reader: Reader): void
  /** Whether it can be typed in. */
  setEditable(on: boolean): void
  focus(): void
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
    const html = mentionChip(this.chips.reader, kind === 'doc' ? 'doc' : 'user', id, label)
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
    const doc =
      block === null
        ? N.doc.createChecked(null, slice.content)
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
  handlePaste(view, event) {
    const data = event.clipboardData
    if (data === null || view.state.selection.$from.parent.type.spec.code === true) return false
    const text = data.getData('text/plain')
    if (!markdownPasted(data.getData('text/html'), text)) return false
    const slice = pastedSlice(text)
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
  return { text, start: $at.start() }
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

export function createEditor(parent: HTMLElement, options: EditorOptions): PageEditor {
  const chips = new Chips(options.reader)
  let editable = options.editable

  const view: EditorView = new EditorView(parent, {
    state: EditorState.create({
      doc: readPage(options.text),
      plugins: [
        shortcuts(),
        ...keys(options.mac),
        history(),
        blocks(() => chips.reader),
        placeholder(options.placeholder),
        dropCursor({ color: 'var(--acc)', width: 2 }),
        gapCursor(),
        new Plugin({ props: clipboard }),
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
      'aria-label': options.label,
      'aria-autocomplete': 'list',
      // Read-only (offline), it still takes the caret and keys, as a read-only text field: typing
      // there is not the app's shortcuts.
      ...(editable ? {} : { 'aria-readonly': 'true', tabindex: '0' }),
    }),
    handleKeyDown: (_view, e) => options.onkey(e),
    handleDOMEvents: {
      blur: () => {
        options.onblur()
        return false
      },
      // A link in the text is text to edit there, not a way to leave the page (a mention's chip is).
      click: (_view, e) => {
        const link = e.target instanceof Element ? e.target.closest('a') : null
        if (link !== null && link.closest('[contenteditable="false"]') === null && !e.metaKey && !e.ctrlKey) {
          e.preventDefault()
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
    setReader(reader) {
      if (reader === chips.reader) return
      chips.read(reader)
      view.dispatch(readAgain(view.state.tr))
    },
    setEditable(on) {
      if (on === editable) return
      editable = on
      // Able to have the keyboard first: the browser takes it from text that stops being editable
      // unless it can still have it (then it stays, as in a read-only field).
      if (!on) view.dom.tabIndex = 0
      view.setProps({ editable: () => editable })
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
