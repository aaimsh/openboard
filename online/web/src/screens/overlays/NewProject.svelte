<script lang="ts">
  import { api } from '../../lib/api'
  import { newId } from '../../lib/id'
  import { createProject, emptyKey, keyNote, type Suggestion } from '../../lib/new-project'
  import type { Op } from '../../lib/state/ops'
  import { trim } from '../../lib/state/text'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import type { Visibility } from '../../lib/types/Visibility'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    change: (op: Op) => boolean
    onclose: () => void
    /** The project was made, with this key: its board opens. */
    onmade: (key: string) => void
  }

  let { snap, change, onclose, onmade }: Props = $props()
  const id = $props.id()
  const workspace = $derived(snap.workspace.id)

  let name = $state('')
  let key = $state('')
  let visibility = $state<Visibility>('open')
  let error = $state('')
  // The server's key for the name typed, which knows the keys of projects this person can't see.
  // Until it comes, the key made here from the projects they can see shows.
  let suggestion = $state<Suggestion | null>(null)
  const empty = $derived(emptyKey(snap, name, suggestion))

  $effect(() => {
    const wanted = trim(name)
    const ws = workspace
    if (wanted === '') return
    let current = true
    const asking = setTimeout(() => {
      api<{ key: string }>('GET', `/workspaces/${ws}/projects/suggest-key?name=${encodeURIComponent(wanted)}`).then(
        (answer) => {
          if (current) suggestion = { name: wanted, key: answer.key }
        },
        () => {},
      )
    }, 150)
    return () => {
      current = false
      clearTimeout(asking)
    }
  })

  function create(e: SubmitEvent) {
    e.preventDefault()
    const made = createProject(snap, { name, key, visibility }, newId(), empty)
    if ('error' in made) {
      error = made.error
      return
    }
    error = ''
    // Refused here (offline, or no longer allowed), the form stays open with what was typed.
    if (made.op.type === 'CreateProject' && change(made.op)) onmade(made.op.project.key)
  }
</script>

<!-- M2's new project sheet, in the prototype's dialog: a name, a key, open or private. Return in a
     field creates it. -->
<Overlay {onclose}>
  {#snippet heading()}New project{/snippet}
  <form id="{id}-form" novalidate onsubmit={create}>
    <label class="f" for="{id}-name">Name</label>
    <input class="in" id="{id}-name" dir="auto" placeholder="Project name" autocomplete="off" bind:value={name} />
    <label class="f" for="{id}-key">Key</label>
    <div class="row">
      <input
        class="in key"
        id="{id}-key"
        dir="ltr"
        placeholder="Key, like WEB"
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
        aria-describedby="{id}-key-note"
        bind:value={key}
      />
      <span class="note" id="{id}-key-note">{keyNote(name, empty)}</span>
    </div>
    <fieldset>
      <legend>Who can see it</legend>
      <label><input type="radio" name="visibility" value="open" bind:group={visibility} /> Open: every member</label
      ><br />
      <label
        ><input type="radio" name="visibility" value="private" bind:group={visibility} /> Private: only people you add</label
      >
    </fieldset>
    <p class="note">New projects start with the lanes Backlog, To Do, In Progress and Done.</p>
    <div class="err" role="alert">{error}</div>
  </form>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button class="btn p" form="{id}-form">Create</button>
  {/snippet}
</Overlay>

<style>
  .key {
    width: 160px;
    text-transform: uppercase;
  }
  .key::placeholder {
    text-transform: none;
  }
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
</style>
