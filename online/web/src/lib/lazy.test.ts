import { flushSync } from 'svelte'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { Lazy, RETRY_AFTER } from './lazy.svelte'

describe('code loaded when first used', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('loads once, when first asked for', async () => {
    let loads = 0
    const lazy = new Lazy(() => {
      loads++
      return Promise.resolve('screen')
    })
    expect(loads).toBe(0)
    expect(lazy.get()).toBeNull()
    expect(lazy.get()).toBeNull()
    await vi.advanceTimersByTimeAsync(0)
    expect(lazy.get()).toBe('screen')
    expect(loads).toBe(1)
  })

  it('tries again a while after a load that failed', async () => {
    let loads = 0
    const lazy = new Lazy(() => (++loads === 1 ? Promise.reject(new Error('offline')) : Promise.resolve('screen')))
    expect(lazy.get()).toBeNull()
    await vi.advanceTimersByTimeAsync(0)
    expect(lazy.get(), 'not again at once').toBeNull()
    expect(loads).toBe(1)
    await vi.advanceTimersByTimeAsync(RETRY_AFTER)
    flushSync()
    expect(lazy.get()).toBeNull()
    expect(loads).toBe(2)
    await vi.advanceTimersByTimeAsync(0)
    expect(lazy.get()).toBe('screen')
  })
})
