// A page's editor (the prototype's textarea, M5's Markdown editor): CodeMirror 6, in a chunk of its
// own that loads when editing first starts, so reading a page never loads it. Each line takes the
// direction of its first letter (a checklist item's after its box), as the formatted text beside it
// does, and long lines wrap. The keys work as in any text box, with Undo and Redo; Tab is left to
// the browser, so the keyboard can leave the editor. What `@` offers takes the keys it uses before
// the editor does.
import {
  cursorCharLeft,
  cursorCharRight,
  cursorDocEnd,
  cursorDocStart,
  cursorGroupLeft,
  cursorGroupRight,
  cursorLineBoundaryBackward,
  cursorLineBoundaryForward,
  cursorLineBoundaryLeft,
  cursorLineBoundaryRight,
  cursorLineDown,
  cursorLineEnd,
  cursorLineStart,
  cursorLineUp,
  cursorPageDown,
  cursorPageUp,
  deleteGroupBackward,
  deleteGroupForward,
  deleteLineBoundaryBackward,
  deleteLineBoundaryForward,
  deleteToLineEnd,
  history,
  historyKeymap,
  selectAll,
  selectCharLeft,
  selectCharRight,
  selectDocEnd,
  selectDocStart,
  selectGroupLeft,
  selectGroupRight,
  selectLineBoundaryBackward,
  selectLineBoundaryForward,
  selectLineBoundaryLeft,
  selectLineBoundaryRight,
  selectLineDown,
  selectLineEnd,
  selectLineStart,
  selectLineUp,
  selectPageDown,
  selectPageUp,
  splitLine,
  transposeChars,
} from '@codemirror/commands'
import {
  Compartment,
  EditorSelection,
  EditorState,
  Prec,
  RangeSetBuilder,
  Transaction,
  findClusterBreak,
  type StateCommand,
} from '@codemirror/state'
import {
  Decoration,
  EditorView,
  ViewPlugin,
  keymap,
  placeholder as hint,
  type DecorationSet,
  type KeyBinding,
  type ViewUpdate,
} from '@codemirror/view'
import { firstStrong } from './markdown'

export interface EditorOptions {
  /** The text it starts with. */
  text: string
  /** The text box's name (its aria-label). */
  label: string
  placeholder: string
  /** Whether it can be typed in now (not while offline). */
  editable: boolean
  /** The person changed the text (typing, pasting, Undo): the whole text, and where the caret is
   * (null while text is chosen). */
  onchange(text: string, caret: number | null): void
  /** The caret moved, or text was chosen, without the text changing. */
  oncaret(text: string, caret: number | null): void
  /** A key, before the editor takes it: true when it was used. */
  onkey(e: KeyboardEvent): boolean
  /** The keyboard left the editor. */
  onblur(): void
}

export interface PageEditor {
  /** Shows `text`, replaced other than by typing (someone's save followed, a conflict settled): not
   * the person's change, and not something Undo takes back. The caret keeps its place in what
   * stayed the same. */
  set(text: string): void
  /** Writes `insert` over `from`..`to` as the person's own change (what `@` picked), the caret
   * after it. */
  write(from: number, to: number, insert: string): void
  /** Whether it can be typed in. */
  setEditable(on: boolean): void
  focus(): void
  /** Where the caret is drawn, as the page measures it, if it is in sight. */
  caretBox(): { left: number; top: number; bottom: number } | null
  /** Sets (or, with null, removes) attributes of the text box: the list `@` offers, which it
   * controls, and which of its options is chosen. */
  attributes(attrs: Record<string, string | null>): void
  destroy(): void
}

/** Return: a new line as typed, without indenting it as code (Markdown's indents are the person's).
 * Nothing while the page can't be typed in. */
export const newLine: StateCommand = ({ state, dispatch }) => {
  if (state.readOnly) return false
  dispatch(state.update(state.replaceSelection(state.lineBreak), { scrollIntoView: true, userEvent: 'input' }))
  return true
}

