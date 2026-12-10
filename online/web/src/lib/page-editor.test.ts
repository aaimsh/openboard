import { EditorSelection, EditorState, Transaction, type StateCommand } from '@codemirror/state'
import { EditorView } from '@codemirror/view'
import { describe, expect, test } from 'vitest'
import { deleteLetter, difference, newLine } from './page-editor'

/** Runs `command` on `text`, where `|` is the caret, or `[` and `]` are around the chosen text,
 * and says what it made of it, written the same way. */
function run(command: StateCommand, text: string, readOnly = false) {
  const caret = text.indexOf('|')
  const doc = text.replace(/[|[\]]/g, '')
  const selection =
    caret >= 0 ? EditorSelection.cursor(caret) : EditorSelection.range(text.indexOf('['), text.indexOf(']') - 1)
  const state = EditorState.create({ doc, selection, extensions: EditorState.readOnly.of(readOnly) })
  const sent: Transaction[] = []
  const done = command({ state, dispatch: (tr) => sent.push(tr) })
  const tr = sent[0]
  return {
    done,
    sent: sent.length,
    text: tr && written(tr.state),
    event: tr?.annotation(Transaction.userEvent),
    announced: tr?.effects.some((e) => e.is(EditorView.announce)) ?? false,
  }
}

function written(state: EditorState): string {
  const { from, to, empty } = state.selection.main
  const doc = state.doc.toString()
  if (empty) return doc.slice(0, from) + '|' + doc.slice(from)
  return doc.slice(0, from) + '[' + doc.slice(from, to) + ']' + doc.slice(to)
}

describe('the page editor’s keys', () => {
  test('Return starts a line as typed, without indenting it as code', () => {
    expect(run(newLine, 'one|')).toMatchObject({ done: true, text: 'one\n|', event: 'input' })
    expect(run(newLine, '  - item|')).toMatchObject({ text: '  - item\n|' })
    expect(run(newLine, 'a[bc]d')).toMatchObject({ text: 'a\n|d' })
    expect(run(newLine, 'one|', true)).toEqual({
      done: false,
      sent: 0,
      text: undefined,
      event: undefined,
      announced: false,
    })
  })

  test('Backspace takes the letter before the caret, a mark at a time, or the line break', () => {
    const back = deleteLetter(false)
    expect(run(back, 'ab|c')).toMatchObject({ done: true, text: 'a|c', event: 'delete.backward', announced: false })
    expect(run(back, 'one\n|two')).toMatchObject({ text: 'one|two' })
    expect(run(back, '|one')).toMatchObject({ done: false, sent: 0 })
    expect(run(back, '|one\ntwo')).toMatchObject({ done: false, sent: 0 })
    // بَ is the letter and its fatha: the fatha goes first, then the letter.
    expect(run(back, 'بَ|')).toMatchObject({ text: 'ب|' })
    expect(run(back, 'ب|')).toMatchObject({ text: '|' })
    // An emoji goes whole: one drawn in two halves, one with its variation selector, one joined.
    expect(run(back, 'a😀|')).toMatchObject({ text: 'a|' })
    expect(run(back, 'a❤️|')).toMatchObject({ text: 'a|' })
    expect(run(back, 'a👩‍💻|')).toMatchObject({ text: 'a|' })
    expect(run(back, 'ab|', true)).toMatchObject({ done: false, sent: 0 })
  })

  test('Delete takes the letter after the caret with its marks, or the line break', () => {
    const forward = deleteLetter(true)
    expect(run(forward, 'a|bc')).toMatchObject({ done: true, text: 'a|c', event: 'delete.forward', announced: false })
    expect(run(forward, 'one|\ntwo')).toMatchObject({ text: 'one|two' })
    expect(run(forward, 'one|')).toMatchObject({ done: false, sent: 0 })
    expect(run(forward, 'one\ntwo|')).toMatchObject({ done: false, sent: 0 })
    expect(run(forward, '|بَت')).toMatchObject({ text: '|ت' })
    expect(run(forward, '|😀x')).toMatchObject({ text: '|x' })
    expect(run(forward, '|ab', true)).toMatchObject({ done: false, sent: 0 })
  })

  test('either takes the chosen text, and says so to screen readers', () => {
    for (const forward of [false, true]) {
      expect(run(deleteLetter(forward), 'o[ne t]wo')).toMatchObject({
        done: true,
        text: 'o|wo',
        event: 'delete.selection',
        announced: true,
      })
    }
  })
})

describe('text replaced other than by typing', () => {
  test('replaces only what changed, between what stayed the same', () => {
    expect(difference('same', 'same')).toBeNull()
    expect(difference('Hello world', 'Hello brave world')).toEqual({ from: 6, to: 6, insert: 'brave ' })
    expect(difference('abcdef', 'abef')).toEqual({ from: 2, to: 4, insert: '' })
    expect(difference('abc', 'xyz')).toEqual({ from: 0, to: 3, insert: 'xyz' })
    expect(difference('aaa', 'aaaa')).toEqual({ from: 3, to: 3, insert: 'a' })
    expect(difference('', 'x')).toEqual({ from: 0, to: 0, insert: 'x' })
    expect(difference('x', '')).toEqual({ from: 0, to: 1, insert: '' })
    expect(difference('one two', 'one, two')).toEqual({ from: 3, to: 3, insert: ',' })
  })
})
