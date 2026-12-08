import { describe, expect, it } from 'vitest'
import { inAppTarget, parseLink, parseRoute, workspacePath } from './route'

describe('addresses', () => {
  it('reads each screen from the address', () => {
    expect(parseRoute('/', '')).toEqual({ screen: 'sign-in' })
    expect(parseRoute('/setup', '')).toEqual({ screen: 'setup' })
    expect(parseRoute('/join', '')).toEqual({ screen: 'link' })
    expect(parseRoute('/join', '#k3Fz9Q')).toEqual({ screen: 'join', token: 'k3Fz9Q' })
    expect(parseRoute('/join/', '#reset-abc_1')).toEqual({ screen: 'reset', token: 'abc_1' })
    expect(parseRoute('/w/acme', '')).toEqual({ screen: 'workspace', slug: 'acme', path: [] })
    expect(parseRoute('/w/acme/', '')).toEqual({ screen: 'workspace', slug: 'acme', path: [] })
    expect(parseRoute('/w/acme/p/WEB', '')).toEqual({ screen: 'workspace', slug: 'acme', path: ['p', 'WEB'] })
  })

  it('reads letters typed or escaped in an address alike', () => {
    expect(parseRoute('/w/%D9%81%D8%B1%D9%8A%D9%82/p/WEB', '')).toEqual({
      screen: 'workspace',
      slug: 'فريق',
      path: ['p', 'WEB'],
    })
    expect(parseRoute('/w/acme/%E0%A4%A', '')).toEqual({ screen: 'not-found' })
  })

  it('says when there is nothing at an address', () => {
    for (const path of ['/nope', '/w', '/w/', '/setup/again', '/join/more']) {
      expect(parseRoute(path, ''), path).toEqual({ screen: 'not-found' })
    }
  })

  it('takes only the characters a token has from a link, so it can’t reach another address', () => {
    expect(parseRoute('/join', '#../me?x=1')).toEqual({ screen: 'join', token: 'mex1' })
    expect(parseRoute('/join', '#reset-')).toEqual({ screen: 'link' })
    expect(parseRoute('/join', '#%20')).toEqual({ screen: 'link' })
  })

  it('makes a workspace’s addresses, escaping what needs it', () => {
    expect(workspacePath('acme')).toBe('/w/acme')
    expect(workspacePath('acme', 'p', 'WEB')).toBe('/w/acme/p/WEB')
    expect(workspacePath('فريق', 'p', 'a b')).toBe('/w/%D9%81%D8%B1%D9%8A%D9%82/p/a%20b')
    const back = parseRoute(workspacePath('فريق', 'p', 'a b'), '')
    expect(back).toEqual({ screen: 'workspace', slug: 'فريق', path: ['p', 'a b'] })
  })
})

describe('pasted links', () => {
  // ob_sdk::auth::parse_link's cases, less the server: on the web the server is the page's own.
  it('give their token and what it is for', () => {
    expect(parseLink(' https://board.acme.test/join#k3Fz9Q ')).toEqual({
      kind: 'invite',
      token: 'k3Fz9Q',
      url: 'https://board.acme.test/join#k3Fz9Q',
    })
    expect(parseLink('http://127.0.0.1:8787/join#reset-abc_1')).toEqual({
      kind: 'reset',
      token: 'abc_1',
      url: 'http://127.0.0.1:8787/join#reset-abc_1',
    })
    expect(parseLink('k3Fz9Q')).toEqual({ kind: 'invite', token: 'k3Fz9Q', url: null })
    expect(parseLink('https://board.acme.test/join')).toBeNull()
    expect(parseLink('')).toBeNull()
    expect(parseLink('#')).toBeNull()
  })

  it('are only web links, unlike ob_sdk, which takes the token from any address', () => {
    expect(parseLink('ftp://board.acme.test/join#k3Fz9Q')).toBeNull()
    expect(parseLink('/join#k3Fz9Q')).toEqual({ kind: 'invite', token: 'k3Fz9Q', url: null })
  })
})

describe('links in the app', () => {
  const ORIGIN = 'https://board.acme.test'
  const click = { button: 0, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, defaultPrevented: false }
  const link = (href: string, target = '', download = false) => ({ href, target, download })

  it('open the app’s own addresses without loading the page again', () => {
    expect(inAppTarget(click, link(`${ORIGIN}/join`), ORIGIN)).toBe('/join')
    expect(inAppTarget(click, link(`${ORIGIN}/w/acme/p/WEB?x=1#top`), ORIGIN)).toBe('/w/acme/p/WEB?x=1#top')
    expect(inAppTarget(click, link(`${ORIGIN}/`, '_self'), ORIGIN)).toBe('/')
  })

  it('leave to the browser what it does itself: new tabs, other sites, downloads and the API', () => {
    for (const key of ['metaKey', 'ctrlKey', 'shiftKey', 'altKey'] as const) {
      expect(inAppTarget({ ...click, [key]: true }, link(`${ORIGIN}/join`), ORIGIN), key).toBeNull()
    }
    expect(inAppTarget({ ...click, button: 1 }, link(`${ORIGIN}/join`), ORIGIN)).toBeNull()
    expect(inAppTarget({ ...click, defaultPrevented: true }, link(`${ORIGIN}/join`), ORIGIN)).toBeNull()
    expect(inAppTarget(click, link(`${ORIGIN}/join`, '_blank'), ORIGIN)).toBeNull()
    expect(inAppTarget(click, link(`${ORIGIN}/api/v1/export`, '', true), ORIGIN)).toBeNull()
    expect(inAppTarget(click, link(`${ORIGIN}/api/v1/workspaces/w/export`), ORIGIN)).toBeNull()
    expect(inAppTarget(click, link('https://example.com/join'), ORIGIN)).toBeNull()
    expect(inAppTarget(click, link('http://board.acme.test/join'), ORIGIN)).toBeNull()
    expect(inAppTarget(click, link('mailto:maya@example.com'), ORIGIN)).toBeNull()
  })
})
