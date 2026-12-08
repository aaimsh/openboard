<script lang="ts">
  import { on } from 'svelte/events'
  import {
    assigneeChoices,
    assigneeOf,
    assigneeValue,
    keepLanes,
    labelChoices,
    moduleChoices,
    PRIORITY_CHOICES,
    shownFilter,
  } from '../../../lib/board'
  import { CardDrag } from '../../../lib/drag.svelte'
  import { filters } from '../../../lib/filters.svelte'
  import { shellContext } from '../../../lib/shell-context'
  import { board, filterIsEmpty, type Filter, type LaneView } from '../../../lib/state/query'
  import type { Priority } from '../../../lib/types/Priority'
  import type { ProjectRecord } from '../../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../../lib/types/Snapshot'
  import CardFace from '../../../parts/CardFace.svelte'
  import Lane from './Lane.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    today: string
    /** The person can edit the project... */
    canEdit: boolean
    /** ...and the page is live, so they can now. */
    editable: boolean
    /** A card just made, which shows where it went. */
    reveal: string | null
  }

  let { snap, project, today, canEdit, editable, reveal }: Props = $props()
  const shell = shellContext()

  const filter = $derived(shownFilter(snap, project.id, filters.of(project.id)))
  // Lanes that show the same as before stay the same objects, so only lanes that changed redraw.
  const shown: { lanes: LaneView[] } = { lanes: [] }
  const lanes = $derived((shown.lanes = keepLanes(shown.lanes, board(snap, project.id, filter, null))))

  let boardEl = $state<HTMLElement | null>(null)
  let liftedEl = $state<HTMLElement | null>(null)
  const drag = new CardDrag({
    board: () => boardEl,
    lifted: () => liftedEl,
    cards: (lane) => lanes.find((v) => v.lane.id === lane)?.cards ?? [],
    change: (op) => shell.change(op),
  })
  const liftedFrom = $derived(
    drag.lifted === null ? undefined : lanes.find((v) => v.lane.id === drag.lifted!.task.lane_id),
  )

  // A finger dragging a card mustn't scroll the page; the browser asks before the touch starts.
  $effect(() => (boardEl === null ? undefined : on(boardEl, 'touchmove', drag.touchMove, { passive: false })))
  $effect(() => () => drag.destroy())
  // The drag ends when changes can't be made any more, or the card leaves the board.
  $effect(() => {
    const dragged = drag.dragged
    if (dragged !== null && (!editable || !lanes.some((v) => v.cards.some((c) => c.id === dragged)))) drag.cancel()
  })

  // A card just made shows where it went, even at the bottom of a long lane.
  $effect(() => {
    if (reveal === null || boardEl === null) return
    boardEl.querySelector(`[data-task="${reveal}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  })

  function set(change: Filter) {
    filters.set(project.id, { ...filters.of(project.id), ...change })
  }
</script>

<!-- The board's filters (M2's: assignee, label, module and priority), then its lanes. -->
<div class="row filters">
  <label
    >Assignee
    <select
      class="in"
      bind:value={() => assigneeValue(filter.assignee ?? 'anyone'), (v) => set({ assignee: assigneeOf(v) })}
    >
      {#each assigneeChoices(snap, project.id, filter.assignee ?? 'anyone') as c (c.value)}
        <option value={c.value}>{c.text}</option>
      {/each}
    </select></label
  >
  <label
    >Label
    <select class="in" bind:value={() => filter.label ?? '', (v) => set({ label: v === '' ? null : v })}>
      {#each labelChoices(snap, project.id) as c (c.value)}<option value={c.value}>{c.text}</option>{/each}
    </select></label
  >
  <label
    >Module
    <select class="in" bind:value={() => filter.module ?? '', (v) => set({ module: v === '' ? null : v })}>
      {#each moduleChoices(snap, project.id) as c (c.value)}<option value={c.value}>{c.text}</option>{/each}
    </select></label
  >
  <label
    >Priority
    <select
      class="in"
      bind:value={() => filter.priority ?? '', (v) => set({ priority: v === '' ? null : (v as Priority) })}
    >
      {#each PRIORITY_CHOICES as c (c.value)}<option value={c.value}>{c.text}</option>{/each}
    </select></label
  >
  {#if !filterIsEmpty(filter)}
    <button type="button" class="btn s" onclick={() => filters.set(project.id, {})}>Clear filters</button>
  {/if}
  {#if editable}
    <span class="faint">Drag cards between lanes.</span>
  {:else if !canEdit}
    <span class="faint">View only: cards can't be dragged.</span>
  {/if}
</div>
<div class="body">
  <div class="board" bind:this={boardEl}>
    {#each lanes as view (view.lane.id)}
      <Lane
        {view}
        {snap}
        projectKey={project.key}
        {today}
        {canEdit}
        {editable}
        {drag}
        {reveal}
        onadd={(lane) => shell.open({ kind: 'new-task', project: project.id, lane })}
      />
    {/each}
  </div>
</div>
{#if drag.lifted !== null}
  <div class="lifted" bind:this={liftedEl} style:width="{drag.lifted.width}px" aria-hidden="true">
    <div class="card">
      <CardFace
        task={drag.lifted.task}
        people={snap.people}
        labels={snap.labels}
        modules={snap.modules}
        projectKey={project.key}
        done={liftedFrom?.lane.status === 'done'}
        {today}
      />
    </div>
  </div>
{/if}
