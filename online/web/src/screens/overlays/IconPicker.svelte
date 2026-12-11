<script lang="ts">
  import { tick, untrack } from 'svelte'
  import {
    COLUMNS,
    EMOJI_CATEGORIES,
    firstOf,
    PICKER,
    searchEmoji,
    startTab,
    symbolDrawing,
    type PickerTab,
  } from '../../lib/icon-picker'
  import Icon from '../../parts/Icon.svelte'

  interface Props {
    /** The icon picked now, shown selected. */
    icon: string
    /** Every pick, at once: an emoji, a symbol name, or nothing (the trash button). */
    onpick: (icon: string) => void
  }

  let { icon, onpick }: Props = $props()
  const TABS: [PickerTab, string][] = [
    ['emoji', 'Emoji'],
    ['icon', 'Icon'],
  ]
  let tab = $state<PickerTab>(untrack(() => startTab(icon)))
  let query = $state('')
  let grid = $state<HTMLElement>()
  let search = $state<HTMLInputElement>()
  /** The pick the keyboard is on in the grid: the only one Tab stops at. */
  let at = $state(0)

  const emoji = $derived(tab === 'emoji' ? searchEmoji(query) : [])
  /** What the grid shows: each pick, its name, and its emoji or drawing. */
  const picks = $derived(
    tab === 'emoji'
      ? emoji.map((e) => ({ value: e.emoji, name: e.name, drawing: null }))
      : PICKER.map((s) => ({
          value: s,
          name: s.replace(/\.fill$/, '').replaceAll('.', ' '),
          drawing: symbolDrawing(s),
        })),
  )

  // The keyboard starts on the pick that is selected, else on the first (before the grid shows, so
  // what opens the picker can put the keyboard there).
  $effect.pre(() => {
    const selected = picks.findIndex((p) => p.value === icon)
    at = selected < 0 ? 0 : selected
  })

  /** Shows Emoji or Icon. Emoji takes the keys, for its search. */
  async function show(to: PickerTab) {
    tab = to
    query = ''
    await tick()
    if (grid) grid.scrollTop = 0
    if (to === 'emoji') search?.focus()
  }

  /** Typing a search starts the grid from its top. */
  function typed() {
    if (grid) grid.scrollTop = 0
  }

  /** Clears the search and goes to a category's first emoji. */
  async function jump(category: number) {
    query = ''
    await tick()
    const first = firstOf(category)
    const cell = grid?.querySelector<HTMLElement>(`[data-at="${first}"]`)
    if (grid && cell) grid.scrollTop = cell.offsetTop
    at = first
  }

  /** Arrows move along the grid, a row being as many picks as the Mac app's. */
  function key(e: KeyboardEvent) {
    const steps: Record<string, number> = {
      ArrowLeft: -1,
      ArrowRight: 1,
      ArrowUp: -COLUMNS,
      ArrowDown: COLUMNS,
      Home: -at,
      End: picks.length,
    }
    const step = steps[e.key]
    if (step === undefined || picks.length === 0) return
    e.preventDefault()
    const rtl = getComputedStyle(e.currentTarget as Element).direction === 'rtl'
    const by = rtl && (e.key === 'ArrowLeft' || e.key === 'ArrowRight') ? -step : step
    at = Math.min(picks.length - 1, Math.max(0, at + by))
    grid?.querySelector<HTMLElement>(`[data-at="${at}"]`)?.focus()
  }
</script>

<!-- A project's icon, picked as in the Mac app: Emoji or Icon, with a trash button that clears it.
     Emoji has a search field, a scrolling grid and a bar of categories that goes to each; Icon is a
     grid of the Mac app's symbols. -->
