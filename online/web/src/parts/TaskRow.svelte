<script lang="ts">
  import { workspacePath } from '../lib/route'
  import { shortDate } from '../lib/shell'
  import { isOverdue, taskRef } from '../lib/state/query'
  import type { Snapshot } from '../lib/types/Snapshot'
  import type { TaskRecord } from '../lib/types/TaskRecord'
  import { pathOf } from '../lib/view'
  import Avatar from './Avatar.svelte'
  import KindIcon from './KindIcon.svelte'

  interface Props {
    snap: Snapshot
    task: TaskRecord
    /** Where this browser is, for what is overdue. */
    today: string
    /** The workspace's address. */
    slug: string
  }

  let { snap, task, today, slug }: Props = $props()
  const project = $derived(snap.projects[task.project_id])
  const assignee = $derived(task.assignee_id === null ? undefined : snap.people[task.assignee_id])
</script>

<!-- One work item as a row (the prototype's taskRow): type, id, title, project, due date, assignee. -->
<a class="li" href={project && workspacePath(slug, ...pathOf({ kind: 'project', key: project.key, tab: 'board' }))}>
  <KindIcon kind={task.kind} />
  <span class="mono faint">{taskRef(snap, task)}</span>
  <span class="t" dir="auto">{task.title}</span>
  {#if project}<span class="cnt">{project.key}</span>{/if}
  {#if task.due_date !== null}
    <span class={['cnt', isOverdue(snap, task, today) && 'late']}>{shortDate(task.due_date)}</span>
  {/if}
  {#if assignee}<Avatar name={assignee.name} color={assignee.color} off={assignee.deactivated} />{/if}
</a>
