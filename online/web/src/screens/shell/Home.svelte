<script lang="ts">
  import { named } from '../../lib/colors'
  import type { IconName } from '../../lib/icons'
  import { workspacePath } from '../../lib/route'
  import { firstName, greeting, longDate } from '../../lib/shell'
  import { levelName } from '../../lib/state/access'
  import { home, me } from '../../lib/state/query'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import type { TaskRecord } from '../../lib/types/TaskRecord'
  import { pathOf } from '../../lib/view'
  import Icon from '../../parts/Icon.svelte'
  import ProjectGlyph from '../../parts/ProjectGlyph.svelte'
  import TaskRow from '../../parts/TaskRow.svelte'

  interface Props {
    snap: Snapshot
    /** Today and the hour where this browser is. */
    today: string
    hour: number
    slug: string
  }

  let { snap, today, hour, slug }: Props = $props()
  const h = $derived(home(snap, today))
  const person = $derived(me(snap))
</script>

<div class="body">
  <div class="pad">
    <h1 class="hello" dir="auto">{greeting(hour)}, <bdi>{firstName(person?.name ?? '')}</bdi></h1>
    <p class="muted when">
      {longDate(today)}{person?.role === 'guest' ? ' · You are a guest: you see only the projects you were added to.' : ''}
    </p>
    <div class="grid2">
      {@render card('Assigned to me', 'user', h.assigned, 'Nothing assigned to you.')}
      {@render card('Overdue', 'cal', h.overdue, 'Nothing overdue.')}
      {@render card('Due this week', 'cal', h.dueThisWeek, 'Nothing due this week.')}
      {@render card('In progress', 'board', h.inProgress, 'Nothing in progress.')}
    </div>
    <h3 class="projects">Projects</h3>
    <div class="grid2">
      {#each h.projects as p (p.project.id)}
        {@const level = levelName(p.level)}
        <a class="card2" href={workspacePath(slug, ...pathOf({ kind: 'project', key: p.project.key, tab: 'board' }))}>
          <h3>
            <ProjectGlyph project={p.project} size={22} />
            <span class="name line" dir="auto">{p.project.name}</span>
            <span class={['role', level]}>{level}</span>
          </h3>
          <div class="bar"><i style:width="{p.percent}%" style:background={named(p.project.color)}></i></div>
          <div class="row muted stats"><span class="open">{p.open} open</span><span>{p.percent}%</span></div>
        </a>
      {/each}
    </div>
  </div>
</div>

{#snippet card(title: string, icon: IconName, list: TaskRecord[], empty: string)}
  <section class="card2" aria-label={title}>
    <h3><Icon name={icon} /> {title} <span class="cnt">{list.length}</span></h3>
    {#each list.slice(0, 8) as task (task.id)}
      <TaskRow {snap} {task} {today} />
    {:else}
      <div class="note">{empty}</div>
    {/each}
  </section>
{/snippet}

<style>
  /* The prototype's homeView, whose sizes it wrote inline. */
  .hello {
    font-size: 30px;
    margin: 4px 0 0;
  }
  .when {
    margin: 2px 0 18px;
  }
  .projects {
    margin: 22px 0 10px;
  }
  .name {
    flex: 1;
  }
  .stats {
    font-size: 12px;
    margin-top: 6px;
  }
  .open {
    flex: 1;
  }
</style>
