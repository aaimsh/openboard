<script lang="ts">
  // What `/` offers in a page's editor (W7), as Notion's block menu, by the caret: the kinds of block
  // the words typed after it find (`page-menus.ts`), each with what stands for it, its name and the
  // Markdown that makes it too. The editor keeps the keyboard and names the chosen option
  // (aria-activedescendant, ids `<id>-<n>`), which stays in sight; a click picks without taking the
  // keyboard from it.
  import type { At } from '../lib/mention-picker'
  import type { Slash } from '../lib/page-menus'

  interface Props {
    slash: Slash
    /** The list's id, which the editor names in aria-controls. */
    id: string
    /** By the caret (as `placeBy` places it). */
    at: At | null
    onpick: (index: number) => void
  }

  let { slash, id, at, onpick }: Props = $props()
  let list = $state<HTMLElement | null>(null)

  // The chosen kind scrolls into the list's sight, not the page's.
  $effect(() => {
    const option = list?.children[slash.selected]
    if (list === null || !(option instanceof HTMLElement)) return
    const top = option.offsetTop
    const bottom = top + option.offsetHeight
    if (top < list.scrollTop) list.scrollTop = top
    else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight
  })
</script>

<div
  bind:this={list}
  class="kinds"
  style:left={at === null ? undefined : `${at.x}px`}
  style:top={at === null || at.up ? undefined : `${at.y}px`}
  style:bottom={at === null || !at.up ? undefined : `calc(100% - ${at.y}px)`}
  {id}
  role="listbox"
  aria-label="Blocks"
>
  {#each slash.items as kind, n (kind.id)}
    <div
      class={['o', n === slash.selected && 'on']}
      id="{id}-{n}"
      role="option"
      aria-selected={n === slash.selected}
      tabindex="-1"
      onmousedown={(e) => e.preventDefault()}
      onclick={() => onpick(n)}
      onkeydown={() => {}}
    >
      <span class="glyph" aria-hidden="true">{kind.glyph}</span>
      <span class="t">{kind.label}</span>
      {#if kind.hint !== ''}<span class="hint" aria-hidden="true">{kind.hint}</span>{/if}
    </div>
  {/each}
</div>

<style>
  /* As what `@` offers by the caret (Suggestions), with the demo's rows. */
  .kinds {
    position: absolute;
    z-index: 40;
    width: min(300px, calc(100% - 16px));
    max-height: 320px;
    overflow: auto;
    background: var(--bg);
    box-shadow: var(--shadow);
    border-radius: 8px;
    padding: 4px;
  }
  .o {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 4px 8px;
    border-radius: 6px;
    cursor: pointer;
  }
  .o:hover,
  .o.on {
    background: var(--sel);
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--panel);
    color: var(--mute);
    font-size: 12px;
    font-weight: 600;
  }
  .t {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    font: 12px 'IBM Plex Mono', monospace;
    color: var(--faint);
  }
</style>
