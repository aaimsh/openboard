import { describe, expect, it } from 'vitest'
import { moved } from './mention-picker'
import { KINDS, TURN_INTO, kindsFor, linkAddress, placeOver, slashFor, slashQuery } from './page-menus'

const ids = (query: string) => kindsFor(query).map((k) => k.id)

describe('the block menu on /', () => {
  it('opens for a / at a line’s start or after a space, following the words typed after it', () => {
    expect(slashQuery('/')).toEqual({ at: 0, query: '' })
    expect(slashQuery('Buy ink /')).toEqual({ at: 8, query: '' })
    expect(slashQuery('Buy ink /head')).toEqual({ at: 8, query: 'head' })
    expect(slashQuery('/numbered list')).toEqual({ at: 0, query: 'numbered list' })
    expect(slashQuery('/numbered '), 'a space between words').toEqual({ at: 0, query: 'numbered ' })
    expect(slashQuery('/to-do')).toEqual({ at: 0, query: 'to-do' })
    expect(slashQuery('one\n/h2'), 'after a line break').toEqual({ at: 4, query: 'h2' })
    expect(slashQuery('نص /قائ'), 'Arabic').toEqual({ at: 3, query: 'قائ' })
    expect(slashQuery('/اقْتِبَاس'), 'with its marks').toEqual({ at: 0, query: 'اقْتِبَاس' })
    expect(slashQuery('and/or'), 'inside a word').toBeNull()
    expect(slashQuery('https://ink.example'), 'in an address').toBeNull()
    expect(slashQuery('￼/'), 'right after a mention').toBeNull()
    expect(slashQuery('/ '), 'a space first').toBeNull()
    expect(slashQuery('/numbered  '), 'two spaces').toBeNull()
    expect(slashQuery('/h1.'), 'other characters').toBeNull()
    expect(slashQuery('/h1 x/'), 'only the last /').toBeNull()
    expect(slashQuery(`/${'a'.repeat(24)}`)).not.toBeNull()
    expect(slashQuery(`/${'a'.repeat(25)}`), 'too long to be asking').toBeNull()
    expect(slashQuery('/a b/'), 'a / in the words').toBeNull()
  })

  it('tells at once that a long word after a / with something else at its end asks for nothing', () => {
    // A pattern that could split the word into parts in many ways would try each (2^n for n letters).
    const started = performance.now()
    for (let n = 20; n <= 2000; n *= 10) {
      expect(slashQuery(`see /${'a'.repeat(n)}!`)).toBeNull()
      expect(slashQuery(`see /${'ab '.repeat(n)}x!`)).toBeNull()
      expect(slashQuery(`${' /a'.repeat(n)}`)).toEqual({ at: 3 * n - 2, query: 'a' })
    }
    expect(performance.now() - started).toBeLessThan(50)
  })

  it('finds kinds by the start of a word of their name or their other words, in English or Arabic', () => {
    expect(ids(''), 'all, as typed').toEqual(KINDS.map((k) => k.id))
    expect(ids('head')).toEqual(['h1', 'h2', 'h3'])
    expect(ids('h')).toEqual(['h1', 'h2', 'h3', 'rule'])
    expect(ids('Heading 2'), 'every word, in any case').toEqual(['h2'])
    expect(ids('list')).toEqual(['bullets', 'numbers', 'checklist'])
    expect(ids('ist'), 'a word’s start, not any part of it').toEqual([])
    expect(ids('todo')).toEqual(['checklist'])
    expect(ids('to-do')).toEqual(['checklist'])
    expect(ids('divider')).toEqual(['rule'])
    expect(ids('quote')).toEqual(['quote'])
    expect(ids('mention')).toEqual(['mention'])
    expect(ids('table')).toEqual(['table'])
    expect(ids('rows')).toEqual(['table'])
    expect(ids('co'), 'not a table’s cells').toEqual(['code'])
    expect(ids('جدول')).toEqual(['table'])
    expect(ids('zzz')).toEqual([])
    expect(ids('قائمة')).toEqual(['bullets', 'numbers', 'checklist'])
    expect(ids('قائمه'), 'as search folds ة').toEqual(['bullets', 'numbers', 'checklist'])
    expect(ids('قائمة مرقمة')).toEqual(['numbers'])
    expect(ids('عنوان')).toEqual(['h1', 'h2', 'h3'])
    expect(ids('عنوان ٢'), 'Arabic-Indic digits').toEqual(['h2'])
    expect(ids('اشارة'), 'alef without its hamza').toEqual(['mention'])
    expect(ids('اقْتِبَاس'), 'marks ignored').toEqual(['quote'])
    expect(ids('نص')).toEqual(['text'])
    expect(ids('كود')).toEqual(['code'])
    expect(ids('فاصل')).toEqual(['rule'])
    expect(ids('مهام')).toEqual(['checklist'])
    // Every kind is found by its own name and by an Arabic word.
    for (const kind of KINDS) {
      expect(ids(kind.label), kind.label).toContain(kind.id)
      const arabic = kind.words.split(' ').find((w) => /\p{Script=Arabic}/u.test(w))
      expect(arabic, kind.label).toBeDefined()
      expect(ids(arabic!), arabic).toContain(kind.id)
    }
  })

  it('shows what matches, one chosen, and not for a / that was dismissed', () => {
    expect(slashFor('Ink /quo')).toEqual({ at: 4, items: [KINDS.find((k) => k.id === 'quote')], selected: 0 })
    expect(slashFor('Ink /quo', 4), 'Escape closed it').toBeNull()
    expect(slashFor('Ink /quo', 3), 'another /').not.toBeNull()
    expect(slashFor('Ink /zzz'), 'nothing matches').toBeNull()
    const menu = slashFor('/')!
    expect(menu.items).toHaveLength(KINDS.length)
    expect(moved(menu, -1).selected, 'round from the first to the last').toBe(KINDS.length - 1)
    expect(moved(moved(menu, -1), 1).selected).toBe(0)
  })

  it('turns a block into the kinds of text it can be, not a table, a divider or a mention', () => {
    expect(TURN_INTO.map((k) => k.id)).toEqual([
      'text',
      'h1',
      'h2',
      'h3',
      'bullets',
      'numbers',
      'checklist',
      'quote',
      'code',
    ])
  })
})

