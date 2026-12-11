<script lang="ts">
  import { shortDate } from '../lib/shell'
  import { isOverdue, taskRef } from '../lib/state/query'
  import type { Snapshot } from '../lib/types/Snapshot'
  import type { TaskRecord } from '../lib/types/TaskRecord'
  import { itemHref } from '../lib/view'
  import Avatar from './Avatar.svelte'
  import KindIcon from './KindIcon.svelte'

  interface Props {
    snap: Snapshot
    task: TaskRecord
    /** Where this browser is, for what is overdue. */
    today: string
    /** The row is dragged to a new place (Pinned): the link isn't dragged out of the page. */
    held?: boolean
  }

  let { snap, task, today, held = false }: Props = $props()
  const project = $derived(snap.projects[task.project_id])
  const assignee = $derived(task.assignee_id === null ? undefined : snap.people[task.assignee_id])
</script>

<!-- One work item as a row (the prototype's taskRow): type, id, title, project, due date, assignee.
     It opens the item over the screen it is on, once the server has numbered it. -->
<a
  class="li"
  href={task.number > 0 ? itemHref(taskRef(snap, task)) : undefined}
  draggable={held ? 'false' : undefined}
>
  <KindIcon kind={task.kind} />
  <span class="mono faint">{taskRef(snap, task)}</span>
  <span class="t line" dir="auto">{task.title}</span>
  {#if project}<span class="cnt">{project.key}</span>{/if}
  {#if task.due_date !== null}
    <span class={['cnt', isOverdue(snap, task, today) && 'late']}>{shortDate(task.due_date)}</span>
  {/if}
  {#if assignee}<Avatar name={assignee.name} color={assignee.color} off={assignee.deactivated} />{/if}
</a>
