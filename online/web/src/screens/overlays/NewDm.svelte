<script lang="ts">
  import { dmCandidates } from '../../lib/state/chat'
  import { myRole } from '../../lib/state/query'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Avatar from '../../parts/Avatar.svelte'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    onclose: () => void
    /** A person was chosen: the direct message with them opens, started if there is none. */
    onpick: (user: string) => void
  }

  let { snap, onclose, onpick }: Props = $props()
  const people = $derived(dmCandidates(snap))
</script>

<!-- The prototype's new message sheet (M4's): everyone the person can see who is active, but
     themselves. Choosing someone opens the direct message with them. -->
<Overlay {onclose}>
  {#snippet heading()}New message{/snippet}
  <p class="muted lead">
    {myRole(snap) === 'guest'
      ? 'As a guest you can message the owner, admins and people who share a project or channel with you.'
      : 'Choose a person.'}
  </p>
  {#if people.length === 0}
    <p class="note">No one to message yet.</p>
  {:else}
    <ul class="plain" aria-label="People">
      {#each people as p (p.id)}
        <li>
          <button type="button" class="li" onclick={() => onpick(p.id)}>
            <Avatar name={p.name} color={p.color} beside />
            <span class="t line" dir="auto">{p.name}</span>
            <span class={['role', p.role]}>{p.role}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
  {/snippet}
</Overlay>

<style>
  .lead {
    margin: 0 0 8px;
  }
  /* The prototype's row (.li), as a button. */
  .li {
    width: 100%;
    border: 0;
    background: none;
    text-align: start;
  }
</style>
