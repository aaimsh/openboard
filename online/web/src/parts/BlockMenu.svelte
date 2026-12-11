<script lang="ts">
  // A block's menu in a page's editor (W7), as Notion's: by the grip beside the block (or the caret,
  // with Cmd-/), the kinds the block can be turned into, the one it is checked, then Duplicate,
  // Move up, Move down and Delete, with their keys in the editor. A table's has its rows and
  // columns instead of kinds: added beside the cell it is for, or that cell's row or column
  // deleted, a column by the side it goes on as the table runs. Under the grip (a table's under the
  // cell it is for, which stays in sight), or over it where there is no room below; along the side
  // the block reads from. The WAI-ARIA menu's keys: arrows go round, Home and End; Escape closes it
  // and gives the keyboard back to the editor, Tab closes it. A press elsewhere, scrolling and the
  // window changing size close it too.
  import { onMount } from 'svelte'
  import type { BlockAction, BlockInfo, Box } from '../lib/page-editor'
  import { TURN_INTO, type KindId } from '../lib/page-menus'
  import Keys from './Keys.svelte'

  interface Props {
    /** The block, as the editor tells it. */
    info: BlockInfo
    /** The grip (or the caret) it opens by, as the page measures it. */
    at: Box
    onpick: (what: KindId | BlockAction) => void
    /** It closed without a pick; with `back`, the keyboard goes back to the editor. */
    onclose: (back: boolean) => void
  }

  let { info, at, onpick, onclose }: Props = $props()
  const id = $props.id()
  let list = $state<HTMLElement | null>(null)

  const ACTIONS: readonly { what: BlockAction; label: string; keys?: string }[] = [
    { what: 'duplicate', label: 'Duplicate', keys: 'mod+d' },
    { what: 'up', label: 'Move up', keys: 'shift+mod+up' },
    { what: 'down', label: 'Move down', keys: 'shift+mod+down' },
    { what: 'delete', label: 'Delete' },
  ]
  const can = (what: BlockAction) => (what === 'up' ? !info.first : what === 'down' ? !info.last : true)

  /** A table's rows and columns, by the cell its menu is for. */
  const tableItems = $derived.by(() => {
    const table = info.table
    if (table === null) return []
    const items: { what: BlockAction; label: string; keys?: string; can: boolean }[] = [
      { what: 'row-above', label: 'Add row above', can: true },
      { what: 'row-below', label: 'Add row below', keys: 'mod+enter', can: true },
      { what: info.rtl ? 'column-after' : 'column-before', label: 'Add column left', can: true },
      { what: info.rtl ? 'column-before' : 'column-after', label: 'Add column right', can: true },
      { what: 'delete-row', label: 'Delete row', can: table.rows > 1 },
      { what: 'delete-column', label: 'Delete column', can: table.columns > 1 },
    ]
    return items
  })

  // Under the grip, unless there is more room over it and too little under it for most of it.
  const below = $derived(innerHeight - at.bottom >= 280 || innerHeight - at.bottom >= at.top)
  const room = $derived(Math.max(120, below ? innerHeight - at.bottom - 12 : at.top - 12))

  function items(): HTMLElement[] {
    return [...(list?.querySelectorAll<HTMLElement>('[role^="menuitem"]') ?? [])]
  }

  // The keyboard to its first item as it opens.
  onMount(() => items()[0]?.focus())

  // A press anywhere else, a scroll outside it and the window changing size close it.
  $effect(() => {
    const down = (e: PointerEvent) => {
      if (!(e.target instanceof Node) || list?.contains(e.target) !== true) onclose(false)
    }
    const scroll = (e: Event) => {
      if (!(e.target instanceof Node) || list?.contains(e.target) !== true) onclose(false)
    }
    const resize = () => onclose(false)
    document.addEventListener('pointerdown', down, true)
    document.addEventListener('scroll', scroll, true)
    addEventListener('resize', resize)
    return () => {
      document.removeEventListener('pointerdown', down, true)
      document.removeEventListener('scroll', scroll, true)
      removeEventListener('resize', resize)
    }
  })

  function keydown(e: KeyboardEvent) {
    const all = items()
    const now = all.indexOf(document.activeElement as HTMLElement)
    let to: number
    switch (e.key) {
      case 'ArrowDown':
        to = now < 0 ? 0 : (now + 1) % all.length
        break
      case 'ArrowUp':
        to = now <= 0 ? all.length - 1 : now - 1
        break
      case 'Home':
        to = 0
        break
      case 'End':
        to = all.length - 1
        break
      case 'Escape':
        e.preventDefault()
        onclose(true)
        return
      case 'Tab':
        onclose(false)
        return
      default:
        return
    }
    e.preventDefault()
    all[to]?.focus()
  }
</script>

<div
  bind:this={list}
  class="menu block-menu"
  id="{id}-menu"
  role="menu"
  tabindex="-1"
  aria-label="Block"
  style:top={below ? `${at.bottom + 4}px` : undefined}
  style:bottom={below ? undefined : `${innerHeight - at.top + 4}px`}
  style:left={info.rtl ? undefined : `${Math.max(8, at.left)}px`}
  style:right={info.rtl ? `${Math.max(8, innerWidth - at.right)}px` : undefined}
  style:max-height="{room}px"
  onkeydown={keydown}
  onfocusout={(e) => {
    const to = e.relatedTarget
    if (to instanceof Node && list?.contains(to) !== true) onclose(false)
  }}
>
  {#if info.table !== null}
    <div role="group" aria-label="Table">
      <div class="g" aria-hidden="true">Table</div>
      {#each tableItems as item (item.label)}
        <button
          type="button"
          role="menuitem"
          tabindex="-1"
          aria-disabled={item.can ? undefined : 'true'}
          onclick={() => item.can && onpick(item.what)}
          ><span class="t">{item.label}</span>{#if item.keys !== undefined}<Keys keys={item.keys} />{/if}</button
        >
      {/each}
    </div>
  {:else}
    <div role="group" aria-label="Turn into">
      <div class="g" aria-hidden="true">Turn into</div>
      {#each TURN_INTO as kind (kind.id)}
        <button
          type="button"
          role="menuitemradio"
          tabindex="-1"
          aria-checked={info.kind === kind.id}
          aria-disabled={info.turnable ? undefined : 'true'}
          onclick={() => info.turnable && onpick(kind.id)}
          ><span class="glyph" aria-hidden="true">{kind.glyph}</span><span class="t">{kind.label}</span
          >{#if info.kind === kind.id}<span class="on" aria-hidden="true">✓</span>{/if}</button
        >
      {/each}
    </div>
  {/if}
  <div class="sepr" role="separator"></div>
  <div role="group" aria-label="Block">
    {#each ACTIONS as action (action.what)}
      <button
        type="button"
        role="menuitem"
        tabindex="-1"
        aria-disabled={can(action.what) ? undefined : 'true'}
        onclick={() => can(action.what) && onpick(action.what)}
        ><span class="t">{action.what === 'delete' && info.table !== null ? 'Delete table' : action.label}</span
        >{#if action.keys !== undefined}<Keys keys={action.keys} />{/if}</button
      >
    {/each}
  </div>
</div>

<style>
  /* The app's menus (app.css), with what stands for each kind before its name. */
  .block-menu {
    min-width: 220px;
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    margin-inline-end: -8px;
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--panel);
    color: var(--mute);
    font-size: 10px;
    font-weight: 600;
  }
  .on {
    color: var(--acc-ink);
  }
</style>
