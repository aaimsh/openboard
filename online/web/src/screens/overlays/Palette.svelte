<script lang="ts">
  import { untrack } from 'svelte'
  import type { ActionContext } from '../../lib/actions'
  import { GROUPS, paletteItems, type PaletteItem } from '../../lib/palette'
  import Icon from '../../parts/Icon.svelte'
  import Keys from '../../parts/Keys.svelte'
  import KindIcon from '../../parts/KindIcon.svelte'
  import ProjectGlyph from '../../parts/ProjectGlyph.svelte'

  interface Props {
    /** Where the page is: what the commands act on. */
    context: ActionContext
    onchoose: (item: PaletteItem) => void
    onclose: () => void
  }

  let { context, onchoose, onclose }: Props = $props()
  const id = $props.id()
  let query = $state('')
  let selected = $state(0)
  let input: HTMLInputElement
  let pressedOutside = false

  const items = $derived(paletteItems(context, query))
  const at = $derived(Math.min(selected, items.length - 1))
  // In groups for showing; each item keeps its number in the list, which the arrows go through.
  const groups = $derived.by(() => {
    const out: { title: string; items: [number, PaletteItem][] }[] = []
    items.forEach((item, n) => {
      const title = GROUPS[item.kind]
      if (out.at(-1)?.title !== title) out.push({ title, items: [] })
      out.at(-1)!.items.push([n, item])
    })
    return out
  })

  function key(item: PaletteItem): string {
    switch (item.kind) {
      case 'command':
        return `command ${item.action.id}`
      case 'project':
        return `project ${item.project.id}`
      case 'task':
        return `task ${item.task.id}`
      case 'module':
        return `module ${item.module.id}`
    }
  }

  $effect(() => input.focus())

  // The chosen row stays in sight.
  $effect(() => {
    const n = at
    void items
    untrack(() => document.getElementById(`${id}-${n}`)?.scrollIntoView({ block: 'nearest' }))
  })

  /** ↑↓ go round the list (the prototype's), Enter opens the chosen row. */
  function keydown(e: KeyboardEvent) {
    if (e.isComposing) return
    const n = items.length
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (n > 0) selected = (at + (e.key === 'ArrowDown' ? 1 : n - 1)) % n
    } else if (e.key === 'Enter') {
      e.preventDefault()
      const item = items[at]
      if (item !== undefined) onchoose(item)
    }
  }

  function escape(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.defaultPrevented) {
      e.preventDefault()
      onclose()
    }
  }
</script>

<svelte:window onkeydown={escape} />

<!-- The prototype's palette: one field, the results in groups, and what the keys do. The page under
     it is inert; a click beside it and Esc close it. -->
<div
  class="scrim"
  role="presentation"
  onpointerdown={(e) => (pressedOutside = e.target === e.currentTarget)}
  onclick={(e) => {
    if (pressedOutside && e.target === e.currentTarget) onclose()
  }}
>
  <div class="pal" role="dialog" aria-modal="true" aria-label="Search">
    <input
      bind:this={input}
      bind:value={query}
      placeholder="Search work items, projects, modules… or type a command"
      aria-label="Search"
      dir="auto"
      autocomplete="off"
      spellcheck="false"
      role="combobox"
      aria-expanded="true"
      aria-controls="{id}-list"
      aria-autocomplete="list"
      aria-activedescendant={at < 0 ? undefined : `${id}-${at}`}
      oninput={() => (selected = 0)}
      onkeydown={keydown}
    />
    <div class="res">
      <div id="{id}-list" role="listbox" aria-label="Results">
        {#each groups as group (group.title)}
          <div role="group" aria-label={group.title}>
            <div class="g" aria-hidden="true">{group.title}</div>
            {#each group.items as [n, item] (key(item))}
              <!-- The keyboard stays in the field (aria-activedescendant); a click chooses. -->
              <div
                class={['o', n === at && 'on', item.kind === 'command' && item.offline && 'off']}
                id="{id}-{n}"
                role="option"
                aria-selected={n === at}
                tabindex="-1"
                onmousedown={(e) => e.preventDefault()}
                onclick={() => onchoose(item)}
                onkeydown={keydown}
              >
                {@render row(item)}
              </div>
            {/each}
          </div>
        {/each}
      </div>
      {#if items.length === 0}<div class="empty">Nothing you can see matches.</div>{/if}
    </div>
    <div class="foot">
      ↑↓ to choose · Enter to open · Esc to close · Arabic search ignores tashkeel and alef forms, and ١٢ finds 12
    </div>
  </div>
</div>

{#snippet row(item: PaletteItem)}
  {#if item.kind === 'command'}
    <Icon name="list" />
    <span class="t">{item.text}</span>
    {#if item.offline}<span class="faint">Offline</span>{/if}
    <Keys keys={item.action.keys[0]!} />
  {:else if item.kind === 'project'}
    <ProjectGlyph project={item.project} size={16} />
    <span class="t line" dir="auto">{item.project.name}</span>
  {:else if item.kind === 'task'}
    <KindIcon kind={item.task.kind} />
    <span class="mono faint">{item.ref}</span>
    <span class="t line" dir="auto">{item.task.title}</span>
  {:else}
    <Icon name="folder" />
    <span class="t line" dir="auto">{item.module.name}</span>
    <span class="faint" dir="auto">{item.project.name}</span>
  {/if}
{/snippet}
