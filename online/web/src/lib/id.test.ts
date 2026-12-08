import { describe, expect, it } from 'vitest'
import { newId } from './id'

describe('ids made here', () => {
  it('are random UUIDs (version 4), as the server takes them', () => {
    const ids = Array.from({ length: 200 }, newId)
    for (const id of ids) expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/)
    expect(new Set(ids).size).toBe(ids.length)
  })
})