describe('the bar over chosen text', () => {
  const box = { left: 50, top: 100, width: 600 }
  const size = { width: 200, height: 36 }

  it('goes over the middle of the text, inside the box', () => {
    const chosen = { left: 300, right: 400, top: 300, bottom: 320 }
    expect(placeOver(chosen, box, size, { top: 100 })).toEqual({ x: 200, y: 194, up: true })
    // Near an edge it stays inside, 8 px from it.
    expect(placeOver({ ...chosen, left: 60, right: 80 }, box, size, { top: 100 }).x).toBe(8)
    expect(placeOver({ ...chosen, left: 600, right: 640 }, box, size, { top: 100 }).x).toBe(392)
    // Chosen across lines, from the end of one to the start of another: the middle of both.
    expect(placeOver({ left: 500, right: 100, top: 300, bottom: 340 }, box, size, { top: 100 }).x).toBe(150)
  })

  it('goes under the text when there is no room above it in sight', () => {
    const chosen = { left: 300, right: 400, top: 300, bottom: 320 }
    expect(placeOver(chosen, box, size, { top: 248 })).toEqual({ x: 200, y: 194, up: true })
    expect(placeOver(chosen, box, size, { top: 249 })).toEqual({ x: 200, y: 226, up: false })
  })

  it('links to web and email addresses as typed, with https:// or mailto: put before', () => {
    expect(linkAddress('https://ink.example/a?b#c')).toBe('https://ink.example/a?b#c')
    expect(linkAddress('  HTTP://INK.EXAMPLE  ')).toBe('HTTP://INK.EXAMPLE')
    expect(linkAddress('ink.example/pads')).toBe('https://ink.example/pads')
    expect(linkAddress('ink.example:8080/pads'), 'a port is no scheme').toBe('https://ink.example:8080/pads')
    expect(linkAddress('localhost:5173')).toBe('https://localhost:5173')
    expect(linkAddress('mailto:ink@example.com')).toBe('mailto:ink@example.com')
    expect(linkAddress('ink@example.com')).toBe('mailto:ink@example.com')
    expect(linkAddress(''), 'none').toBe('')
    expect(linkAddress('   '), 'none').toBe('')
    expect(linkAddress('ink example'), 'spaces').toBeNull()
    expect(linkAddress('ftp://ink.example'), 'not shown as a link').toBeNull()
    expect(linkAddress('javascript:alert(1)')).toBeNull()
    expect(linkAddress('tel:+966500000000')).toBeNull()
    expect(linkAddress('http:ink.example'), 'no //').toBeNull()
    expect(linkAddress('https://'), 'no address').toBeNull()
    expect(linkAddress('mailto:')).toBeNull()
  })
})