/** Where deleting one letter from `at` ends: the letter before it (Backspace) or after it
 * (Delete), or the line break there. Backspace takes a letter's marks (harakat, accents) one at a
 * time, as the browser's own text boxes do, and Delete takes the letter with its marks; both take
 * an emoji whole. As CodeMirror's own commands, without their indenting of code. */
function letterEnd(state: EditorState, at: number, forward: boolean): number {
  const line = state.doc.lineAt(at)
  const end = findClusterBreak(line.text, at - line.from, forward, forward) + line.from
  if (end === at) return line.number === (forward ? state.doc.lines : 1) ? at : at + (forward ? 1 : -1)
  // An emoji's variation selector (U+FE0F) goes with the emoji before it.
  if (!forward && /[\ufe00-\ufe0f]/.test(line.text.slice(end - line.from, at - line.from))) {
    return findClusterBreak(line.text, end - line.from, false, false) + line.from
  }
  return end
}

/** Backspace (`forward` false) and Delete: the chosen text, or else the letter before or after the
 * caret. Nothing while the page can't be typed in. (CodeMirror's own commands bring in its support
 * for code languages, which a page doesn't use: a fifth more to download.) */
export function deleteLetter(forward: boolean): StateCommand {
  return ({ state, dispatch }) => {
    if (state.readOnly) return false
    let event = 'delete.selection'
    const changes = state.changeByRange((range) => {
      let { from, to } = range
      if (range.empty) {
        const end = letterEnd(state, from, forward)
        if (end !== from) event = forward ? 'delete.forward' : 'delete.backward'
        from = Math.min(from, end)
        to = Math.max(to, end)
      }
      if (from === to) return { range }
      return { changes: { from, to }, range: EditorSelection.cursor(from, from < range.head ? -1 : 1) }
    })
    if (changes.changes.empty) return false
    const said = event === 'delete.selection' ? EditorView.announce.of(state.phrase('Selection deleted')) : []
    dispatch(state.update(changes, { scrollIntoView: true, userEvent: event, effects: said }))
    return true
  }
}

const deleteBackward = deleteLetter(false)
const deleteForward = deleteLetter(true)

/** The keys of any text box (CodeMirror's standard keymap, with the Mac's Emacs-style keys), with
 * Return and deleting a letter as above. */
