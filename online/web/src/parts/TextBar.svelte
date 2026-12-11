<script lang="ts">
  // The bar over chosen text in a page's editor (W7), as Notion's: Bold, Italic, Strikethrough and
  // Code, each pressed while all the chosen text has it, and Link, which opens a field for the
  // address (Cmd-K does too). Its buttons don't take the keyboard from the editor, so the text stays
  // chosen, and their keys work there. In the field, Return links the text (to `https://` and what was
  // typed, when it has no scheme; nothing typed unlinks it), and Escape goes back to the text.
  import { tick, untrack } from 'svelte'
  import { ariaShortcuts, IS_MAC, shortcutText } from '../lib/keys'
  import type { At } from '../lib/mention-picker'
  import type { Chosen, MarkName } from '../lib/page-commands'
  import { linkAddress } from '../lib/page-menus'
  import Icon from './Icon.svelte'

  interface Props {
    /** The chosen text's marks and link. */
    marks: Chosen
    /** Where it goes, over the text or under it (as `placeOver` places it). */
    at: At
    /** The field for the link's address shows. */
    linking: boolean
    /** Its size, for its place. */
    width?: number
    height?: number
    ontoggle: (name: MarkName) => void
    /** Link was pressed: the field. */
    onlinking: () => void
    /** The text linked to `href`, or unlinked (null). */
    onlink: (href: string | null) => void
    /** The field closed without a link; with `back`, the keyboard goes back to the text. */
    oncancel: (back: boolean) => void
  }

  let {
    marks,
    at,
    linking,
    width = $bindable(0),
    height = $bindable(0),
    ontoggle,
    onlinking,
    onlink,
    oncancel,
  }: Props = $props()
  const id = $props.id()

  const MARKS: readonly { name: MarkName; label: string; keys: string; text: string }[] = [
    { name: 'strong', label: 'Bold', keys: 'mod+b', text: 'B' },
    { name: 'em', label: 'Italic', keys: 'mod+i', text: 'I' },
    { name: 'strike', label: 'Strikethrough', keys: 'shift+mod+s', text: 'S' },
    { name: 'code', label: 'Code', keys: 'mod+e', text: '</>' },
  ]
  const said = (keys: string) => shortcutText(keys, IS_MAC).join(' ')

  // The field opens with the address the text links to, chosen to type over.
  let field = $state<HTMLInputElement | null>(null)
  let typed = $state('')
  let wrong = $state(false)
  $effect(() => {
    const input = field
    if (input === null) return
    untrack(() => {
      typed = marks.link ?? ''
      wrong = false
    })
    void tick().then(() => {
      input.focus()
      input.select()
    })
  })

  function submit(e: SubmitEvent) {
    e.preventDefault()
    const href = linkAddress(typed)
    if (href === null) wrong = true
    else onlink(href === '' ? null : href)
  }
</script>

<div
  class="textbar"
  role="toolbar"
  aria-label="Format"
  style:left="{at.x}px"
  style:top={at.up ? undefined : `${at.y}px`}
  style:bottom={at.up ? `calc(100% - ${at.y}px)` : undefined}
  bind:offsetWidth={width}
  bind:offsetHeight={height}
  onfocusout={(e) => {
    const to = e.relatedTarget
    if (linking && !(to instanceof Node && e.currentTarget.contains(to))) oncancel(false)
  }}
>
  {#if linking}
    <div class="linking">
      <form class="link" onsubmit={submit}>
        <input
          bind:this={field}
          bind:value={typed}
          type="text"
          inputmode="url"
          dir="ltr"
          spellcheck="false"
          autocomplete="off"
          aria-label="Link address"
          placeholder="Paste or type a link"
          aria-invalid={wrong}
          aria-describedby={wrong ? `${id}-wrong` : undefined}
          oninput={() => (wrong = false)}
          onkeydown={(e) => {
            if (e.key !== 'Escape') return
            e.preventDefault()
            oncancel(true)
          }}
        />
        {#if marks.link !== null}
          <button type="button" class="b" title="Remove link" aria-label="Remove link" onclick={() => onlink(null)}
            ><Icon name="x" /></button
          >
        {/if}
      </form>
      {#if wrong}<p class="wrong" id="{id}-wrong" role="alert">Type a web or email address</p>{/if}
    </div>
  {:else}
    {#each MARKS as mark (mark.name)}
      <button
        type="button"
        class={['b', mark.name]}
        tabindex="-1"
        aria-label={mark.label}
        aria-pressed={marks[mark.name]}
        title="{mark.label} ({said(mark.keys)})"
        aria-keyshortcuts={ariaShortcuts([mark.keys], IS_MAC)}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => ontoggle(mark.name)}>{mark.text}</button
      >
    {/each}
    <button
      type="button"
      class="b"
      tabindex="-1"
      aria-label="Link"
      aria-pressed={marks.link !== null}
      title="Link ({said('mod+k')})"
      aria-keyshortcuts={ariaShortcuts(['mod+k'], IS_MAC)}
      onmousedown={(e) => e.preventDefault()}
      onclick={onlinking}><Icon name="link" /></button
    >
  {/if}
</div>

<style>
  /* The demo's: dark, over the text. As wide as what is on it wherever it goes, so that its place,
     worked out from its size, doesn't change its size (by the page's edge it would wrap, taller). */
  .textbar {
    position: absolute;
    z-index: 40;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px;
    width: max-content;
    max-width: calc(100% - 16px);
    padding: 3px;
    border-radius: 8px;
    background: var(--ink);
    color: var(--bg);
    box-shadow: var(--shadow);
  }
  .b {
    min-width: 30px;
    height: 28px;
    border: 0;
    border-radius: 5px;
    background: none;
    color: inherit;
    font-size: 13px;
    font-weight: 700;
    display: grid;
    place-items: center;
    padding: 0 6px;
  }
  .b:hover,
  .b[aria-pressed='true'] {
    background: rgb(255 255 255 / 0.18);
  }
  .em {
    font-style: italic;
    font-family: Georgia, serif;
  }
  .strike {
    text-decoration: line-through;
  }
  .code {
    font: 600 12px 'IBM Plex Mono', monospace;
  }
  .b :global(svg.i) {
    width: 16px;
    height: 16px;
  }
  .link {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .link input {
    width: 260px;
    max-width: 60vw;
    height: 28px;
    border: 0;
    border-radius: 5px;
    padding: 0 8px;
    background: rgb(255 255 255 / 0.12);
    color: inherit;
    font: inherit;
    font-size: 13px;
    outline: none;
  }
  .link input::placeholder {
    color: inherit;
    opacity: 0.6;
  }
  .link input[aria-invalid='true'] {
    box-shadow: inset 0 0 0 1px var(--red);
  }
  /* Under the field, as wide as it: what it says doesn't widen the bar. */
  .wrong {
    contain: inline-size;
    margin: 2px 6px 3px;
    font-size: 12px;
  }
</style>
