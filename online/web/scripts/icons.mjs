// The app's icons, drawn from the prototype's mark (a white O on a tile of the gradient its sign-in
// screen shows): public/favicon.svg for the browser's tabs, and what installing the page as an app
// takes, public/manifest.webmanifest and the PNGs it names: tiles with rounded corners (192 and 512
// px), a tile edge to edge that systems cut to their own shape (`maskable`: the O stays inside the
// middle circle they always keep), and one edge to edge for iPhones and iPads, which round it
// themselves. The PNGs are drawn here, not by a browser, so they come out the same everywhere,
// and the gradient without a browser's dithering keeps them small. `icons.test.ts` checks the files
// are what this script writes now.
//
//   node scripts/icons.mjs
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { crc32, deflateSync, inflateSync } from 'node:zlib'

export const PUBLIC = new URL('../public/', import.meta.url)

/** The page's background, light and dark (app.css `--bg`): around an installed app's window and
 * while it opens. */
export const PAGE = { light: '#ffffff', dark: '#1c1c1f' }

/** The mark on a 64 by 64 grid: rounded, as tabs and most systems show it, or edge to edge. */
export function mark(/** @type {{ round: boolean }} */ { round }) {
  return (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="g" x1="0" y1="0" ' +
    'x2="1" y2="1"><stop offset="0" stop-color="#6E5BF0"/><stop offset="1" stop-color="#C45BD8"/></linearGradient>' +
    `</defs><rect width="64" height="64"${round ? ' rx="17"' : ''} fill="url(#g)"/>` +
    '<ellipse cx="32" cy="32" rx="12" ry="14" fill="none" stroke="#fff" stroke-width="7.5"/></svg>\n'
  )
}

/** The PNGs, where they are served and how they are drawn. */
export const ICONS = /** @type {const} */ ([
  { src: '/icons/icon-192.png', size: 192, round: true },
  { src: '/icons/icon-512.png', size: 512, round: true },
  { src: '/icons/maskable-512.png', size: 512, round: false },
  { src: '/icons/apple-touch-icon.png', size: 180, round: false },
])

/** What browsers read to install the page as an app. It opens at `/`, which goes on to the
 * person's workspace, or to signing in. */
export const MANIFEST = {
  id: '/',
  name: 'OpenBoard Online',
  short_name: 'OpenBoard',
  description: "A team's projects, work items, chat and pages, on the team's own server.",
  start_url: '/',
  scope: '/',
  display: 'standalone',
  background_color: PAGE.light,
  theme_color: PAGE.light,
  icons: [
    { src: '/icons/icon-192.png', sizes: '192x192', type: 'image/png' },
    { src: '/icons/icon-512.png', sizes: '512x512', type: 'image/png' },
    { src: '/icons/maskable-512.png', sizes: '512x512', type: 'image/png', purpose: 'maskable' },
  ],
}

/** public/manifest.webmanifest's text. */
export function manifest() {
  return `${JSON.stringify(MANIFEST, null, 2)}\n`
}

// The drawing, on the 64 by 64 grid: the tile's corner radius, its gradient's two ends, and the O:
// an ellipse 12 by 14 drawn with a line 7.5 wide, so the points within 3.75 of it.
const CORNER = 17
const FROM = [0x6e, 0x5b, 0xf0]
const TO = [0xc4, 0x5b, 0xd8]
const WHITE = [255, 255, 255]
const [RX, RY, HALF_LINE] = [12, 14, 3.75]

/** Whether a point of the grid is on the tile. */
function onTile(/** @type {number} */ x, /** @type {number} */ y, /** @type {boolean} */ round) {
  if (x < 0 || y < 0 || x > 64 || y > 64) return false
  if (!round) return true
  const dx = Math.max(CORNER - x, 0, x - (64 - CORNER))
  const dy = Math.max(CORNER - y, 0, y - (64 - CORNER))
  return dx * dx + dy * dy <= CORNER * CORNER
}

/** How far a point is from the O's ellipse: its nearest point found in a few steps that each move
 * along the ellipse's curve (Luc Maisonobe's way without angles, as in 0xfaded's ellipse_demo). */
