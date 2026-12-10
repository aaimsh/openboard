<script lang="ts">
  import { untrack } from 'svelte'
  import type { ActionContext } from '../../lib/actions'
  import {
    GROUPS,
    messageItems,
    messageQuery,
    paletteItems,
    SEARCH_PAUSE,
    type PaletteItem,
  } from '../../lib/palette'
  import { shellContext } from '../../lib/shell-context'
  import type { SearchAnswer } from '../../lib/state/calls'
  import { dmOther } from '../../lib/state/chat'
  import type { MessageRecord } from '../../lib/types/MessageRecord'
  import Avatar from '../../parts/Avatar.svelte'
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
  const { call } = shellContext()
  let query = $state('')
  let selected = $state(0)
  let input: HTMLInputElement
  let pressedOutside = false

  // Messages are the server's to find: asked for once typing pauses, and shown while what was asked
  // for is what is typed. Offline, none are asked for, and the list says so.
  const asked = $derived(messageQuery(query))
  const live = $derived(context.live)
  let found = $state.raw<{ q: string; messages: readonly MessageRecord[] | 'asking' | 'failed' } | null>(null)
  $effect(() => {
    const q = asked
    if (q === null || !live) {
      found = null
      return
    }
    found = { q, messages: 'asking' }
    const wait = setTimeout(() => {
      call<SearchAnswer>({ type: 'Search', q }).then(
        (answer) => {
          if (found?.q === q) found = { q, messages: answer.messages }
        },
        () => {
          if (found?.q === q) found = { q, messages: 'failed' }
        },
      )
    }, SEARCH_PAUSE)
    return () => clearTimeout(wait)
  })
  const messages = $derived(found === null || typeof found.messages === 'string' ? [] : found.messages)

  const items = $derived([...paletteItems(context, query), ...messageItems(context.snap, messages)])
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
      case 'channel':
        return `channel ${item.channel.id}`
      case 'person':
        return `person ${item.person.id}`
      case 'page':
        return `page ${item.page.id}`
      case 'message':
        return `message ${item.message.id}`
    }
  }

  /** A row that waits for the connection: a command that changes something, or someone with no
   * direct message yet. */
  const waits = (item: PaletteItem) => (item.kind === 'command' || item.kind === 'person') && item.offline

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
      placeholder="Search work items, projects, channels, people, pages, messages… or type a command"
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
                class={['o', n === at && 'on', waits(item) && 'off']}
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
      {#if items.length === 0}
        <div class="empty">{found?.messages === 'asking' ? 'Searching…' : 'Nothing you can see matches.'}</div>
      {/if}
      {#if asked !== null && !live}
        <p class="said">Messages can be searched once the connection is back.</p>
      {:else if found?.messages === 'failed'}
        <p class="said">Couldn't search messages.</p>
      {/if}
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
  {:else if item.kind === 'module'}
    <Icon name="folder" />
    <span class="t line" dir="auto">{item.module.name}</span>
    <span class="faint" dir="auto">{item.project.name}</span>
  {:else if item.kind === 'channel'}
    {@const other = item.channel.kind === 'dm' ? dmOther(context.snap, item.channel.id) : undefined}
    {#if other !== undefined}
      <Avatar name={other.name} color={other.color} off={other.deactivated} beside />
    {:else}
      <Icon name={item.channel.kind === 'private' ? 'lock' : 'hash'} />
    {/if}
    <span class="t line" dir="auto">{item.title}</span>
  {:else if item.kind === 'person'}
    <Avatar name={item.person.name} color={item.person.color} beside />
    <span class="t line" dir="auto">{item.person.name}</span>
    {#if item.offline}<span class="faint">Offline</span>{/if}
  {:else if item.kind === 'page'}
    <Icon name="doc" />
    <span class="t line" dir="auto">{item.page.title}</span>
    {#if item.page.archived_at !== null}<span class="faint">archived</span>{/if}
  {:else}
    <!-- Each part in its own direction, so an Arabic name doesn't turn the line around. -->
    <Icon name="msg" />
    <span class="t line"><bdi>{item.place}</bdi> · <bdi>{item.who}</bdi>: <bdi>{item.text}</bdi></span>
  {/if}
{/snippet}

<style>
  .said {
    margin: 0;
    padding: 6px 10px;
    font-size: 12px;
    color: var(--mute);
  }
</style>
