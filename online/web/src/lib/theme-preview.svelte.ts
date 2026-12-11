// The theme editor's draft, shown on the page while the editor is open (M6's `theme_preview`): the
// project's glyph, header and tint follow it at once; closing the editor saves it, and then the
// project's own theme shows again.
import type { ProjectRecord } from './types/ProjectRecord'
import type { Theme } from './types/Theme'

class ThemePreview {
  #shown = $state.raw<{ project: string; theme: Theme } | null>(null)

  show(project: string, theme: Theme): void {
    this.#shown = { project, theme }
  }

  clear(): void {
    this.#shown = null
  }

  /** A project's theme as the page shows it: the editor's draft while it is open. */
  themeOf(p: ProjectRecord): Theme {
    const shown = this.#shown
    return shown !== null && shown.project === p.id ? shown.theme : p.theme
  }
}

export const themePreview = new ThemePreview()
