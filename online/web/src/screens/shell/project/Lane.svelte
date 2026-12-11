<script lang="ts">
  import { untrack } from 'svelte'
  import { drawnCards, FIRST_BATCH, laneItems, nextLimit, showsStatus } from '../../../lib/board'
  import type { CardDrag } from '../../../lib/drag.svelte'
  import { ListGlide } from '../../../lib/motion'
  import { hiddenNote, type CardFields } from '../../../lib/settings'
  import { STATUS_TITLES } from '../../../lib/state/model'
  import { refFor, type DoneWindow, type LaneView } from '../../../lib/state/query'
  import type { Snapshot } from '../../../lib/types/Snapshot'
  import { itemHref } from '../../../lib/view'
  import CardFace from '../../../parts/CardFace.svelte'
  import Icon from '../../../parts/Icon.svelte'

  interface Props {
    view: LaneView
    snap: Snapshot
    projectKey: string
    today: string
    /** What Settings show on cards. */
    show: CardFields
    /** How much of a Done lane's finished work shows. */
    doneWindow: DoneWindow
    /** The person can edit the project... */
    canEdit: boolean
    /** ...and the page is live, so they can now. */
    editable: boolean
    drag: CardDrag
    /** A card just made here, which shows where it went. */
    reveal: string | null
    onadd: (lane: string) => void
  }

  let { view, snap, projectKey, today, show, doneWindow, canEdit, editable, drag, reveal, onadd }: Props = $props()
  const id = $derived(view.lane.id)
  const done = $derived(view.lane.status === 'done')
  // Each lane follows only its own part of a drag, so a moving slot redraws one lane.
  const away = $derived(drag.dragged !== null && view.cards.some((c) => c.id === drag.dragged) ? drag.dragged : null)
  const slot = $derived(drag.slot?.lane === id ? drag.slot.index : null)
  const items = $derived(laneItems(view.cards, away, slot))

  // A long lane draws a batch of cards and a batch more each frame (board.ts), so a board of
  // hundreds shows at once and fills in over the next frames. Each batch is drawn just after a
  // frame shows, so it has the time until the next one.
  let limit = $state(FIRST_BATCH)
  const drawn = $derived(drawnCards(items, limit))
  $effect(() => {
    const next = nextLimit(items.length, limit)
    if (items.length <= limit) {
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

  // Cards a change moves slide to their new places: where those in sight show is noted before the
  // list changes, and they slide once it has. Drawing more of a long lane moves no card, so it
  // measures nothing.
  let list = $state<HTMLOListElement | null>(null)
  const glide = new ListGlide()
  $effect.pre(() => {
    void items
    untrack(() => list !== null && glide.measure(list))
  })
  $effect(() => {
    void items
    untrack(() => list !== null && glide.play(list))
  })
</script>

<section class="lane" data-lane={id} aria-labelledby="lane-{id}">
  <h3>
    <span id="lane-{id}" dir="auto">{view.lane.name}</span>
    {#if showsStatus(view.lane)}<span class="st">{STATUS_TITLES[view.lane.status]}</span>{/if}
    <span class="cnt">{view.total}</span>
  </h3>
  <ol class="cards" bind:this={list}>
    {#each drawn as item (item.key)}
      <li
        class={[
          item.task === null ? 'slot' : 'card',
          item.away && 'away',
          item.task !== null && drag.landing === item.key && 'landing',
          item.task !== null && reveal === item.key && 'flash',
        ]}
        data-task={item.task?.id}
        data-drag={editable && item.task !== null ? '' : undefined}
        aria-hidden={item.task === null ? 'true' : undefined}
        style:height={item.task === null ? `${drag.height}px` : undefined}
        onpointerdown={editable && item.task !== null ? (e) => drag.down(e, item.task!, id) : undefined}
      >
        {#if item.task !== null}
          <CardFace
            task={item.task}
            people={snap.people}
            labels={snap.labels}
            modules={snap.modules}
            {projectKey}
            {show}
            {done}
            {today}
            href={item.task.number > 0 ? itemHref(refFor(projectKey, item.task.number)) : undefined}
          />
        {/if}
      </li>
    {/each}
  </ol>
  {#if view.hidden > 0}<p class="hid">{hiddenNote(view.hidden, doneWindow)}</p>{/if}
  {#if canEdit}
    <button type="button" class="addc" disabled={!editable} onclick={() => onadd(id)}
      ><Icon name="plus" /> Add work item</button
    >
  {/if}
</section>
