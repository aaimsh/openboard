<script lang="ts">
  import { glyphColors } from '../../lib/colors'
  import { Lazy } from '../../lib/lazy.svelte'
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
  import Access from './project/Access.svelte'
  import Archive from './project/Archive.svelte'
  import Board from './project/Board.svelte'
  import Docs from './project/Docs.svelte'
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
    ['overview', 'Overview'],
    ['docs', 'Docs'],
    ['archive', 'Archive'],
    ['labels', 'Labels and modules'],
    ['access', 'Members & access'],
  ]
  // The Overview comes when it is first opened: most visits only see the board.
  const overviewTab = new Lazy(() => import('./project/Overview.svelte').then((m) => m.default))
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
  <!-- The tabs and the button stay together, at the end of the line, when a long name moves them
       to a line of their own. -->
  <div class="end">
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
</div>
{#if tab === 'board'}
  <Board {snap} {project} {today} {canEdit} {editable} {reveal} />
{:else if tab === 'overview'}
  {@const Overview = overviewTab.get()}
  {#if Overview === null}
    <div class="body"><div class="pad"><p class="note">Loading…</p></div></div>
  {:else}
    <Overview {snap} {project} {slug} {today} {canEdit} {live} />
  {/if}
{:else if tab === 'docs'}
  <Docs {snap} {project} {slug} {live} />
{:else if tab === 'archive'}
  <Archive {snap} {project} {today} {canEdit} {live} />
{:else if tab === 'labels'}
  <Structure {snap} {project} {canEdit} {live} />
{:else}
  <!-- Made again for another project, so the add row starts over. -->
  {#key project.id}<Access {snap} {project} {live} />{/key}
{/if}

<style>
  .end {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 10px;
    margin-inline-start: auto;
  }
</style>
