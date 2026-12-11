// Installing the page as an app (W6.4): the web app manifest and its icons as the server sends them
// and Chromium reads them, and Chromium's own check that the page can be installed, the one its
// Install button waits for. The page's theme color, which follows Settings' Theme, is checked in
// settings.spec.ts.
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type BrowserContext, type Page } from './fixtures.ts'
import { draw, ICONS, kept, MANIFEST } from '../../scripts/icons.mjs'

// Chromium's own check: the other browsers' projects (OB_E2E_EVERY_BROWSER) have nothing to add.
test.skip(({ browserName }) => browserName !== 'chromium', 'Chromium installs it')

/** Where Chromium's reading of an icon (RGBA, as a canvas gives it) is not the icon as drawn. */
function misread(drawn: ReturnType<typeof draw>, read: Buffer): string[] {
  const wrong: string[] = []
  for (let i = 0; i < drawn.width * drawn.height && wrong.length < 5; i++) {
    const at = i * drawn.channels
    const [r = 0, g = 0, b = 0, alpha = 255] = drawn.pixels.subarray(at, at + drawn.channels)
    const back = [...read.subarray(i * 4, i * 4 + 4)]
    // A canvas keeps colors times alpha, rounded: where the tile's edge lets the page through, a
    // color comes back within one step of that; elsewhere exactly.
    const off = (value: number, k: number) => Math.abs(((back[k] ?? 0) - value) * alpha) / 255
    const same = back[3] === alpha && [r, g, b].every((value, k) => off(value, k) <= (alpha === 255 ? 0 : 1))
    if (!same) wrong.push(`(${i % drawn.width}, ${Math.floor(i / drawn.width)}): ${back} for ${[r, g, b, alpha]}`)
  }
  return wrong
}

/** What Chromium finds missing before the page could be installed, as its Install button asks. */
async function installErrors(context: BrowserContext, page: Page): Promise<string[]> {
  const cdp = await context.newCDPSession(page)
  const { installabilityErrors } = await cdp.send('Page.getInstallabilityErrors')
  return installabilityErrors.map((error) => error.errorId)
}

test('the page can be installed as an app: Chromium finds nothing missing, and the icons are the ones drawn here', async ({
  playwright,
  baseURL,
}) => {
  // Chromium itself, not the smaller headless shell the other tests use, which has no installing
  // and finds nothing missing whatever the page: first in a private window, where it says that is
  // what it misses, which shows its check runs.
  const chromium = await playwright.chromium.launch({ channel: 'chromium' })
  try {
    const page = await (await chromium.newContext({ baseURL })).newPage()
    await page.goto('/')
    await expect(page.getByRole('button', { name: 'Sign in', exact: true })).toBeVisible()
    await expect.poll(() => installErrors(page.context(), page)).toEqual(['in-incognito'])
  } finally {
    await chromium.close()
  }
  // Then with a profile on disk, as people's browsers are.
  const profile = mkdtempSync(join(tmpdir(), 'ob-install-'))
  const context = await playwright.chromium.launchPersistentContext(profile, { baseURL, channel: 'chromium' })
  try {
    const page = context.pages()[0] ?? (await context.newPage())
    await page.goto('/')
    await expect(page.getByRole('button', { name: 'Sign in', exact: true })).toBeVisible()

    const read = await (await context.newCDPSession(page)).send('Page.getAppManifest')
    expect(read.url).toBe(`${baseURL}/manifest.webmanifest`)
    expect(read.errors).toEqual([])
    expect(JSON.parse(read.data ?? '')).toEqual(MANIFEST)
    // Chromium's check: a name, an icon it could fetch and read, where the app opens, a window of
    // its own, and a page served from a safe address.
    await expect.poll(() => installErrors(context, page)).toEqual([])

    const manifest = await page.request.get('/manifest.webmanifest')
    expect(manifest.headers()['content-type']).toBe('application/manifest+json')
    // Each icon is the PNG drawn by scripts/icons.mjs, and the browser reads it as drawn: a reader
    // not ours, as the script reads its PNGs back with its own; like every file without a hash in its
    // name, it is checked again when the app opens.
    await expect(page.locator('link[rel="apple-touch-icon"]')).toHaveAttribute('href', '/icons/apple-touch-icon.png')
    for (const icon of ICONS) {
      const response = await page.request.get(icon.src)
      expect(response.status(), icon.src).toBe(200)
      expect(response.headers()['content-type'], icon.src).toBe('image/png')
      expect(response.headers()['cache-control'], icon.src).toBe('no-cache')
      expect((await response.body()).equals(readFileSync(kept(icon.src))), icon.src).toBe(true)
      const decoded = await page.evaluate(async (src) => {
        const image = new Image()
        image.src = src
        await image.decode()
        const canvas = new OffscreenCanvas(image.naturalWidth, image.naturalHeight)
        const context = canvas.getContext('2d')!
        context.drawImage(image, 0, 0)
        const data = context.getImageData(0, 0, canvas.width, canvas.height).data
        let text = ''
        for (let i = 0; i < data.length; i += 0x8000) text += String.fromCharCode(...data.subarray(i, i + 0x8000))
        return { size: [image.naturalWidth, image.naturalHeight], pixels: btoa(text) }
      }, icon.src)
      expect(decoded.size, icon.src).toEqual([icon.size, icon.size])
      expect(misread(draw(icon), Buffer.from(decoded.pixels, 'base64')), icon.src).toEqual([])
    }
  } finally {
    await context.close()
    rmSync(profile, { recursive: true, force: true })
  }
})
