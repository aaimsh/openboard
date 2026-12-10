<script lang="ts">
  import { newChannel, type FieldError } from '../../lib/channel-forms'
  import { newId } from '../../lib/id'
  import { dmCandidates } from '../../lib/state/chat'
  import type { Op } from '../../lib/state/ops'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Avatar from '../../parts/Avatar.svelte'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    change: (op: Op) => boolean
    onclose: () => void
    /** The channel was made, with this id: it opens. */
    onmade: (id: string) => void
  }

  let { snap, change, onclose, onmade }: Props = $props()
  const id = $props.id()
  const people = $derived(dmCandidates(snap))

  let name = $state('')
  let topic = $state('')
  let isPrivate = $state(false)
  /** The people ticked, for a private channel. */
  let members = $state<string[]>([])
  let error = $state<FieldError | null>(null)
  let nameField: HTMLInputElement
  let topicField: HTMLInputElement

  function toggle(person: string) {
    members = members.includes(person) ? members.filter((m) => m !== person) : [...members, person]
  }

  function create(e: SubmitEvent) {
    e.preventDefault()
    const channel = newId()
    const made = newChannel(snap, { name, topic, private: isPrivate, members }, channel)
    // A field with a problem says why and takes the keyboard back.
    if ('error' in made) {
      error = made
      ;(made.field === 'name' ? nameField : topicField).focus()
      return
    }
    error = null
    // Refused here (offline, or no longer allowed), the form stays open with what was typed.
    if (change(made.op)) onmade(channel)
  }
</script>

<!-- The prototype's new channel sheet (M4's): a name, a topic, public or private, and a private
     channel's people. Return in a field creates it. -->
<Overlay {onclose}>
  {#snippet heading()}New channel{/snippet}
  <!-- A change clears the error: it may no longer be true. -->
  <form id="{id}-form" novalidate onsubmit={create} oninput={() => (error = null)}>
    <label class="f" for="{id}-name">Name</label>
    <input
      class="in"
      id="{id}-name"
      dir="auto"
      placeholder="design-review"
      autocomplete="off"
      aria-invalid={error?.field === 'name' ? 'true' : undefined}
      aria-describedby={error?.field === 'name' ? `${id}-error` : undefined}
      bind:this={nameField}
      bind:value={name}
    />
    <label class="f" for="{id}-topic">Topic</label>
    <input
      class="in"
      id="{id}-topic"
      dir="auto"
      placeholder="What it is for (optional)"
      autocomplete="off"
      aria-invalid={error?.field === 'topic' ? 'true' : undefined}
      aria-describedby={error?.field === 'topic' ? `${id}-error` : undefined}
      bind:this={topicField}
      bind:value={topic}
    />
    <fieldset>
      <legend>Who can see it</legend>
      <label
        ><input type="radio" name="kind" value={false} bind:group={isPrivate} /> Public: every member (not guests)</label
      ><br />
      <label><input type="radio" name="kind" value={true} bind:group={isPrivate} /> Private: only people you add</label>
    </fieldset>
    <div class="f" id="{id}-members">Members (private only)</div>
    <ul class="plain people" aria-labelledby="{id}-members">
      {#each people as p (p.id)}
        <li>
          <label class={['pick', !isPrivate && 'off']}>
            <input
              type="checkbox"
              checked={members.includes(p.id)}
              disabled={!isPrivate}
              onchange={() => toggle(p.id)}
            />
            <Avatar name={p.name} color={p.color} beside />
            <span class="t line" dir="auto">{p.name}</span>
            <span class={['role', p.role]}>{p.role}</span>
          </label>
        </li>
      {/each}
    </ul>
    <p class="note">Each project already has its own channel that follows project access.</p>
    <div class="err" id="{id}-error" role="alert">{error?.error ?? ''}</div>
  </form>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button class="btn p" form="{id}-form">Create</button>
  {/snippet}
</Overlay>

<style>
  /* The space above it is the fieldset's: a legend's own top margin isn't kept. */
  fieldset {
    border: 0;
    margin: 12px 0 0;
    padding: 0;
  }
  /* The prototype's field label (label.f). */
  legend {
    font-size: 12px;
    font-weight: 600;
    color: var(--mute);
    margin: 0 0 4px;
    padding: 0;
  }
  /* The desktop app's list: a few people in sight, the rest a scroll away. */
  .people {
    max-height: 220px;
    overflow: auto;
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 3px 0;
  }
  .pick .t {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    unicode-bidi: plaintext;
  }
  .pick.off {
    color: var(--mute);
  }
</style>