<div class="picker">
  <div class="top">
    <div class="seg" role="group" aria-label="Icon kind">
      {#each TABS as [to, title] (to)}
        <button type="button" aria-pressed={tab === to} class={[tab === to && 'on']} onclick={() => show(to)}
          >{title}</button
        >
      {/each}
    </div>
    <button type="button" class="trash" title="No icon" aria-label="No icon" onclick={() => onpick('')}
      ><Icon name="trash" /></button
    >
  </div>
  {#if tab === 'emoji'}
    <label class="find">
      <Icon name="search" />
      <input
        bind:this={search}
        type="search"
        placeholder="Search"
        aria-label="Search emoji"
        autocomplete="off"
        bind:value={query}
        oninput={typed}
      />
    </label>
  {/if}
  <div class="grid" role="group" aria-label={tab === 'emoji' ? 'Emoji' : 'Icons'} bind:this={grid}>
    {#if picks.length === 0}
      <p class="note none">No emoji match.</p>
    {/if}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="cells" onkeydown={key}>
      {#each picks as pick, i (pick.value)}
        <button
          type="button"
          class={['cell', pick.value === icon && 'on']}
          data-at={i}
          tabindex={i === at ? 0 : -1}
          title={pick.name}
          aria-label={pick.name}
          aria-pressed={pick.value === icon}
          onfocus={() => (at = i)}
          onclick={() => onpick(pick.value)}
        >
          {#if pick.drawing === null}{pick.value}{:else}<Icon path={pick.drawing} />{/if}
        </button>
      {/each}
    </div>
  </div>
  {#if tab === 'emoji'}
    <div class="cats" role="group" aria-label="Emoji categories">
      {#each EMOJI_CATEGORIES as category, c (category.id)}
        <button type="button" title={category.name} aria-label={category.name} onclick={() => jump(c)}
          ><Icon path={category.drawing} /></button
        >
      {/each}
    </div>
  {/if}
</div>

<style>
  .picker {
    width: 280px;
    height: 330px;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    color: var(--ink);
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .seg {
    display: flex;
    width: 150px;
    padding: 2px;
    border-radius: 8px;
    background: var(--hover);
  }
  .seg button {
    flex: 1;
    height: 24px;
    border: 0;
    border-radius: 6px;
    background: none;
    font-size: 12px;
    color: var(--mute);
  }
  .seg button.on {
    background: var(--bg);
    color: var(--ink);
    font-weight: 500;
    box-shadow: 0 1px 2px rgb(0 0 0 / 0.12);
  }
  .trash {
    flex: none;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    border: 1px solid var(--line);
    background: none;
    display: grid;
    place-items: center;
    color: var(--mute);
  }
  .trash:hover {
    background: var(--hover);
  }
  .trash :global(svg.i) {
    width: 13px;
    height: 13px;
  }
  .find {
    display: flex;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--line);
    border-radius: 7px;
    padding: 3px 8px;
    color: var(--mute);
  }
  .find :global(svg.i) {
    width: 13px;
    height: 13px;
  }
  .find input {
    flex: 1;
    border: 0;
    background: none;
    outline: none;
    color: var(--ink);
  }
  .grid {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    position: relative;
  }
  .cells {
    display: grid;
    grid-template-columns: repeat(8, 30px);
    gap: 2px;
    justify-content: center;
  }
  .cell {
    width: 30px;
    height: 30px;
    border: 0;
    border-radius: 7px;
    background: none;
    padding: 0;
    display: grid;
    place-items: center;
    font-size: 20px;
    line-height: 1;
  }
  .cell:hover {
    background: color-mix(in srgb, var(--ink) 9%, transparent);
  }
  .cell.on {
    background: color-mix(in srgb, var(--ink) 18%, transparent);
  }
  .none {
    text-align: center;
    padding-top: 16px;
  }
  .cats {
    display: flex;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }
  .cats button {
    flex: 1;
    height: 22px;
    border: 0;
    border-radius: 5px;
    background: none;
    display: grid;
    place-items: center;
    color: var(--mute);
  }
  .cats button:hover {
    background: var(--hover);
  }
  .cats :global(svg.i) {
    width: 14px;
    height: 14px;
  }
</style>
