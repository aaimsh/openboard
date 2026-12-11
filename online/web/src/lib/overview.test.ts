import { describe, expect, it } from 'vitest'
import { PROGRESS_TITLES, progressParts, share } from './overview'
import { OWNER, uid, WEB, world } from './state/fixtures'
import { overview } from './state/query'

describe('the Overview tab', () => {
  it('fills a bar by a share of the whole; nothing of nothing fills none of it', () => {
    expect(share(1, 4)).toBe(0.25)
    expect(share(3, 3)).toBe(1)
    expect(share(0, 0)).toBe(0)
    expect(share(2, 0)).toBe(0)
  })

  it('draws progress by status in the order done, in progress, to do, backlog, leaving out what has none', () => {
    // Header and Footer to do, the Arabic item in progress, Logo done: four in all.
    const o = overview(world(OWNER), uid(WEB), '2026-12-05')
    expect(progressParts(o)).toEqual([
      { status: 'done', share: 0.25 },
      { status: 'doing', share: 0.25 },
      { status: 'todo', share: 0.5 },
    ])
    expect(progressParts({ ...o, total: 0, byStatus: o.byStatus.map(([s]) => [s, 0]) })).toEqual([])
    expect(o.byStatus.map(([s]) => PROGRESS_TITLES[s])).toEqual(['Done', 'In progress', 'To do', 'Backlog'])
  })
})
