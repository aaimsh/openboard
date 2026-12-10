<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import Icon from './Icon.svelte'

  interface Props {
    /** The heading, which names the dialog. */
    heading?: Snippet
    /** In place of a heading, what the top bar shows (the work item's type, id and project, and
     * its Pin button); `name` names the dialog then. */
    bar?: Snippet
    name?: string
    /** The prototype's wide sheet. */
    wide?: boolean
    /** The work item's sheet: tall, and its body lays itself out (`.detail`). */
    tall?: boolean
    /** Shows only if it is still open after a moment: it stands in for a dialog whose code is
     * still loading, which mostly comes sooner. */
    late?: boolean
    /** What in its body takes the keyboard as it opens, in place of its first field or button. */
    first?: string
    onclose: () => void
    children: Snippet
    /** The buttons along the bottom. */
    footer?: Snippet
  }

  let {
    heading,
    bar,
    name,
    wide = false,
    tall = false,
    late = false,
    first = ':is(input, textarea, select, button)',
    onclose,
    children,
    footer,
  }: Props = $props()
  const id = $props.id()
  let sheet: HTMLElement
  let pressedOutside = false

  // Opening puts the keyboard in the first field of a form, or on the sheet itself. (Closing gives
  // it back to whatever had it: the shell knows that, from before the page under the sheet went
  // inert.)
  $effect(() => {
    ;(sheet.querySelector<HTMLElement>(`.sb ${untrack(() => first)}`) ?? sheet).focus()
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
  class={['scrim', late && 'late']}
  role="presentation"
  onpointerdown={(e) => (pressedOutside = e.target === e.currentTarget)}
  onclick={(e) => {
    if (pressedOutside && e.target === e.currentTarget) onclose()
  }}
>
  <div
    class={['sheet', wide && 'wide', tall && 'tall']}
    role="dialog"
    aria-modal="true"
    aria-labelledby={heading ? `${id}-title` : undefined}
    aria-label={heading ? undefined : name}
    tabindex="-1"
    bind:this={sheet}
  >
    <div class="sh">
      {#if heading}
        <h2 id="{id}-title" dir="auto">{@render heading()}</h2>
      {:else if bar}
        {@render bar()}
      {/if}
      <button type="button" class="x" title="Close" aria-label="Close" onclick={onclose}><Icon name="x" /></button>
    </div>
    {#if tall}
      {@render children()}
    {:else}
      <div class="sb">{@render children()}</div>
    {/if}
    {#if footer}<div class="sf">{@render footer()}</div>{/if}
  </div>
</div>

<style>
  .late {
    animation: late 0s 300ms both;
  }
  @keyframes late {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }
</style>
