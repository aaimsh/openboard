<script lang="ts">
  import { untrack } from 'svelte'
  import { defaultLane, newTask } from '../../lib/board'
  import { newId } from '../../lib/id'
  import { prefs } from '../../lib/prefs.svelte'
  import { KIND_TITLES, PRIORITIES, PRIORITY_TITLES, TASK_KINDS } from '../../lib/state/model'
  import type { Op } from '../../lib/state/ops'
  import { assignable, lanes } from '../../lib/state/query'
  import type { Priority } from '../../lib/types/Priority'
  import type { ProjectRecord } from '../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import type { TaskKind } from '../../lib/types/TaskKind'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    /** The lane it was opened from; else the first To Do lane. */
    lane: string | null
    change: (op: Op) => boolean
    onclose: () => void
    /** The work item was made, with this id. */
    onmade: (id: string) => void
  }

  let { snap, project, lane, change, onclose, onmade }: Props = $props()
  const id = $props.id()
  const here = $derived(lanes(snap, project.id))
  const people = $derived(assignable(snap, project.id))

  let title = $state('')
  let notes = $state('')
  let chosenLane = $state(untrack(() => lane))
  let kind = $state<TaskKind>('task')
  let priority = $state<Priority>('none')
  let chosenAssignee = $state('')
  let due = $state('')
  let dueField: HTMLInputElement
  let error = $state('')
  // A lane or a person that goes while the form is open falls back to the default.
  const laneId = $derived(here.some((l) => l.id === chosenLane) ? chosenLane! : (defaultLane(here)?.id ?? ''))
  const assignee = $derived(people.some((p) => p.id === chosenAssignee) ? chosenAssignee : '')

  function create(e: SubmitEvent) {
    e.preventDefault()
    const dueComplete = !dueField.validity.badInput
    const fields = { title, notes, lane: laneId, kind, priority, assignee, due, dueComplete }
    // At the top or bottom of its lane, as Settings say.
    const made = newTask(fields, project.id, newId(), prefs.now.new_items === 'top')
    if (typeof made === 'string') {
      error = made
      return
    }
    error = ''
    // Refused (offline, or no longer allowed), the form stays open with what was typed.
    if (change({ type: 'CreateTask', task: made })) {
      onmade(made.id)
      onclose()
    }
  }

  /** Cmd-Return (Ctrl-Return) in the notes creates it too; Return alone is a new line there. */
  function notesKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault()
      ;(e.currentTarget as HTMLTextAreaElement).form?.requestSubmit()
    }
  }
</script>

<!-- The prototype's New work item: title, notes, then lane, type, priority, assignee and due date.
     Return in the title creates it. -->
<Overlay {onclose}>
  {#snippet heading()}New work item in <bdi>{project.name}</bdi>{/snippet}
  <form id="{id}-form" class="new-task" novalidate onsubmit={create}>
    <input class="in ttlin" placeholder="Title" aria-label="Title" dir="auto" bind:value={title} />
    <label class="f" for="{id}-notes">Notes</label>
    <textarea class="in" id="{id}-notes" dir="auto" placeholder="Markdown" bind:value={notes} onkeydown={notesKey}
    ></textarea>
    <div class="row fields">
      <label
        >Lane
        <select class="in" bind:value={() => laneId, (v) => (chosenLane = v)}>
          {#each here as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
        </select></label
      >
      <label
        >Type
        <select class="in" bind:value={kind}>
          {#each TASK_KINDS as k (k)}<option value={k}>{KIND_TITLES[k]}</option>{/each}
        </select></label
      >
      <label
        >Priority
        <select class="in" bind:value={priority}>
          {#each [...PRIORITIES].reverse() as p (p)}<option value={p}>{PRIORITY_TITLES[p]}</option>{/each}
        </select></label
      >
      <label
        >Assignee
        <select class="in" bind:value={() => assignee, (v) => (chosenAssignee = v)}>
          <option value="">None</option>
          {#each people as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
        </select></label
      >
      <label>Due <input type="date" class="in" bind:value={due} bind:this={dueField} /></label>
    </div>
    <div class="err" role="alert">{error}</div>
    <p class="note">
      The app makes the new item's id itself, so a retry after a dropped connection can't create it twice.
    </p>
  </form>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button class="btn p" form="{id}-form">Create</button>
  {/snippet}
</Overlay>
