<script lang="ts">
  import { moveOp, moveRows } from '../../lib/page'
  import type { Op } from '../../lib/state/ops'
  import type { DocRecord } from '../../lib/types/DocRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Icon from '../../parts/Icon.svelte'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    /** The page, which this person can edit. */
    doc: DocRecord
    change: (op: Op) => boolean
    onclose: () => void
  }

  let { snap, doc, change, onclose }: Props = $props()
  const rows = $derived(moveRows(snap, doc))

  /** Moves the page there, last, with the pages under it, and closes; where it is changes nothing.
   * A move that can't be made now leaves the dialog open, and the toast says why. */
  function pick(parent: string | null) {
    const op = moveOp(doc, parent)
    if (op !== null && !change(op)) return
    onclose()
  }
</script>

<!-- M5's Move: the top of the page's place, or under one of its pages; the keyboard starts where the
     page is now. -->
<Overlay first="[aria-current]" {onclose}>
  {#snippet heading()}Move <bdi>{doc.title}</bdi>{/snippet}
  <p class="note">Pick where it goes. It goes last there, with the pages under it.</p>
  <ul class="plain rows" aria-label="Places">
    {#each rows as r (r.parent ?? '')}
      <li>
        <button
          type="button"
          class={['li', r.here && 'on']}
          style:padding-inline-start="{6 + r.depth * 18}px"
          aria-current={r.here ? 'true' : undefined}
          onclick={() => pick(r.parent)}
        >
          {#if r.parent === null}
            <span class="t line">Top of <bdi>{r.title}</bdi></span>
          {:else}
            <Icon name="doc" />
            <span class="t line" dir="auto">{r.title}</span>
          {/if}
          {#if r.here}<span class="cnt">here</span>{/if}
        </button>
      </li>
    {/each}
  </ul>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
  {/snippet}
</Overlay>

<style>
  .rows {
    max-height: 420px;
    overflow: auto;
  }
  .rows .on {
    background: var(--sel);
  }
  .rows button {
    width: 100%;
    border: 0;
    background: none;
    text-align: start;
    font: inherit;
    color: inherit;
  }
</style>