export function fromEllipse(/** @type {number} */ x, /** @type {number} */ y) {
  const [px, py] = [Math.abs(x - 32), Math.abs(y - 32)]
  let [tx, ty] = [Math.SQRT1_2, Math.SQRT1_2]
  for (let step = 0; step < 4; step++) {
    const ex = ((RX * RX - RY * RY) * tx ** 3) / RX
    const ey = ((RY * RY - RX * RX) * ty ** 3) / RY
    const r = Math.hypot(RX * tx - ex, RY * ty - ey)
    const q = Math.hypot(px - ex, py - ey)
    if (q === 0) break
    tx = Math.min(1, Math.max(0, (((px - ex) * r) / q + ex) / RX))
    ty = Math.min(1, Math.max(0, (((py - ey) * r) / q + ey) / RY))
    const t = Math.hypot(tx, ty)
    ;[tx, ty] = [tx / t, ty / t]
  }
  return Math.hypot(px - RX * tx, py - RY * ty)
}

/** Whether a point of the grid is on the O. A point on the ellipse grown or shrunk `s` times is at
 * least |s - 1| times its shorter radius from it, and at most |s - 1| times its longer one, so only
 * points near the O's edges need the steps. */
function onO(/** @type {number} */ x, /** @type {number} */ y) {
  const off = Math.abs(Math.hypot((x - 32) / RX, (y - 32) / RY) - 1)
  if (off * Math.max(RX, RY) <= HALF_LINE) return true
  return off * Math.min(RX, RY) <= HALF_LINE && fromEllipse(x, y) <= HALF_LINE
}

/** The color at a point of the grid, or null off the tile. The gradient runs corner to corner, as
 * the prototype's `linear-gradient(135deg, …)` on a square. */
function colorAt(/** @type {number} */ x, /** @type {number} */ y, /** @type {boolean} */ round) {
  if (!onTile(x, y, round)) return null
  if (onO(x, y)) return WHITE
  const t = Math.min(1, Math.max(0, (x + y) / 128))
  return FROM.map((from, i) => from + ((TO[i] ?? 0) - from) * t)
}

/** An icon's pixels, row by row: RGBA for a rounded tile (its corners clear), RGB edge to edge. A
 * pixel the drawing's edges cross is the average of 8 by 8 points in it. */
export function draw(/** @type {{ size: number, round: boolean }} */ { size, round }) {
  const channels = round ? 4 : 3
  const pixels = new Uint8Array(size * size * channels)
  const k = 64 / size
  const N = 8
  const kind = (/** @type {number[] | null} */ c) => (c === null ? 0 : c === WHITE ? 1 : 2)
  for (let py = 0; py < size; py++) {
    for (let px = 0; px < size; px++) {
      const middle = colorAt((px + 0.5) * k, (py + 0.5) * k, round)
      const corners = [
        colorAt(px * k, py * k, round),
        colorAt((px + 1) * k, py * k, round),
        colorAt(px * k, (py + 1) * k, round),
        colorAt((px + 1) * k, (py + 1) * k, round),
      ]
      let rgb = [0, 0, 0]
      let alpha = 0
      if (corners.every((c) => kind(c) === kind(middle))) {
        // No edge crosses it: the gradient is straight, so its middle is its average.
        if (middle !== null) [rgb, alpha] = [middle, 1]
      } else {
        const sum = [0, 0, 0]
        let on = 0
        for (let sy = 0; sy < N; sy++) {
          for (let sx = 0; sx < N; sx++) {
            const c = colorAt((px + (sx + 0.5) / N) * k, (py + (sy + 0.5) / N) * k, round)
            if (c === null) continue
            on++
            for (let i = 0; i < 3; i++) sum[i] = (sum[i] ?? 0) + (c[i] ?? 0)
          }
        }
        if (on > 0) [rgb, alpha] = [sum.map((s) => s / on), on / (N * N)]
      }
      const at = (py * size + px) * channels
      for (let i = 0; i < 3; i++) pixels[at + i] = alpha === 0 ? 0 : Math.round(rgb[i] ?? 0)
      if (channels === 4) pixels[at + 3] = Math.round(alpha * 255)
    }
  }
  return { width: size, height: size, channels, pixels }
}

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])

/** The PNG standard's Paeth guess at a byte from the ones left (a), above (b) and above left (c). */
export function paeth(/** @type {number} */ a, /** @type {number} */ b, /** @type {number} */ c) {
  const p = a + b - c
  const [pa, pb, pc] = [Math.abs(p - a), Math.abs(p - b), Math.abs(p - c)]
  return pa <= pb && pa <= pc ? a : pb <= pc ? b : c
}

