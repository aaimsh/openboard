// Ported from crates/ob-shared/src/docs.rs's tests, with the cases its Rust code writes
// (tests/spec/docs.json): pages' titles and text, the lease, the tree.
import { describe, expect, it } from 'vitest'
import spec from '../../../tests/spec/docs.json'
import type { DocLease } from '../types/DocLease'
import type { DocRecord } from '../types/DocRecord'
import {
  LEASE_SECONDS,
  MAX_DOC_BYTES,
  MAX_DOC_TITLE,
  docContent,
  docTitle,
  freeFor,
  holder,
  leaseUntil,
  siblings,
  subtree,
  tree,
  wouldCycle,
} from './docs-rules'
import { uid } from './fixtures'
import { Invalid } from './invalid'
import { byteLength } from './text'
import { timeAt } from './time'

/** Seconds after a moment, in milliseconds (the Rust tests' `at`). */
const base = Date.UTC(2027, 0, 15, 8, 0, 0)
const at = (s: number) => base + s * 1000

function page(id: number, project: number | null, parent: number | null, position: string): DocRecord {
  return {
    id: uid(id),
    project_id: project === null ? null : uid(project),
    parent_id: parent === null ? null : uid(parent),
    title: `page ${id}`,
    content: '',
    version: 1,
    position,
    archived_at: null,
    created_by: null,
    created_at: timeAt(at(0)),
    updated_by: null,
    updated_at: timeAt(at(0)),
  }
}

/** What a rule answered, as the cases write it: [as stored or null, why not or null]. */
function answer(result: string | Invalid): [string | null, string | null] {
  return result instanceof Invalid ? [null, result.message] : [result, null]
}

