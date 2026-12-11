<script lang="ts">
  import { tick } from 'svelte'
  import type { ImportJob } from '../../lib/import.svelte'
  import type { ImportMode } from '../../lib/state/calls'
  import { REFUSALS } from '../../lib/state/store'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    /** The picked file, on its way through the dialog's steps. */
    job: ImportJob
    /** The workspace's name, which Replace All's question names. */
    workspace: string
    /** Changes can be made now. */
    live: boolean
    onclose: () => void
  }

  let { job, workspace, live, onclose }: Props = $props()
  const id = $props.id()
  const offline = $derived(live ? undefined : REFUSALS.offline)
  let goBack = $state<HTMLButtonElement | null>(null)
  let replaceAll = $state<HTMLButtonElement | null>(null)
  let merge = $state<HTMLButtonElement | null>(null)
  let working = $state<HTMLElement | null>(null)
  let done = $state<HTMLButtonElement | null>(null)

  // An answer that comes once the dialog is closed shows as a toast.
  $effect(() => () => job.close())

  /** Replace All's second question, or back from it; the keyboard goes to the safe choice. */
  async function ask(step: 'choose' | 'confirm-replace') {
    job.ask(step)
    await tick()
    ;(step === 'confirm-replace' ? goBack : replaceAll)?.focus()
  }

  /** Sends the file; the keyboard waits on the note meanwhile, then goes to Done, or back to the
   * button that sent it when the server refused (the error says why). */
  async function send(mode: ImportMode) {
    const sent = job.send(mode)
    await tick()
    working?.focus()
    await sent
    await tick()
    ;(job.step === 'done' ? done : mode === 'merge' ? merge : replaceAll)?.focus()
  }
</script>

<!-- Import (M6's sheet, File > Import… and Settings' Data; the owner and admins): an export file
     merged into the workspace or replacing every project in it (asked twice), with who sees the
     projects it makes; then what came in. -->
<Overlay {onclose}>
  {#snippet heading()}
    {#if job.step === 'confirm-replace'}
      Replace every project in <bdi>{workspace}</bdi>?
    {:else if job.step === 'done'}
      Import complete
    {:else}
      Import “<bdi>{job.name}</bdi>”?
    {/if}
  {/snippet}
  {#if job.step === 'confirm-replace'}
    <p>
      Replace All deletes every project in the workspace, with its work items, pages and channel, for everyone, and
      then imports the file. You can't undo this.
    </p>
  {:else if job.step === 'done'}
    <p>{job.done}</p>
    <p class="note">The workspace reloads for everyone who has it open.</p>
  {:else}
    <p>
      Merge adds the file's projects and work items to this workspace, and updates the ones an earlier import of this
      file brought in. Replace All deletes every project in the workspace first.
    </p>
    <p class="note" id="{id}-who">New projects are</p>
    <div class="checks col" role="radiogroup" aria-labelledby="{id}-who">
      <label
        ><input
          type="radio"
          name="{id}-visibility"
          checked={job.visibility === 'open'}
          disabled={job.step === 'sending'}
          onchange={() => (job.visibility = 'open')}
        /> Open: every member</label
      >
      <label
        ><input
          type="radio"
          name="{id}-visibility"
          checked={job.visibility === 'private'}
          disabled={job.step === 'sending'}
          onchange={() => (job.visibility = 'private')}
        /> Private: only people you add</label
      >
    </div>
    <p class="err" role="alert">{job.error ?? ''}</p>
  {/if}
  {#snippet footer()}
    {#if job.step === 'sending'}
      <p class="note" role="status" tabindex="-1" bind:this={working}>
        Importing… The workspace reloads for everyone when it is done.
      </p>
    {:else if job.step === 'confirm-replace'}
      <button type="button" class="btn" bind:this={goBack} onclick={() => ask('choose')}>Go Back</button>
      <button type="button" class="btn d" disabled={!live} title={offline} onclick={() => send('replace')}
        >Delete All and Import</button
      >
    {:else if job.step === 'done'}
      <button type="button" class="btn p" bind:this={done} onclick={onclose}>Done</button>
    {:else}
      <button type="button" class="btn" onclick={onclose}>Cancel</button>
      <button
        type="button"
        class="btn d"
        bind:this={replaceAll}
        disabled={!live}
        title={offline}
        onclick={() => ask('confirm-replace')}>Replace All…</button
      >
      <button
        type="button"
        class="btn p"
        bind:this={merge}
        disabled={!live}
        title={offline}
        onclick={() => send('merge')}>Merge</button
      >
    {/if}
  {/snippet}
</Overlay>
