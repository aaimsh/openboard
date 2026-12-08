<script lang="ts">
  import type { Op } from '../../lib/state/ops'
  import { deleteQuestion } from '../../lib/structure'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    what: 'label' | 'module'
    id: string
    change: (op: Op) => boolean
    onclose: () => void
  }

  let { snap, what, id, change, onclose }: Props = $props()
  // What it costs, as it is now: someone may be changing those work items meanwhile. (The shell
  // closes this when the label or module goes.)
  const question = $derived(deleteQuestion(snap, what, id))

  function confirm() {
    const op: Op = what === 'label' ? { type: 'DeleteLabel', id } : { type: 'DeleteModule', id }
    if (change(op)) onclose()
  }
</script>

{#if question !== null}
  <Overlay {onclose}>
    {#snippet heading()}Delete the {what} <bdi>{question.name}</bdi>?{/snippet}
    <p>{question.text}</p>
    {#snippet footer()}
      <button type="button" class="btn" onclick={onclose}>Cancel</button>
      <button type="button" class="btn d" onclick={confirm}>Delete {what}</button>
    {/snippet}
  </Overlay>
{/if}
