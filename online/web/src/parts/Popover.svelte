<script lang="ts">
  import { untrack, type Snippet } from 'svelte'

  interface Props {
    /** Names the panel. */
    name: string
    /** Where it goes: under an element (its top-left corner below the element's), or beside the
     * sidebar when there is none. */
    under: () => Element | null
    /** Light or dark whatever the page is (the theme editor follows the theme's own). */
    scheme?: 'light' | 'dark' | null
    /** What takes the keyboard when it opens (the first that matches); else its first control. */
    first?: string
    onclose: () => void
    children: Snippet
  }

  let { name, under, scheme = null, first, onclose, children }: Props = $props()
  let panel: HTMLElement
  let place = $state({ top: 0, start: 0 })
  let pressedOutside = false

  /** Under its element, or beside the sidebar; kept inside the window. */
  function measure() {
    const rtl = getComputedStyle(document.documentElement).direction === 'rtl'
    const anchor = untrack(under)?.getBoundingClientRect()
    const side = document.querySelector('.side')?.getBoundingClientRect()
    const width = panel.offsetWidth
    const room = innerWidth - width - 8
    const [top, start] =
      anchor !== undefined
        ? [anchor.bottom + 6, rtl ? innerWidth - anchor.right : anchor.left]
        : [12, (rtl ? innerWidth - (side?.left ?? innerWidth) : (side?.right ?? 0)) + 12]
    place = {
      top: Math.max(8, Math.min(top, innerHeight - panel.offsetHeight - 8)),
      start: Math.max(8, Math.min(start, room)),
    }
  }

  // Opening puts the keyboard in the panel, on what `first` names or its first field or button
  // (closing gives it back to whatever had it: the shell knows that).
  $effect(() => {
    measure()
    const controls = 'input, textarea, select, button, [tabindex="0"]'
    const wanted = untrack(() => first)
    ;(
      (wanted === undefined ? null : panel.querySelector<HTMLElement>(wanted)) ??
      panel.querySelector<HTMLElement>(controls)
    )?.focus()
  })

  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.defaultPrevented) {
      e.preventDefault()
      onclose()
    }
  }
</script>

<svelte:window onkeydown={keydown} onresize={measure} />

<!-- A panel over the page that doesn't dim it, so what it changes shows at once (the Mac app's
     popovers: Change Icon under the project's icon, the theme editor beside the sidebar). The page
     can't be used while it is open; a click beside it and Escape close it. -->
<div
  class="catch"
  role="presentation"
  onpointerdown={(e) => (pressedOutside = e.target === e.currentTarget)}
  onclick={(e) => {
    if (pressedOutside && e.target === e.currentTarget) onclose()
  }}
>
  <div
    class="panel"
    role="dialog"
    aria-label={name}
    tabindex="-1"
    style:top="{place.top}px"
    style:inset-inline-start="{place.start}px"
    style:color-scheme={scheme}
    bind:this={panel}
  >
    {@render children()}
  </div>
</div>

<style>
  .catch {
    position: fixed;
    inset: 0;
    z-index: 40;
  }
  .panel {
    position: fixed;
    background: var(--bg);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: var(--shadow);
    max-height: calc(100vh - 16px);
    overflow: auto;
  }
  .panel:focus {
    outline: none;
  }
</style>