const keys: KeyBinding[] = [
  { key: 'ArrowLeft', run: cursorCharLeft, shift: selectCharLeft, preventDefault: true },
  { key: 'Mod-ArrowLeft', mac: 'Alt-ArrowLeft', run: cursorGroupLeft, shift: selectGroupLeft, preventDefault: true },
  { mac: 'Cmd-ArrowLeft', run: cursorLineBoundaryLeft, shift: selectLineBoundaryLeft, preventDefault: true },
  { key: 'ArrowRight', run: cursorCharRight, shift: selectCharRight, preventDefault: true },
  {
    key: 'Mod-ArrowRight',
    mac: 'Alt-ArrowRight',
    run: cursorGroupRight,
    shift: selectGroupRight,
    preventDefault: true,
  },
  { mac: 'Cmd-ArrowRight', run: cursorLineBoundaryRight, shift: selectLineBoundaryRight, preventDefault: true },
  { key: 'ArrowUp', run: cursorLineUp, shift: selectLineUp, preventDefault: true },
  { mac: 'Cmd-ArrowUp', run: cursorDocStart, shift: selectDocStart },
  { mac: 'Ctrl-ArrowUp', run: cursorPageUp, shift: selectPageUp },
  { key: 'ArrowDown', run: cursorLineDown, shift: selectLineDown, preventDefault: true },
  { mac: 'Cmd-ArrowDown', run: cursorDocEnd, shift: selectDocEnd },
  { mac: 'Ctrl-ArrowDown', run: cursorPageDown, shift: selectPageDown },
  { key: 'PageUp', run: cursorPageUp, shift: selectPageUp },
  { key: 'PageDown', run: cursorPageDown, shift: selectPageDown },
  { key: 'Home', run: cursorLineBoundaryBackward, shift: selectLineBoundaryBackward, preventDefault: true },
  { key: 'Mod-Home', run: cursorDocStart, shift: selectDocStart },
  { key: 'End', run: cursorLineBoundaryForward, shift: selectLineBoundaryForward, preventDefault: true },
  { key: 'Mod-End', run: cursorDocEnd, shift: selectDocEnd },
  { key: 'Enter', run: newLine, shift: newLine },
  { key: 'Mod-a', run: selectAll },
  { key: 'Backspace', run: deleteBackward, shift: deleteBackward, preventDefault: true },
  { key: 'Delete', run: deleteForward, preventDefault: true },
  { key: 'Mod-Backspace', mac: 'Alt-Backspace', run: deleteGroupBackward, preventDefault: true },
  { key: 'Mod-Delete', mac: 'Alt-Delete', run: deleteGroupForward, preventDefault: true },
  { mac: 'Mod-Backspace', run: deleteLineBoundaryBackward, preventDefault: true },
  { mac: 'Mod-Delete', run: deleteLineBoundaryForward, preventDefault: true },
  { mac: 'Ctrl-b', run: cursorCharLeft, shift: selectCharLeft },
  { mac: 'Ctrl-f', run: cursorCharRight, shift: selectCharRight },
  { mac: 'Ctrl-p', run: cursorLineUp, shift: selectLineUp },
  { mac: 'Ctrl-n', run: cursorLineDown, shift: selectLineDown },
  { mac: 'Ctrl-a', run: cursorLineStart, shift: selectLineStart },
  { mac: 'Ctrl-e', run: cursorLineEnd, shift: selectLineEnd },
  { mac: 'Ctrl-d', run: deleteForward },
  { mac: 'Ctrl-h', run: deleteBackward },
  { mac: 'Ctrl-k', run: deleteToLineEnd },
  { mac: 'Ctrl-Alt-h', run: deleteGroupBackward },
  { mac: 'Ctrl-o', run: splitLine },
  { mac: 'Ctrl-t', run: transposeChars },
  { mac: 'Ctrl-v', run: cursorPageDown },
]

/** A checklist item up to its box (`- [x]`), as markdown-it reads a list item and the formatted
 * text a box (`markdown.ts`). */
const CHECKLIST = /^[ \t]*(?:>[ \t]?)*[ \t]*(?:[-+*]|[0-9]{1,9}[.)])[ \t]+\[[ xX]\](?=[ \t]|$)/

/** The direction a line reads in: that of its first letter, which the browser finds (`auto`); a
 * checklist item's, that of its first letter after its box, as in the formatted text (the x of a
 * done item is no letter of the line's). */
export function lineDirection(text: string): 'rtl' | 'ltr' | 'auto' {
  const box = CHECKLIST.exec(text)
  return (box === null ? null : firstStrong(text.slice(box[0].length))) ?? 'auto'
}

/** Each line's direction, which the editor reads per line. */
const LINES = {
  rtl: Decoration.line({ attributes: { dir: 'rtl' } }),
  ltr: Decoration.line({ attributes: { dir: 'ltr' } }),
  auto: Decoration.line({ attributes: { dir: 'auto' } }),
}

function lineDirections(view: EditorView): DecorationSet {
  const lines = new RangeSetBuilder<Decoration>()
  let last = -1
  // Only the lines drawn: a long page draws only what is in sight.
  for (const { from, to } of view.visibleRanges) {
    for (let at = from; at <= to; ) {
      const line = view.state.doc.lineAt(at)
      if (line.from > last) lines.add(line.from, line.from, LINES[lineDirection(line.text)])
      last = line.from
      at = line.to + 1
    }
  }
  return lines.finish()
}

const directions = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet
    constructor(view: EditorView) {
      this.decorations = lineDirections(view)
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.viewportChanged) this.decorations = lineDirections(u.view)
    }
  },
  { decorations: (p) => p.decorations },
)

