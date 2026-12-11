// Grain, the Mac app's as M6 made it (`grain_pam`): a fixed tile of seeded random noise, so every
// page and screenshot shows the same, drawn 128 CSS pixels a side. In light it is black whose
// alpha darkens as multiply would; in dark, white. It is made in the page the first time a theme
// with grain shows (a blob: image, which the Content-Security-Policy allows).

export const GRAIN_SIDE = 256

/** The tile's pixels, RGBA, row by row. */
export function grainPixels(dark: boolean): Uint8ClampedArray<ArrayBuffer> {
  const pixels = new Uint8ClampedArray(GRAIN_SIDE * GRAIN_SIDE * 4)
  let state = 0x9e3779b97f4a7c15n
  for (let at = 0; at < pixels.length; at += 4) {
    state = BigInt.asUintN(64, state * 6364136223846793005n + 1442695040888963407n)
    const noise = Number(state >> 56n)
    const shade = dark ? 255 : 0
    pixels[at] = shade
    pixels[at + 1] = shade
    pixels[at + 2] = shade
    pixels[at + 3] = dark ? noise : 255 - noise
  }
  return pixels
}

class Grain {
  #urls = $state<{ light: string | null; dark: string | null }>({ light: null, dark: null })
  #making = { light: false, dark: false }

  /** The tile's address for light or dark, or null while it is being made (asking starts it). */
  url(dark: boolean): string | null {
    const which = dark ? 'dark' : 'light'
    if (this.#urls[which] === null && !this.#making[which]) {
      this.#making[which] = true
      const canvas = document.createElement('canvas')
      canvas.width = canvas.height = GRAIN_SIDE
      canvas.getContext('2d')?.putImageData(new ImageData(grainPixels(dark), GRAIN_SIDE), 0, 0)
      canvas.toBlob((blob) => {
        if (blob !== null) this.#urls[which] = URL.createObjectURL(blob)
      })
    }
    return this.#urls[which]
  }
}

export const grain = new Grain()
