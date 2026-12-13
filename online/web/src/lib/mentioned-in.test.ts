import { describe, expect, it } from 'vitest'
import { MentionedIn } from './mentioned-in'
import { GENERAL, message, OWNER } from './state/fixtures'
import type { MessageRecord } from './types/MessageRecord'

/** A reader whose asks wait until the test answers them. */
function reader() {
  let events = 0
  const asks: { answer: (list: readonly MessageRecord[]) => void; fail: () => void }[] = []
  const shown: (readonly MessageRecord[])[] = []
  const r = new MentionedIn<MessageRecord>(
    () =>
      new Promise((resolve, reject) => {
        asks.push({ answer: resolve, fail: () => reject(new Error('offline')) })
      }),
    () => events,
    (list) => shown.push(list),
  )
  return {
    r,
    asks,
    shown,
    said: () => {
      events++
    },
  }
}

const settle = () => new Promise((resolve) => setTimeout(resolve, 0))
const ONE = [message(GENERAL, 1, OWNER, 'see @WEB-1')]
const TWO = [message(GENERAL, 2, OWNER, 'and @WEB-1 again'), ...ONE]

describe('Mentioned in', () => {
  it('asks when the sheet opens, and again only when messages changed', async () => {
    const { r, asks, shown, said } = reader()
    r.follow()
    r.follow()
    expect(asks).toHaveLength(1)
    asks[0]!.answer(ONE)
    await settle()
    expect(shown).toEqual([ONE])
    expect(r.messages).toEqual(ONE)
    r.follow()
    expect(asks, 'nothing changed').toHaveLength(1)
    said()
    r.follow()
    expect(asks).toHaveLength(2)
  })

  it('asks one at a time: messages that change meanwhile are read after the answer', async () => {
    const { r, asks, shown, said } = reader()
    r.follow()
    said()
    r.follow()
    said()
    r.follow()
    expect(asks).toHaveLength(1)
    asks[0]!.answer(ONE)
    await settle()
    expect(asks, 'once more, for both changes').toHaveLength(2)
    asks[1]!.answer(TWO)
    await settle()
    expect(shown).toEqual([ONE, TWO])
    expect(asks).toHaveLength(2)
  })

  it('keeps the last list when a read fails, and asks again at the next change', async () => {
    const { r, asks, shown, said } = reader()
    r.follow()
    asks[0]!.fail()
    await settle()
    expect(shown, 'nothing read yet: none').toEqual([[]])
    said()
    r.follow()
    asks[1]!.answer(ONE)
    await settle()
    said()
    r.follow()
    asks[2]!.fail()
    await settle()
    expect(shown).toEqual([[], ONE, ONE])
    expect(asks).toHaveLength(3)
  })

  it('drops what answers after the sheet closed, and asks nothing more', async () => {
    const { r, asks, shown, said } = reader()
    r.follow()
    said()
    r.stop()
    asks[0]!.answer(ONE)
    await settle()
    expect(shown).toEqual([])
    r.follow()
    expect(asks).toHaveLength(1)
  })
})
