<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'

  interface Props {
    /** The heading, which names the dialog. */
    heading: Snippet
    /** The prototype's wide sheet (the work item). */
    wide?: boolean
    onclose: () => void
    children: Snippet
    /** The buttons along the bottom. */
    footer?: Snippet
  }

  let { heading, wide = false, onclose, children, footer }: Props = $props()
  const id = $props.id()
  let sheet: HTMLElement
  let pressedOutside = false

  // Opening puts the keyboard in the first field. (Closing gives it back to whatever had it: the
  // shell knows that, from before the page under the sheet went inert.)
  $effect(() => {
    ;(sheet.querySelector<HTMLElement>('.sb :is(input, textarea, select, button)') ?? sheet).focus()
  })

  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.defaultPrevented) {
      e.preventDefault()
      onclose()
    }
  }
</script>

<svelte:window onkeydown={keydown} />

<!-- One thing over the page at a time (the prototype's scrim and sheet). The page under it is inert
     while it is open, so the keyboard and the pointer stay here; a click beside the sheet and
     Escape close it. -->
<div
  class="scrim"
  role="presentation"
  onpointerdown={(e) => (pressedOutside = e.target === e.currentTarget)}
  onclick={(e) => {
    if (pressedOutside && e.target === e.currentTarget) onclose()
  }}
>
  <div
    class={['sheet', wide && 'wide']}
    role="dialog"
    aria-modal="true"
    aria-labelledby="{id}-title"
    tabindex="-1"
    bind:this={sheet}
  >
    <div class="sh">
      <h2 id="{id}-title" dir="auto">{@render heading()}</h2>
      <button type="button" class="x" title="Close" aria-label="Close" onclick={onclose}><Icon name="x" /></button>
    </div>
    <div class="sb">{@render children()}</div>
    {#if footer}<div class="sf">{@render footer()}</div>{/if}
  </div>
</div>
