<script lang="ts">
  import { drawnCards, FIRST_BATCH, nextLimit, showsStatus } from '../../../lib/board'
  import { hiddenNote, type CardFields } from '../../../lib/settings'
  import { STATUS_TITLES } from '../../../lib/state/model'
  import { refFor, type DoneWindow, type LaneView } from '../../../lib/state/query'
  import { REFUSALS } from '../../../lib/state/store'
  import type { Snapshot } from '../../../lib/types/Snapshot'
  import { itemHref } from '../../../lib/view'
  import Avatar from '../../../parts/Avatar.svelte'
  import Icon from '../../../parts/Icon.svelte'
  import KindIcon from '../../../parts/KindIcon.svelte'
  import TaskChips from '../../../parts/TaskChips.svelte'

  interface Props {
    view: LaneView
    snap: Snapshot
    projectKey: string
    today: string
    /** What Settings show on cards, which rows show too. */
    show: CardFields
    /** How much of a Done lane's finished work shows. */
    doneWindow: DoneWindow
    /** The person can edit the project... */
    canEdit: boolean
    /** ...and the page is live, so they can now. */
    editable: boolean
    /** A work item just made here, which shows where it went. */
    reveal: string | null
    onadd: (lane: string) => void
  }

  let { view, snap, projectKey, today, show, doneWindow, canEdit, editable, reveal, onadd }: Props = $props()
  const id = $derived(view.lane.id)
  const done = $derived(view.lane.status === 'done')

  // A long section draws a batch of rows and a batch more each frame, as a long lane does
  // (board.ts), so a list of hundreds shows at once and fills in over the next frames.
  let limit = $state(FIRST_BATCH)
  const drawn = $derived(drawnCards(view.cards, limit))
  $effect(() => {
    const count = view.cards.length
    const next = nextLimit(count, limit)
    if (count <= limit) {
      if (next !== limit) limit = next
      return
    }
    let timer: ReturnType<typeof setTimeout> | undefined
    const frame = requestAnimationFrame(() => (timer = setTimeout(() => (limit = next))))
    return () => {
      cancelAnimationFrame(frame)
      clearTimeout(timer)
    }
  })
</script>

<!-- A lane in the List: its name, its status when the name doesn't say it, how many work items
     show, and + to add one; then a row per work item: type and id, title, then priority, labels
     (two at most), due date and module as Settings show them, and the assignee. -->
<section data-lane={id} aria-labelledby="list-{id}">
  <h3>
    <span id="list-{id}" dir="auto">{view.lane.name}</span>
    {#if showsStatus(view.lane)}<span class="st">{STATUS_TITLES[view.lane.status]}</span>{/if}
    <span class="cnt">{view.cards.length}</span>
    {#if canEdit}
      <button
        type="button"
        class="x"
        title={editable ? 'Add work item' : REFUSALS.offline}
        aria-label="Add work item"
        disabled={!editable}
        onclick={() => onadd(id)}><Icon name="plus" /></button
      >
    {/if}
  </h3>
  {#if view.cards.length === 0 && view.hidden === 0}<p class="note">No work items.</p>{/if}
  <ul class="plain rows">
    {#each drawn as task (task.id)}
      {@const assignee = task.assignee_id === null ? undefined : snap.people[task.assignee_id]}
      <li data-task={task.id} class={[reveal === task.id && 'flash']}>
        <a href={task.number > 0 ? itemHref(refFor(projectKey, task.number)) : undefined}>
          {#if show.type_and_id}
            <KindIcon kind={task.kind} />
            <span class="mono faint ref">{refFor(projectKey, task.number)}</span>
          {/if}
          <span class={['t', 'line', done && 'muted']} dir="auto">{task.title}</span>
          <TaskChips {task} labels={snap.labels} modules={snap.modules} {show} {done} {today} most={2} />
          {#if assignee}<Avatar name={assignee.name} color={assignee.color} off={assignee.deactivated} />{/if}
        </a>
      </li>
    {/each}
  </ul>
  {#if view.hidden > 0}<p class="hid">{hiddenNote(view.hidden, doneWindow)}</p>{/if}
</section>
