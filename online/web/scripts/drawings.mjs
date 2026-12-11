// The drawings of project icons, and of the few icons only the icon picker and the theme editor
// use, written into src/lib/drawings.ts: Lucide's (lucide-static, ISC), each made one path, as the
// app's own icons are (src/lib/icons.ts). A project stores its icon as the Mac app does: nothing,
// one emoji, or an SF Symbols name (`hammer.fill`), which only Apple's systems can draw, so each of
// the Mac picker's names has a Lucide drawing (M6's `icons.rs`). The file is loaded the first time
// an icon shows; `drawings.test.ts` checks it is what this script writes now.
//
//   node scripts/drawings.mjs
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

/** Each SF Symbols name without `.fill`, and the Lucide icon that draws it (M6's `DRAWINGS`, with
 * the outline names the Mac app used before its filled ones). */
export const SYMBOLS = /** @type {const} */ ([
  ['star', 'star'],
  ['bookmark', 'bookmark'],
  ['heart', 'heart'],
  ['flag', 'flag'],
  ['bolt', 'zap'],
  ['triangle', 'triangle'],
  ['asterisk', 'asterisk'],
  ['bell', 'bell'],
  ['lightbulb', 'lightbulb'],
  ['square.on.circle', 'shapes'],
  ['square.grid.2x2', 'layout-grid'],
  ['circle.grid.3x3', 'grip'],
  ['square.stack.3d.up', 'layers'],
  ['cylinder.split.1x2', 'database'],
  ['tray', 'inbox'],
  ['square.on.square', 'copy'],
  ['folder', 'folder'],
  ['tray.full', 'archive'],
  ['calendar', 'calendar'],
  ['envelope', 'mail'],
  ['checkmark.square', 'square-check'],
  ['doc', 'file'],
  ['doc.text', 'file-text'],
  ['book', 'book'],
  ['ellipsis.bubble', 'message-circle-more'],
  ['person.2', 'users'],
  ['apple.terminal', 'square-terminal'],
  ['wrench.and.screwdriver', 'wrench'],
  ['square', 'square'],
  ['oval', 'ellipse'],
  ['circle', 'circle'],
  ['moon', 'moon'],
  ['sun.max', 'sun'],
  ['globe.americas', 'earth'],
  ['leaf', 'leaf'],
  ['cloud', 'cloud'],
  ['pawprint', 'paw-print'],
  ['basket', 'shopping-basket'],
  ['gift', 'gift'],
  ['bed.double', 'bed-double'],
  ['fork.knife', 'utensils'],
  ['dumbbell', 'dumbbell'],
  ['airplane', 'plane'],
  ['music.note', 'music'],
  ['paintpalette', 'palette'],
  ['video', 'video'],
  ['bandage', 'bandage'],
  ['chevron.left.forwardslash.chevron.right', 'code'],
  ['baseball', 'volleyball'],
  ['house', 'house'],
  ['briefcase', 'briefcase'],
  ['cart', 'shopping-cart'],
  ['camera', 'camera'],
  ['gamecontroller', 'gamepad-2'],
  ['graduationcap', 'graduation-cap'],
  ['sparkles', 'sparkles'],
  ['chart.bar', 'chart-column'],
  ['paintbrush', 'paintbrush'],
  ['building.2', 'building-2'],
  ['car', 'car'],
  ['figure.run', 'person-standing'],
  ['brain.head.profile', 'brain'],
  ['flame', 'flame'],
  ['tag', 'tag'],
  ['key', 'key'],
  ['lock', 'lock'],
  ['mappin', 'map-pin'],
  ['cup.and.saucer', 'coffee'],
  ['scissors', 'scissors'],
  ['wand.and.stars', 'wand-sparkles'],
  ['puzzlepiece', 'puzzle'],
  ['trophy', 'trophy'],
  ['target', 'target'],
  ['hammer', 'hammer'],
  ['globe', 'globe'],
  ['laptopcomputer', 'laptop'],
  ['iphone', 'smartphone'],
  ['headphones', 'headphones'],
  ['film', 'film'],
  ['photo', 'image'],
  ['newspaper', 'newspaper'],
  ['cross.case', 'briefcase-medical'],
  ['stethoscope', 'stethoscope'],
  ['pills', 'pill'],
  ['dollarsign.circle', 'circle-dollar-sign'],
  ['creditcard', 'credit-card'],
  ['banknote', 'banknote'],
  ['chart.pie', 'chart-pie'],
  ['link', 'link'],
  ['server.rack', 'server'],
  ['cpu', 'cpu'],
  ['antenna.radiowaves.left.and.right', 'radio-tower'],
  ['network', 'network'],
  ['shield', 'shield'],
  ['eye', 'eye'],
  ['hand.raised', 'hand'],
  ['atom', 'atom'],
  ['flask', 'flask-conical'],
  ['tree', 'tree-deciduous'],
  ['mountain.2', 'mountain-snow'],
  ['snowflake', 'snowflake'],
  ['drop', 'droplet'],
  ['bicycle', 'bike'],
  ['sailboat', 'sailboat'],
  ['tram', 'tram-front'],
  ['shippingbox', 'package'],
  ['list.bullet.clipboard', 'clipboard-list'],
  ['pencil', 'pencil'],
  ['note.text', 'notepad-text'],
  ['bubble.left.and.bubble.right', 'messages-square'],
  ['phone', 'phone'],
  ['face.smiling.inverse', 'face-slightly-smiling'],
])

/** The icons the picker and the theme editor draw that no project icon has (M6's `ui`): Dark's
 * moon, Activity's medal, and the buttons that turn pages and add or remove a color. */
