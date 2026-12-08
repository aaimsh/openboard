// The first-load budget: what a browser fetches before the app can draw (the page, its entry
// script with the scripts it preloads, its styles, and the fonts it preloads), compressed as
// ob-server sends it, must stay within 100 KB of scripts and 25 KB of styles (docs/web-plan.md),
// and 50 KB of fonts. It also checks that the page has no inline script, which the server's
// Content-Security-Policy would block.
//
//   node scripts/budget.mjs dist
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

/** @typedef {'script' | 'style' | 'font'} Kind */

/** @type {Record<Kind, number>} */
export const BUDGET = { script: 100 * 1024, style: 25 * 1024, font: 50 * 1024 }

/**
 * What index.html makes the browser fetch at once.
 * @param {string} html
 * @returns {[Kind, string][]}
 */
export function firstLoad(html) {
  /** @type {[Kind, string][]} */
  const found = []
  for (const tag of html.match(/<(script|link)\b[^>]*>/g) ?? []) {
    /** @param {string} name */
    const attr = (name) => new RegExp(`\\b${name}=["']?([^"'\\s>]+)`).exec(tag)?.[1]
    const rel = attr('rel')
    const url = tag.startsWith('<script') ? attr('src') : attr('href')
    if (!url) continue
    if (tag.startsWith('<script') || rel === 'modulepreload') found.push(['script', url])
    else if (rel === 'stylesheet') found.push(['style', url])
    else if (rel === 'preload' && attr('as') === 'font') found.push(['font', url])
  }
  return found
}

/** @param {string} html */
export function inlineScripts(html) {
  return (html.match(/<script\b(?![^>]*\bsrc=)[^>]*>/g) ?? []).length
}

/**
 * What the browser downloads: the .br copy if there is one, else the .gz copy, else the file as it
 * is (compress.mjs leaves out copies that wouldn't be smaller, such as fonts, already compressed).
 * @param {string} path
 */
function sent(path) {
  for (const copy of [`${path}.br`, `${path}.gz`, path]) if (existsSync(copy)) return readFileSync(copy).length
  throw new Error(`index.html names ${path}, which the build didn't make`)
}

/** @param {string} dir */
function main(dir) {
  const html = readFileSync(join(dir, 'index.html'), 'utf8')
  /** @type {Record<Kind, number>} */
  const totals = { script: 0, style: 0, font: 0 }
  const lines = []
  for (const [kind, url] of firstLoad(html)) {
    const size = sent(join(dir, url))
    totals[kind] += size
    lines.push(`  ${kind.padEnd(6)} ${(size / 1024).toFixed(1).padStart(7)} KB  ${url}`)
  }
  console.log('First load, compressed:')
  console.log(lines.join('\n'))
  let ok = true
  for (const kind of /** @type {Kind[]} */ (['script', 'style', 'font'])) {
    const within = totals[kind] <= BUDGET[kind]
    ok &&= within
    console.log(
      `  ${kind}s ${(totals[kind] / 1024).toFixed(1)} KB of ${BUDGET[kind] / 1024} KB${within ? '' : '  OVER BUDGET'}`,
    )
  }
  const inline = inlineScripts(html)
  if (inline > 0) {
    ok = false
    console.log(`  ${inline} inline script(s) in index.html: the Content-Security-Policy blocks them`)
  }
  if (!ok) process.exit(1)
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const dir = process.argv[2]
  if (!dir) {
    console.error('usage: node scripts/budget.mjs <dir>')
    process.exit(2)
  }
  main(dir)
}
