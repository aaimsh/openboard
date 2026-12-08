import { describe, expect, it } from 'vitest'
import { firstLoad, inlineScripts } from './budget.mjs'

describe('the first-load budget', () => {
  const html = `<!doctype html><head>
    <link rel="icon" href="/favicon.svg">
    <script type="module" crossorigin src="/assets/index-a1.js"></script>
    <link rel="modulepreload" crossorigin href="/assets/vendor-b2.js">
    <link rel="stylesheet" crossorigin href="/assets/index-c3.css">
    <link rel="preload" href="/assets/plex-latin-400-d4.woff2" as="font" type="font/woff2" crossorigin>
    <link rel="preload" href="/assets/later-e5.js" as="fetch" crossorigin>
  </head><body><div id="app"></div></body>`

  it('counts what the page fetches at once', () => {
    expect(firstLoad(html)).toEqual([
      ['script', '/assets/index-a1.js'],
      ['script', '/assets/vendor-b2.js'],
      ['style', '/assets/index-c3.css'],
      ['font', '/assets/plex-latin-400-d4.woff2'],
    ])
  })

  it('finds inline scripts, which the server’s CSP would block', () => {
    expect(inlineScripts(html)).toBe(0)
    expect(inlineScripts('<script>alert(1)</script><script type="module">x()</script>')).toBe(2)
  })
})