/** The prototype's editor: the panel's color, IBM Plex Mono (and Plex Sans Arabic for Arabic) at
 * 13 px, the lines 1.7 apart, 20 px by 24 px of room around the text. */
const look = EditorView.theme({
  '&': { height: '100%', background: 'var(--panel)', color: 'var(--ink)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': {
    fontFamily: '"IBM Plex Mono", "IBM Plex Sans Arabic", monospace',
    fontSize: '13px',
    lineHeight: '1.7',
    overflow: 'auto',
  },
  '.cm-content': { padding: '20px 24px', caretColor: 'var(--ink)' },
  '.cm-line': { padding: '0' },
  '.cm-placeholder': { color: 'var(--faint)' },
})

/** What turns `now` into `next`: only the part between what they start and end with alike, so
 * the caret keeps its place in the rest. Null when they are the same. */
export function difference(now: string, next: string): { from: number; to: number; insert: string } | null {
  if (now === next) return null
  let from = 0
  const shorter = Math.min(now.length, next.length)
  while (from < shorter && now.charCodeAt(from) === next.charCodeAt(from)) from++
  let to = now.length
  let end = next.length
  while (to > from && end > from && now.charCodeAt(to - 1) === next.charCodeAt(end - 1)) {
    to--
    end--
  }
  return { from, to, insert: next.slice(from, end) }
}

/** Where the caret is, or null while text is chosen. */
function caretOf(state: EditorState): number | null {
  const main = state.selection.main
  return main.empty ? main.head : null
}

export function createEditor(parent: HTMLElement, options: EditorOptions): PageEditor {
  const editable = new Compartment()
  const view = new EditorView({
    parent,
    state: EditorState.create({
      doc: options.text,
      extensions: [
        Prec.highest(
          EditorView.domEventHandlers({
            keydown(e) {
              if (!options.onkey(e)) return false
              e.preventDefault()
              return true
            },
          }),
        ),
        history(),
        keymap.of([...keys, ...historyKeymap]),
        EditorView.lineWrapping,
        EditorView.perLineTextDirection.of(true),
        directions,
        hint(options.placeholder),
        EditorView.contentAttributes.of({
          'aria-label': options.label,
          'aria-autocomplete': 'list',
          spellcheck: 'false',
        }),
        editable.of(EditorState.readOnly.of(!options.editable)),
        look,
        EditorView.updateListener.of((u) => {
          const text = () => u.state.doc.toString()
          if (u.docChanged && !u.transactions.some((t) => t.annotation(Transaction.remote) === true)) {
            options.onchange(text(), caretOf(u.state))
          } else if (u.selectionSet) {
            options.oncaret(text(), caretOf(u.state))
          }
          if (u.focusChanged && !u.view.hasFocus) options.onblur()
        }),
      ],
    }),
  })

  return {
    set(text) {
      const change = difference(view.state.doc.toString(), text)
      if (change === null) return
      view.dispatch({
        changes: change,
        annotations: [Transaction.remote.of(true), Transaction.addToHistory.of(false)],
      })
    },
    write(from, to, insert) {
      view.dispatch({
        changes: { from, to, insert },
        selection: { anchor: from + insert.length },
        userEvent: 'input.complete',
        scrollIntoView: true,
      })
    },
    setEditable(on) {
      view.dispatch({ effects: editable.reconfigure(EditorState.readOnly.of(!on)) })
    },
    focus() {
      view.focus()
    },
    caretBox() {
      const at = view.coordsAtPos(view.state.selection.main.head)
      return at === null ? null : { left: at.left, top: at.top, bottom: at.bottom }
    },
    attributes(attrs) {
      for (const [name, value] of Object.entries(attrs)) {
        if (value === null) view.contentDOM.removeAttribute(name)
        else view.contentDOM.setAttribute(name, value)
      }
    },
    destroy() {
      view.destroy()
    },
  }
}
