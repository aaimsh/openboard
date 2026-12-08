<script lang="ts">
  import { tick } from 'svelte'
  import { shellContext } from '../../../lib/shell-context'
  import { archivedTasks, taskRef } from '../../../lib/state/query'
  import { REFUSALS } from '../../../lib/state/store'
  import type { ProjectRecord } from '../../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../../lib/types/Snapshot'
  import type { TaskRecord } from '../../../lib/types/TaskRecord'
  import TaskRow from '../../../parts/TaskRow.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    today: string
    /** The person can edit the project... */
    canEdit: boolean
    /** ...and the page is live: changes can be made now. */
    live: boolean
  }

  let { snap, project, today, canEdit, live }: Props = $props()
  const shell = shellContext()
  const items = $derived(archivedTasks(snap, project.id))

  /** Puts the item back in its lane. Its row goes, so the keyboard goes to the next row's Restore
   * button, the one before, or the tab. */
  function restore(e: MouseEvent, task: TaskRecord) {
    const row = (e.currentTarget as HTMLElement).closest('li')
    const near = row?.nextElementSibling ?? row?.previousElementSibling
    const next =
      near?.querySelector<HTMLElement>('button') ?? document.querySelector<HTMLElement>('.tabs [aria-current="page"]')
    if (shell.change({ type: 'RestoreTask', id: task.id })) void tick().then(() => next?.focus())
  }
</script>

<!-- M2's Archive tab: the project's archived work items, last archived first. Each opens over the
     tab; editors restore them. -->
<div class="body">
  <div class="pad">
    <p class="note">
      Archived work items are hidden from the board and from search. Restoring puts one back in its lane, with its
      history.
    </p>
    {#if items.length === 0}
      <p class="note none">Nothing archived.</p>
    {:else}
      <ul class="plain">
        {#each items as task (task.id)}
          <li>
            <TaskRow {snap} {task} {today} />
            {#if canEdit}
              <button
                type="button"
                class="btn s"
                disabled={!live}
                title={live ? undefined : REFUSALS.offline}
                aria-label="Restore {taskRef(snap, task)}"
                onclick={(e) => restore(e, task)}>Restore</button
              >
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

<style>
  li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  li > :global(.li) {
    flex: 1;
    min-width: 0;
  }
  .none {
    padding: 12px 0;
  }
</style>
