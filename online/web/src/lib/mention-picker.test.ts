import { describe, expect, it } from 'vitest'
import { moved, pick, picked, pickerFor, pickerKey, placeBy, type Picker } from './mention-picker'
import { mentionPeople } from './state/chat'
import { docMention, namedPage, namedPerson, personMention, storable } from './state/chat-rules'
import { GENERAL, MEMBER, OWNER, PLAN, SECRET, VIEWER, WEB, chatWorld, docsWorld, uid } from './state/fixtures'

const snap = chatWorld(OWNER)
const pool = mentionPeople(snap, snap.channels[uid(GENERAL)]!)

describe('what @ offers while someone writes', () => {
  it('offers what matches the words typed after an @ that starts a word', () => {
    const text = 'Thanks @ve'
    expect(pickerFor(snap, pool, uid(WEB), text, text.length)).toEqual({
      at: 7,
      items: [{ kind: 'person', id: uid(VIEWER) }],
      selected: 0,
    })
    expect(pickerFor(snap, pool, null, '@', 1)!.items.length, 'everything, after a bare @').toBeGreaterThan(2)
    expect(pickerFor(snap, pool, null, 'mail@ve', 7), 'not inside a word').toBeNull()
    expect(pickerFor(snap, pool, null, '@ve x', 5), 'the caret past a space').toBeNull()
    expect(pickerFor(snap, pool, null, '@ve x', 3), 'the caret back in the mention').not.toBeNull()
    expect(pickerFor(snap, pool, null, '@zzz', 4), 'nothing matches').toBeNull()
    expect(pickerFor(snap, pool, null, '@web-3', 6)!.items).toEqual([{ kind: 'task', id: uid(13) }])
    // The work items of the project nearby come first.
    const first = (near: number) => pickerFor(snap, pool, uid(near), '@', 1)!.items.find((i) => i.kind === 'task')
    expect(first(SECRET)).toEqual({ kind: 'task', id: uid(21) })
    expect(first(WEB)!.id).not.toBe(uid(21))
  })

  it('moves the choice round, and reads only the keys it uses', () => {
    const items = [
      { kind: 'person', id: uid(MEMBER) },
      { kind: 'task', id: uid(13) },
    ] as const
    const picker: Picker = { at: 0, items, selected: 0 }
    expect(moved(picker, 1).selected).toBe(1)
    expect(moved(moved(picker, 1), 1).selected).toBe(0)
    expect(moved(picker, -1).selected).toBe(1)
    const press = { key: 'Enter', shiftKey: false, altKey: false, ctrlKey: false, metaKey: false, isComposing: false }
    expect(pickerKey(press)).toBe('pick')
    expect(pickerKey({ ...press, key: 'Tab' })).toBe('pick')
    expect(pickerKey({ ...press, shiftKey: true }), 'Shift+Enter starts a line').toBeNull()
    expect(pickerKey({ ...press, key: 'ArrowDown' })).toBe('down')
    expect(pickerKey({ ...press, key: 'ArrowUp' })).toBe('up')
    expect(pickerKey({ ...press, key: 'Escape' })).toBe('close')
    expect(pickerKey({ ...press, isComposing: true }), 'an input method has the keys').toBeNull()
    expect(pickerKey({ ...press, metaKey: true })).toBeNull()
    expect(pickerKey({ ...press, key: 'a' })).toBeNull()
  })

  it('writes the pick over the @ and what was typed, and keeps the name for sending', () => {
    const text = 'Ask @ve about it'
    const picker = pickerFor(snap, pool, null, text, 7)!
    const done = pick(snap, picker, 0, text, 7, [])!
    expect(done.text).toBe('Ask @Vera Viewer  about it')
    expect(done.caret).toBe('Ask @Vera Viewer '.length)
    expect(done.named).toEqual([namedPerson(uid(VIEWER), 'Vera Viewer')])
    expect(storable(done.text, done.named)).toBe(`Ask ${personMention(uid(VIEWER), 'Vera Viewer')}  about it`)

    // A work item is written as its id, with no name to keep.
    const item = pick(snap, pickerFor(snap, pool, null, '@web-3', 6)!, 0, '@web-3', 6, done.named)!
    expect(item.text).toBe('@WEB-3 ')
    expect(item.named).toEqual(done.named)

    // Picked again, a name moves to the end (it wins over another of the same name).
    const omar = namedPerson(uid(MEMBER), 'Omar Member')
    const again = pick(snap, pickerFor(snap, pool, null, '@ve', 3)!, 0, '@ve', 3, [done.named[0]!, omar])!
    expect(again.named).toEqual([omar, done.named[0]])

    // What it names is gone, or there's no such choice.
    const gone = { ...snap, people: { ...snap.people } }
    delete gone.people[uid(VIEWER)]
    expect(pick(gone, picker, 0, text, 7, [])).toBeNull()
    expect(pick(snap, picker, 5, text, 7, [])).toBeNull()
  })

  it('writes a page by its title, which it stands for', () => {
    const pages = docsWorld(OWNER)
    const picker = pickerFor(pages, [], uid(WEB), 'See @laun', 9)!
    expect(picker.items).toEqual([{ kind: 'doc', id: uid(PLAN) }])
    const done = pick(pages, picker, 0, 'See @laun', 9, [])!
    expect(done.text).toBe('See @Launch plan ')
    expect(done.named).toEqual([namedPage(uid(PLAN), 'Launch plan')])
    expect(storable(done.text, done.named)).toBe(`See ${docMention(uid(PLAN), 'Launch plan')} `)
  })

  it('goes by the caret in a page’s editor: under its line high up, above it low down, inside the box', () => {
    const box = { left: 100, top: 50, width: 600, height: 500 }
    const caret = (left: number, top: number) => ({ left, top, bottom: top + 20 })
    expect(placeBy(caret(300, 100), box, 380)).toEqual({ x: 200, y: 74, up: false })
    expect(placeBy(caret(300, 400), box, 380), 'low down: above the line').toEqual({ x: 200, y: 346, up: true })
    expect(placeBy(caret(300, 320), box, 380).up, 'under it down to three fifths of the box').toBe(false)
    expect(placeBy(caret(300, 340), box, 380).up, 'above it past that').toBe(true)
    expect(placeBy(caret(650, 100), box, 380).x, 'never past the right edge').toBe(212)
    expect(placeBy(caret(90, 100), box, 380).x, 'never past the left edge').toBe(8)
    expect(placeBy(caret(300, 100), { ...box, width: 300 }, 380).x, 'a box narrower than the list').toBe(8)
  })

  it('goes by what is in sight of a box that scrolls: a long page’s', () => {
    // The page is 5,000 px tall, scrolled so that 1,000 px to 1,500 px of it are in sight.
    const box = { left: 100, top: -950, width: 600, height: 5000 }
    const sight = { top: 50, height: 500 }
    const caret = (top: number) => ({ left: 300, top, bottom: top + 20 })
    expect(placeBy(caret(100), box, 380, 8, sight)).toEqual({ x: 200, y: 1074, up: false })
    expect(placeBy(caret(400), box, 380, 8, sight), 'low in sight: above the line').toEqual({
      x: 200,
      y: 1346,
      up: true,
    })
    expect(placeBy(caret(400), box, 380).up, 'by the whole page, the same caret is high up').toBe(false)
  })

  it('writes a pick in a page’s editor: a person or a page as a mention, a work item as its id', () => {
    const text = 'Ask @ve'
    const picker = pickerFor(snap, pool, null, text, text.length)!
    expect(picked(snap, picker, 0)).toEqual({ kind: 'user', id: uid(VIEWER), label: 'Vera Viewer' })
    expect(picked(snap, pickerFor(snap, pool, null, '@web-3', 6)!, 0)).toEqual({ text: '@WEB-3' })
    const pages = docsWorld(OWNER)
    expect(picked(pages, pickerFor(pages, [], uid(WEB), '@laun', 5)!, 0)).toEqual({
      kind: 'doc',
      id: uid(PLAN),
      label: 'Launch plan',
    })
    // A name in brackets can't hold brackets: they're left out.
    const bracketed = {
      ...pages,
      docs: { ...pages.docs, [uid(PLAN)]: { ...pages.docs[uid(PLAN)]!, title: 'Launch [v2] plan' } },
    }
    expect(picked(bracketed, pickerFor(bracketed, [], uid(WEB), '@laun', 5)!, 0)).toMatchObject({
      label: 'Launch v2 plan',
    })
    // What it names is gone, or there's no such choice.
    const gone = { ...snap, people: { ...snap.people } }
    delete gone.people[uid(VIEWER)]
    expect(picked(gone, picker, 0)).toBeNull()
    expect(picked(snap, picker, 5)).toBeNull()
  })
})