describe('page rules', () => {
  it('stores titles and text as the server does', () => {
    expect(spec.titles.length).toBeGreaterThan(10)
    for (const [text, stored, why] of spec.titles as [string, string | null, string | null][]) {
      expect(answer(docTitle(text)), JSON.stringify(text)).toEqual([stored, why])
    }
    for (const [text, stored, why] of spec.contents as [string, string | null, string | null][]) {
      expect(answer(docContent(text)), JSON.stringify(text)).toEqual([stored, why])
    }
  })

  it('trims titles and needs one, and keeps text as written up to its limit', () => {
    expect(docTitle('  Team handbook ')).toBe('Team handbook')
    expect((docTitle('   ') as Invalid).field).toBe('title')
    expect(docTitle('Launch\r\nplan\n'), 'a title is one line').toBe('Launch plan')
    expect(docTitle('ب'.repeat(MAX_DOC_TITLE))).toBe('ب'.repeat(MAX_DOC_TITLE))
    expect(docTitle('ب'.repeat(MAX_DOC_TITLE + 1))).toBeInstanceOf(Invalid)
    expect(docContent('  # Title\r\n\r\n- one  \n')).toBe('  # Title\n\n- one  \n')
    expect(docContent(''), 'a page may be empty').toBe('')
    expect(docContent('a'.repeat(MAX_DOC_BYTES))).toBe('a'.repeat(MAX_DOC_BYTES))
    const err = docContent('a'.repeat(MAX_DOC_BYTES + 1)) as Invalid
    expect([err.message, err.field]).toEqual(['A page holds at most 256 KB of text.', 'content'])
    // Arabic letters take two bytes each, and an emoji four.
    expect(docContent('ب'.repeat(MAX_DOC_BYTES / 2 + 1))).toBeInstanceOf(Invalid)
    expect(docContent('ب'.repeat(MAX_DOC_BYTES / 2))).not.toBeInstanceOf(Invalid)
    expect(docContent('😀'.repeat(MAX_DOC_BYTES / 4 + 1))).toBeInstanceOf(Invalid)
    expect(docContent('😀'.repeat(MAX_DOC_BYTES / 4))).not.toBeInstanceOf(Invalid)
    // Windows line ends are made plain before the text is measured.
    expect(docContent('a\r\n'.repeat(MAX_DOC_BYTES / 2))).not.toBeInstanceOf(Invalid)
  })

  it('counts text in UTF-8 bytes, as Rust does', () => {
    expect(byteLength('')).toBe(0)
    expect(byteLength('aéب€')).toBe(1 + 2 + 2 + 3)
    expect(byteLength('😀x')).toBe(5)
    // A surrogate without its pair is written as U+FFFD.
    expect(byteLength('\ud83d')).toBe(3)
    expect(byteLength('\ude00a')).toBe(4)
  })

  it('holds the lease for thirty seconds, and only for its holder', () => {
    const [me, other] = [uid(1), uid(2)]
    const lease: DocLease = { doc_id: uid(9), user_id: other, until: leaseUntil(at(0)) }
    expect(LEASE_SECONDS).toBe(30)
    expect(lease.until).toBe(timeAt(at(30)))
    expect(holder(lease, at(29))).toBe(other)
    expect(holder(lease, at(30)), 'past its time it is free').toBeNull()
    expect(holder(undefined, at(0))).toBeNull()
    expect(freeFor(lease, me, at(29))).toBe(false)
    expect(freeFor(lease, other, at(29))).toBe(true)
    expect(freeFor(lease, me, at(31))).toBe(true)
    expect(freeFor(undefined, me, at(0))).toBe(true)
    // Times of any width: the server writes as many digits as the time needs.
    const exact = { ...lease, until: '2027-01-15T08:00:30.0005Z' }
    expect(holder(exact, at(30)), 'half a millisecond to go').toBe(other)
    expect(holder(exact, at(30) + 1)).toBeNull()
  })

  it('never puts a page below itself', () => {
    // 1 > 2 > 3, and 4 apart.
    const parents = (id: string) => (id === uid(2) ? uid(1) : id === uid(3) ? uid(2) : null)
    expect(wouldCycle(uid(1), uid(3), parents), 'under its grandchild').toBe(true)
    expect(wouldCycle(uid(1), uid(1), parents), 'under itself').toBe(true)
    expect(wouldCycle(uid(2), uid(3), parents)).toBe(true)
    expect(wouldCycle(uid(3), uid(1), parents), 'up the tree is fine').toBe(false)
    expect(wouldCycle(uid(1), uid(4), parents)).toBe(false)
    expect(wouldCycle(uid(2), null, parents), 'to the top').toBe(false)
    // A tree that already loops answers yes rather than running forever.
    const looping = (id: string) => (id === uid(5) ? uid(6) : uid(5))
    expect(wouldCycle(uid(1), uid(5), looping)).toBe(true)
  })

  it('lists parents before children, each level in order, and strays at the top', () => {
    const docs: Record<string, DocRecord> = {}
    for (const d of [
      page(1, null, null, 'b'),
      page(2, null, 1, 'b'),
      page(3, null, 1, 'a'),
      page(4, null, null, 'a'),
      page(5, null, 3, 'a'),
      page(6, 100, null, 'a'),
      page(7, null, 99, 'c'),
    ]) {
      docs[d.id] = d
    }
    const ids = (t: [number, string][]) => t.map(([depth, id]) => [depth, Number.parseInt(id.slice(-12), 16)])
    // 7's parent is out of reach, so it shows at the top, in its order.
    expect(ids(tree(docs, null, false))).toEqual([
      [0, 4],
      [0, 1],
      [1, 3],
      [2, 5],
      [1, 2],
      [0, 7],
    ])
    expect(ids(tree(docs, uid(100), false))).toEqual([[0, 6]])
    // Archived pages are listed apart; under an archived parent a live page shows at the top.
    docs[uid(1)] = { ...docs[uid(1)]!, archived_at: timeAt(at(0)) }
    expect(ids(tree(docs, null, false))).toEqual([
      [0, 3],
      [1, 5],
      [0, 4],
      [0, 2],
      [0, 7],
    ])
    expect(ids(tree(docs, null, true))).toEqual([[0, 1]])
    expect(subtree(docs, uid(1)).sort()).toEqual([uid(1), uid(2), uid(3), uid(5)])
    expect(siblings(docs, null, uid(1))).toEqual([
      [uid(3), 'a'],
      [uid(2), 'b'],
    ])
    expect(siblings(docs, null, null), 'archived pages take no place').toEqual([[uid(4), 'a']])
  })

  it('orders pages of one position by id, and positions by their bytes', () => {
    const docs: Record<string, DocRecord> = {}
    for (const d of [page(3, null, null, 'a'), page(2, null, null, 'a'), page(1, null, null, 'B')]) docs[d.id] = d
    expect(tree(docs, null, false).map(([, id]) => id)).toEqual([uid(1), uid(2), uid(3)])
    expect(siblings(docs, null, null).map(([id]) => id)).toEqual([uid(1), uid(2), uid(3)])
    // The page itself and every page under it, the page first, then in id order level by level.
    docs[uid(9)] = page(9, null, 3, 'a')
    docs[uid(8)] = page(8, null, 3, 'b')
    docs[uid(7)] = page(7, null, 8, 'a')
    expect(subtree(docs, uid(3))).toEqual([uid(3), uid(8), uid(9), uid(7)])
  })
})