export const UI = /** @type {const} */ (['moon-star', 'medal', 'chevron-left', 'chevron-right', 'minus'])

/** A number as a path writes it: at most three decimals, no trailing zeros. */
function num(/** @type {number} */ n) {
  return String(Math.round(n * 1000) / 1000)
}

const NUMBER = String.raw`[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?`

/** A path's data that can follow another's: a path may start with a relative moveto, which counts
 * as absolute only at the start of a path, and the pairs after it as relative linetos. */
export function absoluteStart(/** @type {string} */ d) {
  const start = new RegExp(String.raw`^\s*m\s*(${NUMBER})[\s,]*(${NUMBER})[\s,]*`).exec(d)
  if (start === null) return d.trim()
  const rest = d.slice(start[0].length)
  return `M${start[1]} ${start[2]}${/^[+\-.\d]/.test(rest) ? 'l' : ''}${rest}`
}

/** Each shape of an SVG as one path: the same strokes, since Lucide's icons are only stroked. */
export function pathOf(/** @type {string} */ svg) {
  const parts = []
  for (const [, tag, body] of svg.matchAll(/<(path|circle|ellipse|rect|line|polyline|polygon)\b([^>]*?)\/?>/g)) {
    /** @type {Record<string, string>} */
    const a = Object.fromEntries([...body.matchAll(/([\w-]+)="([^"]*)"/g)].map((m) => [m[1], m[2]]))
    const n = (/** @type {string} */ name, fallback = 0) => (a[name] === undefined ? fallback : Number(a[name]))
    if (tag === 'path') {
      parts.push(absoluteStart(a.d ?? ''))
    } else if (tag === 'circle' || tag === 'ellipse') {
      const [cx, cy] = [n('cx'), n('cy')]
      const [rx, ry] = tag === 'circle' ? [n('r'), n('r')] : [n('rx'), n('ry')]
      const arc = `a${num(rx)} ${num(ry)} 0 1 0`
      parts.push(`M${num(cx - rx)} ${num(cy)}${arc} ${num(2 * rx)} 0${arc} ${num(-2 * rx)} 0`)
    } else if (tag === 'rect') {
      const [x, y, w, h] = [n('x'), n('y'), n('width'), n('height')]
      const rx = Math.min(n('rx', a.ry === undefined ? 0 : n('ry')), w / 2)
      const ry = Math.min(n('ry', rx), h / 2)
      if (rx === 0 || ry === 0) {
        parts.push(`M${num(x)} ${num(y)}h${num(w)}v${num(h)}h${num(-w)}z`)
      } else {
        const corner = (/** @type {number} */ dx, /** @type {number} */ dy) =>
          `a${num(rx)} ${num(ry)} 0 0 1 ${num(dx)} ${num(dy)}`
        parts.push(
          `M${num(x + rx)} ${num(y)}h${num(w - 2 * rx)}${corner(rx, ry)}v${num(h - 2 * ry)}${corner(-rx, ry)}` +
            `h${num(2 * rx - w)}${corner(-rx, -ry)}v${num(2 * ry - h)}${corner(rx, -ry)}z`,
        )
      }
    } else if (tag === 'line') {
      parts.push(`M${num(n('x1'))} ${num(n('y1'))}L${num(n('x2'))} ${num(n('y2'))}`)
    } else {
      const points = (a.points ?? '')
        .trim()
        .split(/[\s,]+/)
        .map(Number)
      const pairs = []
      for (let i = 0; i + 1 < points.length; i += 2) pairs.push(`${num(points[i])} ${num(points[i + 1])}`)
      parts.push(`M${pairs.join('L')}${tag === 'polygon' ? 'z' : ''}`)
    }
  }
  return parts.join('')
}

const ICONS = new URL('../node_modules/lucide-static/icons/', import.meta.url)
const PACKAGE = new URL('../node_modules/lucide-static/package.json', import.meta.url)
const LICENSE = new URL('../node_modules/lucide-static/LICENSE', import.meta.url)
export const TARGET = new URL('../src/lib/drawings.ts', import.meta.url)

/** A Lucide icon's drawing, from the installed package. */
function drawing(/** @type {string} */ name) {
  return pathOf(readFileSync(new URL(`${name}.svg`, ICONS), 'utf8'))
}

/** What src/lib/drawings.ts holds. */
export function source() {
  const version = JSON.parse(readFileSync(PACKAGE, 'utf8')).version
  const line = (/** @type {string} */ key, /** @type {string} */ name) =>
    `  ${/^[a-z]\w*$/.test(key) ? key : `'${key}'`}: '${drawing(name)}',`
  const license = readFileSync(LICENSE, 'utf8').trim()
  if (license.includes('*/')) throw new Error('The license would end its comment early')
  return [
    `/*! Lucide ${version} (lucide.dev), whose license follows.`,
    '',
    license,
    '*/',
    '// Written by scripts/drawings.mjs: never edit. Each project icon (by its SF Symbols name without',
    "// `.fill`) and each of the picker's and the theme editor's own icons, drawn as one path on a 24 by 24",
    '// grid, stroked.',
    '',
    "/** A project icon's drawing, by its SF Symbols name without `.fill`. */",
    'export const SYMBOL_DRAWINGS: Readonly<Record<string, string>> = {',
    ...SYMBOLS.map(([symbol, name]) => line(symbol, name)),
    '}',
    '',
    "/** The icon picker's and the theme editor's own icons, by their Lucide names. */",
    'export const UI_DRAWINGS = {',
    ...UI.map((name) => line(name, name)),
    '} as const',
    '',
  ].join('\n')
}

if (process.argv[1] === fileURLToPath(import.meta.url)) writeFileSync(TARGET, source())
