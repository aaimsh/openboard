<script lang="ts">
  import { workspacePath } from '../../lib/route'
  import { pinned } from '../../lib/state/query'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import { pathOf } from '../../lib/view'
  import Icon from '../../parts/Icon.svelte'
  import TaskRow from '../../parts/TaskRow.svelte'

  let { snap, today, slug }: { snap: Snapshot; today: string; slug: string } = $props()
  const pins = $derived(pinned(snap))
</script>

<div class="head">
  <h1>Pinned</h1>
  <span class="muted">Pins are yours alone. Anyone who can view a project can pin from it.</span>
</div>
<div class="body">
  <div class="pad">
    {#each pins as p (p.pin.id)}
      {#if p.kind === 'task'}
        <TaskRow {snap} task={p.task} {today} {slug} />
      {:else}
        {@const key = snap.projects[p.module.project_id]?.key ?? ''}
        <a class="li" href={workspacePath(slug, ...pathOf({ kind: 'project', key, tab: 'labels' }))}>
          <Icon name="folder" />
          <span class="t">Module: <bdi>{p.module.name}</bdi></span>
          <span class="cnt">{key}</span>
        </a>
      {/if}
    {:else}
      <div class="empty">Nothing pinned. Open a work item and choose Pin.</div>
    {/each}
  </div>
</div>
