<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { formatted } from '../../lib/notes.svelte'
  import type { NotesConflict } from '../../lib/overlay'
  import type { Op } from '../../lib/state/ops'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    conflict: NotesConflict
    change: (op: Op) => boolean
    /** A choice was made: the item's sheet opens, to see or merge the result. */
    onpicked: () => void
    onclose: () => void
  }

  let { snap, conflict, change, onpicked, onclose }: Props = $props()
  // One conflict per dialog: the shell opens another for the next one.
  const { task, mine, theirs, theirsVersion } = untrack(() => conflict)
  const theirsHtml = $derived(formatted(theirs, snap))
  const mineHtml = $derived(formatted(mine, snap))
  let picked = false

  function keepBoth() {
    change({ type: 'UpdateTask', id: task, patch: { notes: `${theirs}\n\n${mine}`, notes_version: theirsVersion } })
  }

  function pick(both: boolean) {
    picked = true
    if (both) keepBoth()
    onpicked()
  }

  // Closed without a choice (Escape, the close button, going elsewhere), both texts are kept:
  // nothing the person typed is dropped.
  onDestroy(() => {
    if (!picked) keepBoth()
  })
</script>

<!-- The prototype's conflict dialog, for notes (M2's words): what was saved, and what this person
     typed, formatted. -->
<Overlay wide {onclose}>
  {#snippet heading()}Your save conflicted{/snippet}
  <p>
    Someone saved these notes while your change was on its way. Nothing you typed is dropped: both texts are kept so
    you can merge them.
  </p>
  <div class="f">Saved (current)</div>
  <div class="box">
    {#if theirs === ''}<p class="muted">No notes.</p>{:else}<div class="md">{@html theirsHtml ?? ''}</div>{/if}
  </div>
  <div class="f">Your text</div>
  <div class="box">
    {#if mine === ''}<p class="muted">No notes.</p>{:else}<div class="md">{@html mineHtml ?? ''}</div>{/if}
  </div>
  {#snippet footer()}
    <button type="button" class="btn" onclick={() => pick(false)}>Keep theirs</button>
    <button type="button" class="btn p" onclick={() => pick(true)}>Keep both, mine below theirs</button>
  {/snippet}
</Overlay>
