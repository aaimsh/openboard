<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { formatted } from '../../lib/notes.svelte'
  import type { PageConflict } from '../../lib/overlay'
  import { conflictBy } from '../../lib/page'
  import type { Settle } from '../../lib/state/docs'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    conflict: PageConflict
    /** What to keep: their text, or both (theirs, then this person's). */
    onsettle: (how: Settle) => void
    onclose: () => void
  }

  let { snap, conflict, onsettle, onclose }: Props = $props()
  // One conflict per dialog: the shell opens another for the next one.
  const { mine, theirs, by } = untrack(() => conflict)
  const who = $derived(conflictBy(snap, by))
  const theirsHtml = $derived(formatted(theirs, snap))
  const mineHtml = $derived(formatted(mine, snap))
  let settled = false

  function settle(how: Settle) {
    settled = true
    onsettle(how)
    onclose()
  }

  // Closed without a choice (Escape, the close button, going elsewhere), both texts are kept:
  // nothing the person typed is dropped.
  onDestroy(() => {
    if (!settled) onsettle('both')
  })
</script>

<!-- The prototype's conflict dialog: what was saved, by whom, and what this person typed, formatted.
     Keep theirs drops what this person typed; keep both puts it below theirs. -->
<Overlay wide {onclose}>
  {#snippet heading()}Your save conflicted{/snippet}
  <p>
    Someone saved this page while your change was on its way. Nothing you typed is dropped: both texts are kept so
    you can merge them.
  </p>
  <div class="f">Saved by <bdi>{who}</bdi> (current)</div>
  <div class="box">
    {#if theirs.trim() === ''}<p class="muted">No text.</p>{:else}<div class="md">{@html theirsHtml ?? ''}</div>{/if}
  </div>
  <div class="f">Your text</div>
  <div class="box">
    {#if mine.trim() === ''}<p class="muted">No text.</p>{:else}<div class="md">{@html mineHtml ?? ''}</div>{/if}
  </div>
  {#snippet footer()}
    <button type="button" class="btn" onclick={() => settle('theirs')}>Keep theirs</button>
    <button type="button" class="btn p" onclick={() => settle('both')}>Keep both, mine below theirs</button>
  {/snippet}
</Overlay>
