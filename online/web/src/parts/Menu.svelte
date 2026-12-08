<script lang="ts">
  import { tick, type Snippet } from 'svelte'
  import { menu, type ActionContext, type ActionId, type MenuEntry, type MenuName } from '../lib/actions'
  import { REFUSALS } from '../lib/state/store'
  import Keys from './Keys.svelte'

  interface Props {
    /** Where the page is. Null while it loads: the button does nothing yet. */
    context: ActionContext | null
    /** The menus it holds, from the table of actions. */
    menus: readonly MenuName[]
    /** What the button shows. */
    children: Snippet
    /** The button's name, when what it shows doesn't say. */
    label?: string
    /** The button's class. */
    look?: string
    title?: string
    /** The menu opens under the button, along its start edge or ending at its end edge. */
    align?: 'start' | 'end'
    onrun: (id: ActionId) => void
  }

  let { context, menus, children, label, look, title, align = 'start', onrun }: Props = $props()
  const id = $props.id()
  let button: HTMLButtonElement
  let list = $state<HTMLElement>()
  let open = $state(false)
  let place = $state({ top: 0, inset: 0 })
  // Made when it opens, and kept up to date while it is: a Mac's menu bar, as the page is now.
  const groups = $derived(open && context !== null ? menu(context, menus) : [])

  function items(): HTMLElement[] {
    return [...(list?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])]
  }

  async function show(focus: 'first' | 'last') {
    const r = button.getBoundingClientRect()
    place = { top: r.bottom + 4, inset: align === 'start' ? r.left : innerWidth - r.right }
    open = true
    await tick()
    const all = items()
    ;(focus === 'first' ? all[0] : all.at(-1))?.focus()
  }

  function hide(back: boolean) {
    open = false
    if (back) button.focus()
  }

  // A press or a click anywhere else closes it, and so does the window changing size.
  $effect(() => {
    if (!open) return
    const down = (e: PointerEvent) => {
      const at = e.target as Node
      if (!list?.contains(at) && !button.contains(at)) hide(false)
    }
    const resize = () => hide(false)
    document.addEventListener('pointerdown', down, true)
    addEventListener('resize', resize)
    return () => {
      document.removeEventListener('pointerdown', down, true)
      removeEventListener('resize', resize)
    }
  })

  /** The WAI-ARIA menu's keys: arrows go round, Home and End, Esc gives the keyboard back to the
   * button (and closes nothing else), Tab goes on to what comes next. */
  function keydown(e: KeyboardEvent) {
    const all = items()
    const at = all.indexOf(document.activeElement as HTMLElement)
    let to: number
    switch (e.key) {
      case 'ArrowDown':
        to = at < 0 ? 0 : (at + 1) % all.length
        break
      case 'ArrowUp':
        to = at <= 0 ? all.length - 1 : at - 1
        break
      case 'Home':
        to = 0
        break
      case 'End':
        to = all.length - 1
        break
      case 'Escape':
        e.preventDefault()
        hide(true)
        return
      case 'Tab':
        hide(false)
        return
      default:
        return
    }
    e.preventDefault()
    all[to]?.focus()
  }

  function choose(entry: MenuEntry) {
    if (entry.state !== 'ready') return
    // The keyboard goes back to the button first: what the action opens gives it back there.
    hide(true)
    onrun(entry.action.id)
  }
</script>

<button
  bind:this={button}
  type="button"
  class={look}
  id="{id}-button"
  aria-haspopup="menu"
  aria-expanded={open}
  aria-controls={open ? `${id}-menu` : undefined}
  aria-label={label}
  {title}
  disabled={context === null}
  onclick={() => (open ? hide(false) : show('first'))}
  onkeydown={(e) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
    e.preventDefault()
    void show(e.key === 'ArrowDown' ? 'first' : 'last')
  }}>{@render children()}</button
>
{#if open}
  <div
    bind:this={list}
    class="menu"
    id="{id}-menu"
    role="menu"
    tabindex="-1"
    aria-labelledby="{id}-button"
    style:top="{place.top}px"
    style:max-height="calc(100vh - {place.top + 8}px)"
    style:left={align === 'start' ? `${place.inset}px` : undefined}
    style:right={align === 'end' ? `${place.inset}px` : undefined}
    onkeydown={keydown}
    onfocusout={(e) => {
      const to = e.relatedTarget
      if (!(to instanceof Node) || (!list?.contains(to) && to !== button)) open = false
    }}
  >
    {#each groups as group, n (group.menu)}
      {#if n > 0}<div class="sepr" role="separator"></div>{/if}
      <div role="group" aria-label={group.menu}>
        {#if groups.length > 1}<div class="g" aria-hidden="true">{group.menu}</div>{/if}
        {#each group.items as entry (entry.action.id)}
          <button
            type="button"
            role="menuitem"
            tabindex="-1"
            aria-disabled={entry.state === 'ready' ? undefined : 'true'}
            title={entry.state === 'offline' ? REFUSALS.offline : undefined}
            onclick={() => choose(entry)}
            ><span class="t">{entry.text}</span><Keys keys={entry.action.keys[0]!} /></button
          >
        {/each}
      </div>
    {/each}
  </div>
{/if}
