<script lang="ts">
  import { tick } from 'svelte'
  import { prefs } from '../../../lib/prefs.svelte'
  import {
    CARD_FIELD_TITLES,
    CARD_FIELDS,
    DENSITIES,
    DENSITY_TITLES,
    LAYOUT_TITLES,
    LAYOUTS,
    type CardField,
  } from '../../../lib/settings'
  import { DONE_WINDOW_TITLES, DONE_WINDOWS } from '../../../lib/state/query'
  import Choices from '../../../parts/Choices.svelte'
  import Icon from '../../../parts/Icon.svelte'

  const id = $props.id()
  let button: HTMLButtonElement
  let panel = $state<HTMLElement>()
  let open = $state(false)
  let place = $state({ top: 0, right: 0 })
  const s = $derived(prefs.now)

  async function show() {
    const r = button.getBoundingClientRect()
    place = { top: r.bottom + 4, right: innerWidth - r.right }
    open = true
    await tick()
    // The keyboard goes to the layout chosen, the first choice.
    panel?.querySelector<HTMLElement>('input:checked')?.focus()
  }

  function hide(back: boolean) {
    open = false
    if (back) button.focus()
  }

  // A press anywhere else closes it, and so does the window changing size.
  $effect(() => {
    if (!open) return
    const down = (e: PointerEvent) => {
      const at = e.target as Node
      if (!panel?.contains(at) && !button.contains(at)) hide(false)
    }
    const resize = () => hide(false)
    document.addEventListener('pointerdown', down, true)
    addEventListener('resize', resize)
    return () => {
      document.removeEventListener('pointerdown', down, true)
      removeEventListener('resize', resize)
    }
  })

  function card(field: CardField, on: boolean) {
    prefs.set({ card: { ...s.card, [field]: on } })
  }
</script>

<!-- The board's Display menu (the Mac app's): the layout, what cards show, the backlog column,
     density, and how much of a Done lane shows. The same settings as Settings' Board group, for
     every board in this browser. -->
<button
  bind:this={button}
  type="button"
  class={['btn', 'disp', open && 'on']}
  aria-expanded={open}
  aria-controls={open ? `${id}-panel` : undefined}
  onclick={() => (open ? hide(false) : void show())}>Display <Icon name="chev" /></button
>
{#if open}
  <div
    bind:this={panel}
    id="{id}-panel"
    class="pop display"
    role="dialog"
    aria-label="Display"
    tabindex="-1"
    style:top="{place.top}px"
    style:right="{place.right}px"
    style:max-height="calc(100vh - {place.top + 8}px)"
    onkeydown={(e) => {
      if (e.key !== 'Escape') return
      e.preventDefault()
      hide(true)
    }}
    onfocusout={(e) => {
      const to = e.relatedTarget
      if (to instanceof Node && !panel?.contains(to) && to !== button) open = false
    }}
  >
    <div class="part">
      <span class="note" id="{id}-layout">Layout</span>
      <Choices
        name="{id}-layout"
        labelledby="{id}-layout"
        options={LAYOUTS}
        titles={LAYOUT_TITLES}
        value={s.layout}
        onchange={(layout) => prefs.set({ layout })}
      />
    </div>
    <div class="part">
      <span class="note" id="{id}-card">Show on cards</span>
      <div class="checks col" role="group" aria-labelledby="{id}-card">
        {#each CARD_FIELDS as field (field)}
          <label
            ><input type="checkbox" checked={s.card[field]} onchange={(e) => card(field, e.currentTarget.checked)} />
            {CARD_FIELD_TITLES[field]}</label
          >
        {/each}
      </div>
    </div>
    <label class="check"
      ><input
        type="checkbox"
        checked={s.backlog_column}
        onchange={(e) => prefs.set({ backlog_column: e.currentTarget.checked })}
      /> Backlog column</label
    >
    <div class="part">
      <span class="note" id="{id}-density">Density</span>
      <Choices
        name="{id}-density"
        labelledby="{id}-density"
        options={DENSITIES}
        titles={DENSITY_TITLES}
        value={s.density}
        onchange={(density) => prefs.set({ density })}
      />
    </div>
    <div class="part">
      <span class="note" id="{id}-done">Done lanes show</span>
      <Choices
        name="{id}-done"
        labelledby="{id}-done"
        options={DONE_WINDOWS}
        titles={DONE_WINDOW_TITLES}
        value={s.done_window}
        onchange={(done_window) => prefs.set({ done_window })}
      />
    </div>
  </div>
{/if}
