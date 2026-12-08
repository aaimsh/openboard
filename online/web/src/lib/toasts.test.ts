import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { MAX_TOASTS, TOAST_MS, Toasts } from './toasts'

beforeEach(() => {
  vi.useFakeTimers()
})

afterEach(() => {
  vi.useRealTimers()
})

const texts = (t: Toasts) => t.list.map((toast) => toast.text)

describe('toasts', () => {
  it('show for five seconds', () => {
    const t = new Toasts()
    t.show('Saved.')
    expect(texts(t)).toEqual(['Saved.'])
    vi.advanceTimersByTime(TOAST_MS - 1)
    expect(texts(t)).toEqual(['Saved.'])
    vi.advanceTimersByTime(1)
    expect(texts(t)).toEqual([])
  })

  it('are at most four, newest last', () => {
    const t = new Toasts()
    for (const n of [1, 2, 3, 4, 5]) t.show(`${n}`)
    expect(MAX_TOASTS).toBe(4)
    expect(texts(t)).toEqual(['2', '3', '4', '5'])
  })

  it('go when dismissed, and tell their listeners of each change with a new list', () => {
    const t = new Toasts()
    const lists: unknown[] = []
    const stop = t.listen(() => lists.push(t.list))
    const first = t.show('a')
    t.show('b')
    t.dismiss(first)
    expect(texts(t)).toEqual(['b'])
    expect(lists).toHaveLength(3)
    expect(new Set(lists).size, 'a new list each time, so the page sees the change').toBe(3)
    stop()
    t.show('c')
    expect(lists).toHaveLength(3)
  })

  it('that were dismissed stay gone when their time is up', () => {
    const t = new Toasts()
    const first = t.show('a')
    vi.advanceTimersByTime(1000)
    t.show('b')
    t.dismiss(first)
    vi.advanceTimersByTime(TOAST_MS - 1000)
    expect(texts(t), 'the second keeps its own five seconds').toEqual(['b'])
  })
})
