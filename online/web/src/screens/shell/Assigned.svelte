<script lang="ts">
  import { assignedToMe } from '../../lib/state/query'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import TaskRow from '../../parts/TaskRow.svelte'

  let { snap, today, slug }: { snap: Snapshot; today: string; slug: string } = $props()
  const tasks = $derived(assignedToMe(snap))
</script>

<div class="head"><h1>Assigned to me</h1><span class="muted">Open work in projects you can see.</span></div>
<div class="body">
  <div class="pad">
    {#each tasks as task (task.id)}
      <TaskRow {snap} {task} {today} {slug} />
    {:else}
      <div class="empty">Nothing is assigned to you.</div>
    {/each}
  </div>
</div>
