// Notes shown formatted. The Markdown renderer is large, so it is its own chunk, loaded the first
// time notes show; until then they show nothing for a moment.
import type * as Markdown from './markdown'
import { readerOf } from './reader'
import type { Snapshot } from './types/Snapshot'

let loaded = $state.raw<typeof Markdown | null>(null)
let loading: Promise<void> | null = null

/** Notes as HTML for this person, or null while the renderer loads (asking starts it). */
export function formatted(text: string, snap: Snapshot): string | null {
  if (loaded === null) {
    // A load that failed (the connection dropped) is tried again the next time notes show.
    loading ??= import('./markdown').then(
      (m) => {
        loaded = m
      },
      () => {
        loading = null
      },
    )
    return null
  }
  return loaded.renderMarkdown(text, readerOf(snap))
}
