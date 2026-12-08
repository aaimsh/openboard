<script lang="ts">
  import { glyphColors } from '../../lib/colors'
  import { workspacePath } from '../../lib/route'
  import { shellContext } from '../../lib/shell-context'
  import { Level, levelName } from '../../lib/state/access'
  import { level } from '../../lib/state/query'
  import { REFUSALS } from '../../lib/state/store'
  import type { ProjectRecord } from '../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import { pathOf, type Tab } from '../../lib/view'
  import Icon from '../../parts/Icon.svelte'
  import ProjectGlyph from '../../parts/ProjectGlyph.svelte'
  import Archive from './project/Archive.svelte'
  import Board from './project/Board.svelte'
  import Structure from './project/Structure.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    tab: Tab
    slug: string
    today: string
    /** Changes can be made: the page is live. */
    live: boolean
    /** A work item just made, which its card shows. */
    reveal: string | null
  }

  let { snap, project, tab, slug, today, live, reveal }: Props = $props()
  const shell = shellContext()
  const mine = $derived(level(snap, project.id))
  const canEdit = $derived(mine >= Level.Edit)
  const editable = $derived(canEdit && live)
  const TABS: [Tab, string][] = [
    ['board', 'Board'],
    ['archive', 'Archive'],
    ['labels', 'Labels and modules'],
  ]
</script>

<div class="head" style:background="linear-gradient(90deg,{glyphColors(project)[0]}18,transparent 60%)">
  <ProjectGlyph {project} size={26} />
  <h1 dir="auto">{project.name}</h1>
  <span class="mono faint">{project.key}</span>
  {#if project.visibility === 'private'}
    <span class="chip"><Icon name="lock" /> Private</span>
  {:else}
    <span class="chip">Open to all members</span>
  {/if}
  {#if project.archived_at !== null}<span class="chip">Archived: read-only</span>{/if}
  <span class={['role', levelName(mine)]} title="Your access">You can {levelName(mine)}</span>
  <span class="sp"></span>
  <nav class="tabs" aria-label="Project">
    {#each TABS as [to, title] (to)}
      <a
        class={[to === tab && 'on']}
        href={workspacePath(slug, ...pathOf({ kind: 'project', key: project.key, tab: to }))}
        aria-current={to === tab ? 'page' : undefined}>{title}</a
      >
    {/each}
  </nav>
  <button
    type="button"
    class="btn p"
    disabled={!editable}
    title={!canEdit ? 'You can view this project, not edit it' : !live ? REFUSALS.offline : undefined}
    onclick={() => shell.open({ kind: 'new-task', project: project.id, lane: null })}
    ><Icon name="plus" /> New work item</button
  >
</div>
{#if tab === 'board'}
  <Board {snap} {project} {today} {canEdit} {editable} {reveal} />
{:else if tab === 'archive'}
  <Archive {snap} {project} {today} {canEdit} {live} />
{:else}
  <Structure {snap} {project} {canEdit} {live} />
{/if}
