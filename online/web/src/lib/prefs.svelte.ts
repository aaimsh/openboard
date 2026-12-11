// This browser's settings as state the screens read (`settings.ts` keeps them): a screen that
// reads `prefs.now` follows each change, made here, in Settings or the Display menu, or in another
// tab of this browser.
import { accentLook } from './colors'
import { isDark, SettingsStore, themeColor, type KeptStorage, type Settings } from './settings'

function browserStorage(): KeptStorage | null {
  try {
    return globalThis.localStorage ?? null
  } catch {
    // A browser that keeps nothing for this site refuses even to say so.
    return null
  }
}

class Prefs {
  #store = new SettingsStore(browserStorage())
  #now = $state.raw<Settings>(this.#store.settings)

  constructor() {
    this.#store.listen((s) => (this.#now = s))
  }

  get now(): Settings {
    return this.#now
  }

  /** Changes some settings, keeps them, and shows them. */
  set(change: Partial<Settings>): void {
    this.#store.set({ ...this.#now, ...change })
  }

  /** Another tab kept new settings. */
  reread(): void {
    this.#store.reread()
  }
}

export const prefs = new Prefs()

/** Light or dark as Settings says, and the accent's colors, on the page's root; the theme color
 * (index.html has one for a light system and one for a dark one) follows. */
export function applyLook(root: HTMLElement, s: Settings): void {
  if (s.appearance === 'system') delete root.dataset.theme
  else root.dataset.theme = isDark(s.appearance, false) ? 'dark' : 'light'
  for (const meta of root.ownerDocument.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')) {
    meta.content = themeColor(s.appearance, meta.media.includes('dark'))
  }
  const look = accentLook(s.accent)
  root.style.setProperty('--acc', look.color)
  root.style.setProperty('--acc-ink', `light-dark(${look.ink[0]},${look.ink[1]})`)
  root.style.setProperty('--sel', `light-dark(${look.selected[0]},${look.selected[1]})`)
}
