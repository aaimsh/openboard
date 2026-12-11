import { describe, expect, it } from 'vitest'
import { GRAIN_SIDE, grainPixels } from './grain.svelte'

describe('grain', () => {
  it("is the Mac app's fixed noise: black with alpha in light, white in dark, the same every time", () => {
    const light = grainPixels(false)
    const dark = grainPixels(true)
    expect(light).toHaveLength(GRAIN_SIDE * GRAIN_SIDE * 4)
    expect(grainPixels(false)).toEqual(light)
    // The generator's first values (its seed 0x9E3779B97F4A7C15, as M6's).
    const noise = [44, 170, 179, 188]
    expect([0, 1, 2, 3].map((i) => dark[i * 4 + 3])).toEqual(noise)
    expect([0, 1, 2, 3].map((i) => light[i * 4 + 3])).toEqual(noise.map((n) => 255 - n))
    for (let at = 0; at < light.length; at += 4) {
      if (light[at] !== 0 || light[at + 1] !== 0 || light[at + 2] !== 0) throw new Error(`light ${at}`)
      if (dark[at] !== 255 || dark[at + 1] !== 255 || dark[at + 2] !== 255) throw new Error(`dark ${at}`)
      if (light[at + 3]! + dark[at + 3]! !== 255) throw new Error(`alpha ${at}`)
    }
  })
})
