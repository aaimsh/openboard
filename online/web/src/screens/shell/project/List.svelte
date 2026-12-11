<script lang="ts">
  import type { CardFields } from '../../../lib/settings'
  import type { DoneWindow, LaneView } from '../../../lib/state/query'
  import type { Snapshot } from '../../../lib/types/Snapshot'
  import ListSection from './ListSection.svelte'

  interface Props {
    lanes: LaneView[]
    snap: Snapshot
    projectKey: string
    today: string
    /** What Settings show on cards, which rows show too. */
    show: CardFields
    compact: boolean
    /** How much of a Done lane's finished work shows. */
    doneWindow: DoneWindow
    /** The person can edit the project... */
    canEdit: boolean
    /** ...and the page is live, so they can now. */
    editable: boolean
    /** A work item just made, which shows where it went. */
    reveal: string | null
    onadd: (lane: string) => void
  }

  let { lanes, snap, projectKey, today, show, compact, doneWindow, canEdit, editable, reveal, onadd }: Props =
    $props()
  let list = $state<HTMLElement | null>(null)

  // A work item just made shows where it went, even at the bottom of a long list.
  $effect(() => {
    if (reveal === null || list === null) return
    list.querySelector(`[data-task="${reveal}"]`)?.scrollIntoView({ block: 'nearest' })
  })
</script>

<!-- The List layout (the Mac app's): a section per lane, the Backlog too, with the work items that
     show in board order. A row opens its work item; nothing is dragged here. -->
<div class="body">
  <div class={['list', compact && 'compact']} bind:this={list}>
    {#each lanes as view (view.lane.id)}
      <ListSection {view} {snap} {projectKey} {today} {show} {doneWindow} {canEdit} {editable} {reveal} {onadd} />
    {/each}
  </div>
</div>