/** A row as PNG filter `type` writes it, given the row above; with `undo`, the row it was. */
function filterRow(
  /** @type {number} */ type,
  /** @type {Uint8Array} */ row,
  /** @type {Uint8Array} */ above,
  /** @type {number} */ bpp,
  undo = false,
) {
  const out = new Uint8Array(row.length)
  const left = undo ? out : row
  for (let i = 0; i < row.length; i++) {
    const a = i >= bpp ? (left[i - bpp] ?? 0) : 0
    const b = above[i] ?? 0
    const c = i >= bpp ? (above[i - bpp] ?? 0) : 0
    const guess = type === 1 ? a : type === 2 ? b : type === 3 ? (a + b) >> 1 : type === 4 ? paeth(a, b, c) : 0
    out[i] = ((row[i] ?? 0) + (undo ? guess : 256 - guess)) & 255
  }
  return out
}

function chunk(/** @type {string} */ type, /** @type {Uint8Array} */ data) {
  const body = Buffer.concat([Buffer.from(type, 'latin1'), data])
  const head = Buffer.alloc(4)
  head.writeUInt32BE(data.length)
  const tail = Buffer.alloc(4)
  tail.writeUInt32BE(crc32(body))
  return Buffer.concat([head, body, tail])
}

/** @typedef {{ width: number, height: number, channels: number, pixels: Uint8Array }} Image */

/** A PNG of 8-bit RGB or RGBA pixels; each row takes the filter whose bytes come out smallest. */
export function encodePng(/** @type {Image} */ image) {
  const { width, height, channels, pixels } = image
  const stride = width * channels
  const rows = []
  let above = /** @type {Uint8Array} */ (new Uint8Array(stride))
  for (let y = 0; y < height; y++) {
    const row = pixels.subarray(y * stride, (y + 1) * stride)
    let best = { type: 0, bytes: row, cost: Infinity }
    for (let type = 0; type < 5; type++) {
      const bytes = filterRow(type, row, above, channels)
      const cost = bytes.reduce((sum, b) => sum + (b < 128 ? b : 256 - b), 0)
      if (cost < best.cost) best = { type, bytes, cost }
    }
    rows.push(Uint8Array.of(best.type), best.bytes)
    above = row
  }
  const header = Buffer.alloc(13)
  header.writeUInt32BE(width, 0)
  header.writeUInt32BE(height, 4)
  header[8] = 8
  header[9] = channels === 4 ? 6 : 2
  return Buffer.concat([
    SIGNATURE,
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(Buffer.concat(rows), { level: 9 })),
    chunk('IEND', new Uint8Array(0)),
  ])
}

/** A PNG's pixels, for the 8-bit RGB and RGBA ones without interlacing that `encodePng` writes.
 * @returns {Image} */
export function decodePng(/** @type {Uint8Array} */ file) {
  const bytes = Buffer.from(file)
  if (!bytes.subarray(0, 8).equals(SIGNATURE)) throw new Error('not a PNG')
  let [width, height, channels] = [0, 0, 0]
  const data = []
  for (let at = 8; at + 8 <= bytes.length; ) {
    const length = bytes.readUInt32BE(at)
    const type = bytes.toString('latin1', at + 4, at + 8)
    const body = bytes.subarray(at + 8, at + 8 + length)
    if (type === 'IHDR') {
      if (body[8] !== 8 || (body[9] !== 2 && body[9] !== 6) || body[12] !== 0) throw new Error('not a PNG made here')
      ;[width, height, channels] = [body.readUInt32BE(0), body.readUInt32BE(4), body[9] === 6 ? 4 : 3]
    } else if (type === 'IDAT') {
      data.push(body)
    }
    at += 12 + length
  }
  const raw = inflateSync(Buffer.concat(data))
  const stride = width * channels
  const pixels = new Uint8Array(stride * height)
  let above = new Uint8Array(stride)
  for (let y = 0; y < height; y++) {
    const start = y * (stride + 1)
    const row = filterRow(raw[start] ?? 0, raw.subarray(start + 1, start + 1 + stride), above, channels, true)
    pixels.set(row, y * stride)
    above = row
  }
  return { width, height, channels, pixels }
}

/** Where one of the files browsers get as they are is kept, by the address it is served at. */
export function kept(/** @type {string} */ src) {
  return new URL(`.${src}`, PUBLIC)
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  writeFileSync(kept('/favicon.svg'), mark({ round: true }))
  writeFileSync(kept('/manifest.webmanifest'), manifest())
  for (const icon of ICONS) {
    const png = encodePng(draw(icon))
    writeFileSync(kept(icon.src), png)
    // Read back: the two directions agree.
    const same = Buffer.from(decodePng(readFileSync(kept(icon.src))).pixels).equals(Buffer.from(draw(icon).pixels))
    if (!same) throw new Error(`${icon.src} reads back wrong`)
    console.log(`${icon.src}  ${(png.length / 1024).toFixed(1)} KB`)
  }
}
