import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import {
  decodePng,
  draw,
  encodePng,
  fromEllipse,
  ICONS,
  kept,
  manifest,
  MANIFEST,
  mark,
  PAGE,
  paeth,
} from './icons.mjs'

/** A pixel of a drawing, as [r, g, b, alpha]. */
function pixel(image: { width: number; channels: number; pixels: Uint8Array }, x: number, y: number): number[] {
  const at = (y * image.width + x) * image.channels
  const [r = 0, g = 0, b = 0, a = 255] = image.pixels.subarray(at, at + image.channels)
  return [r, g, b, a]
}

describe('the app’s icons', () => {
  it('are what the script writes now (run `node scripts/icons.mjs` after changing it)', () => {
    expect(readFileSync(kept('/favicon.svg'), 'utf8')).toBe(mark({ round: true }))
    expect(readFileSync(kept('/manifest.webmanifest'), 'utf8')).toBe(manifest())
    for (const icon of ICONS) {
      const file = decodePng(readFileSync(kept(icon.src)))
      expect([file.width, file.height, file.channels], icon.src).toEqual([icon.size, icon.size, icon.round ? 4 : 3])
      expect(Buffer.from(file.pixels).equals(Buffer.from(draw(icon).pixels)), `${icon.src} as drawn now`).toBe(true)
    }
  })

  it('draw the prototype’s mark: a white O on the gradient, corners clear where the tile is round', () => {
    // At 64 px a pixel is a unit of the drawing's grid.
    const round = draw({ size: 64, round: true })
    expect(pixel(round, 0, 0), 'a rounded corner').toEqual([0, 0, 0, 0])
    // The gradient runs from the top left corner (#6E5BF0) to the bottom right one (#C45BD8).
    expect(pixel(round, 32, 0), 'the top edge, a quarter of the way').toEqual([132, 91, 234, 255])
    expect(pixel(round, 31, 31), 'in the O').toEqual([152, 91, 228, 255])
    expect(pixel(round, 44, 32), 'on the O').toEqual([255, 255, 255, 255])
    expect(pixel(round, 32, 46), 'on the O, below').toEqual([255, 255, 255, 255])
    const full = draw({ size: 64, round: false })
    expect(pixel(full, 0, 0), 'the top left corner, edge to edge').toEqual([111, 91, 240, 255])
    expect(pixel(full, 63, 63), 'the bottom right corner').toEqual([195, 91, 216, 255])
  })

  it('keep the O inside the middle circle that systems keep of a maskable icon', () => {
    const icon = ICONS.find((i) => !i.round && i.size === 512)!
    const image = draw(icon)
    let [touched, farthest] = [0, 0]
    for (let y = 0; y < icon.size; y++) {
      for (let x = 0; x < icon.size; x++) {
        // The gradient's green is 91 everywhere; more of it is the O.
        if (pixel(image, x, y)[1]! <= 91) continue
        touched++
        farthest = Math.max(farthest, Math.hypot(x + 0.5 - icon.size / 2, y + 0.5 - icon.size / 2))
      }
    }
    // The O's outer edge is 17.75 of 64 from the middle at most, and covers about 39,000 pixels.
    expect(touched).toBeGreaterThan(38_000)
    expect(farthest).toBeLessThan((17.75 / 64) * icon.size + 1)
    expect(farthest).toBeLessThan(0.4 * icon.size)
  })

  it('measure how far a point is from the O’s ellipse (12 by 14, around the middle)', () => {
    expect(fromEllipse(44, 32)).toBeCloseTo(0, 9)
    expect(fromEllipse(32, 18)).toBeCloseTo(0, 9)
    expect(fromEllipse(32 + 12 * Math.cos(0.7), 32 - 14 * Math.sin(0.7))).toBeCloseTo(0, 9)
    expect(fromEllipse(47.75, 32)).toBeCloseTo(3.75, 9)
    expect(fromEllipse(32, 32)).toBeCloseTo(12, 9)
    // Off the axes: out along the ellipse's normal from a point on it, and in from its mirror image.
    const [t, d] = [0.9, 2.5]
    const [x, y] = [12 * Math.cos(t), 14 * Math.sin(t)]
    const n = Math.hypot(x / 144, y / 196)
    expect(fromEllipse(32 + x + (d * x) / 144 / n, 32 + y + (d * y) / 196 / n)).toBeCloseTo(d, 6)
    expect(fromEllipse(32 - x + (d * x) / 144 / n, 32 + y - (d * y) / 196 / n)).toBeCloseTo(d, 6)
  })

  it('read back the PNGs they write', () => {
    let seed = 7
    const random = () => (seed = (seed * 1103515245 + 12345) % 2 ** 31) % 256
    for (const channels of [3, 4]) {
      // Noise, flat rows and a ramp, so the rows take different filters.
      const [width, height] = [37, 23]
      const pixels = new Uint8Array(width * height * channels)
      for (let i = 0; i < pixels.length; i++) {
        const row = Math.floor(i / (width * channels))
        pixels[i] = row % 3 === 0 ? random() : row % 3 === 1 ? 200 : (i * 3) % 256
      }
      const image = { width, height, channels, pixels }
      const back = decodePng(encodePng(image))
      expect([back.width, back.height, back.channels]).toEqual([width, height, channels])
      expect(Buffer.from(back.pixels).equals(Buffer.from(pixels))).toBe(true)
    }
  })

  it('guess each byte as the PNG standard’s Paeth filter does, ties going left, then up', () => {
    // As the standard writes it (ISO/IEC 15948, 9.4). Our reader guesses as our writer does, so a
    // wrong guess would read back fine here and show wrong pixels in every other reader.
    const standard = (a: number, b: number, c: number) => {
      const p = a + b - c
      const [pa, pb, pc] = [Math.abs(p - a), Math.abs(p - b), Math.abs(p - c)]
      if (pa <= pb && pa <= pc) return a
      if (pb <= pc) return b
      return c
    }
    expect(paeth(0, 3, 2), 'left and above left as near').toBe(0)
    expect(paeth(0, 3, 1), 'above and above left as near').toBe(3)
    let differ = 0
    for (let a = 0; a < 48; a++)
      for (let b = 0; b < 48; b++) for (let c = 0; c < 48; c++) if (paeth(a, b, c) !== standard(a, b, c)) differ++
    expect(differ).toBe(0)
  })

  it('name the page’s background and the icons where the page and the manifest use them', () => {
    // settings.test.ts holds PAGE_COLORS to the same two colors.
    expect(PAGE).toEqual({ light: '#ffffff', dark: '#1c1c1f' })
    const css = readFileSync(new URL('../src/app.css', import.meta.url), 'utf8')
    expect(/--bg:light-dark\((#\w+),(#\w+)\)/.exec(css)?.slice(1)).toEqual([PAGE.light, PAGE.dark])
    const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8')
    expect(html).toContain(`<meta name="theme-color" content="${PAGE.light}" media="(prefers-color-scheme: light)" />`)
    expect(html).toContain(`<meta name="theme-color" content="${PAGE.dark}" media="(prefers-color-scheme: dark)" />`)
    expect(html).toContain('<link rel="icon" type="image/svg+xml" href="/favicon.svg" />')
    expect(html).toContain('<link rel="apple-touch-icon" href="/icons/apple-touch-icon.png" />')
    expect(html).toContain('<link rel="manifest" href="/manifest.webmanifest" />')
    // What Chromium asks of a page to install it: a name, icons of 192 and 512 px, where it opens,
    // and a window of its own. The rounded tiles are any system's; the one edge to edge is masked.
    expect([MANIFEST.name, MANIFEST.short_name, MANIFEST.start_url, MANIFEST.display]).toEqual([
      'OpenBoard Online',
      'OpenBoard',
      '/',
      'standalone',
    ])
    const drawn = new Map<string, (typeof ICONS)[number]>(ICONS.map((icon) => [icon.src, icon]))
    const listed = MANIFEST.icons.map((icon) => {
      const { size, round } = drawn.get(icon.src) ?? {}
      return [icon.src, icon.sizes, 'purpose' in icon ? icon.purpose : 'any', `${size}x${size}`, round]
    })
    expect(listed).toEqual([
      ['/icons/icon-192.png', '192x192', 'any', '192x192', true],
      ['/icons/icon-512.png', '512x512', 'any', '512x512', true],
      ['/icons/maskable-512.png', '512x512', 'maskable', '512x512', false],
    ])
    expect([MANIFEST.theme_color, MANIFEST.background_color]).toEqual([PAGE.light, PAGE.light])
  })
})
