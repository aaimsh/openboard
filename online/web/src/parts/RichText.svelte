<script lang="ts">
  // Text written as a page is (W7's editor, as in Notion), where a page isn't: a work item's notes,
  // a comment, a message and its edit. The page's own editor in a box, its code loading the first
  // time one shows (the text shows formatted meanwhile): Markdown made as it is typed, `/` for kinds
  // of block (no tables in a message or comment), `@` for people, work items and pages, the bar over
  // chosen text, a block's menu with Cmd-/ (no handle beside each block: a box has no margin for
  // it), Undo; and files, from the clip button, `/`, pasting or dropping them: each sent to the
  // server and put in where the caret is, an image shown, any other file as a chip that downloads
  // it. A composer (`compose`) sends with Return, except in a list or code, where Return writes
  // another line of it; Cmd-Return sends anywhere, Shift-Return starts a line.
  import { onDestroy, untrack } from 'svelte'
  import type { FilePlace } from '../lib/files'
  import { go } from '../lib/router.svelte'
  import { Uploads } from '../lib/uploads.svelte'
  import { IS_MAC } from '../lib/keys'
  import { Lazy } from '../lib/lazy.svelte'
  import { moved, picked, pickerFor, pickerKey, placeBy, type At, type Picker } from '../lib/mention-picker'
  import { placeOver, slashFor, slashQuery, type KindId, type Slash } from '../lib/page-menus'
  import type { BlockAction, BlockInfo, Box, ChosenText, PageEditor } from '../lib/page-editor'
  import { readerOf } from '../lib/reader'
  import { toasts } from '../lib/toasts'
  import type { PersonRecord } from '../lib/types/PersonRecord'
  import type { Snapshot } from '../lib/types/Snapshot'
  import BlockKinds from './BlockKinds.svelte'
  import BlockMenu from './BlockMenu.svelte'
  import Icon from './Icon.svelte'
  import Suggestions from './Suggestions.svelte'
  import TextBar from './TextBar.svelte'

  interface Props {
    snap: Snapshot
    /** The text to start with, as stored (Markdown). Later changes go through `set`. */
    text: string
    /** The text box's name. */
    label: string
    placeholder: string
    /** Whether it can be typed in now. */
    editable: boolean
    /** Whom `@` offers. */
    people: readonly PersonRecord[]
    /** The project whose work items `@` offers first. */
    project: string | null
    /** Where files put in the text are kept; null: none can be. */
    place: FilePlace | null
    /** Whether `/` offers tables (a work item's notes: yes; a comment or message: no). */
    tables?: boolean
    /** A composer: Return sends (`onsubmit`). */
    compose?: boolean
    /** Takes the keyboard once it is here. */
    autofocus?: boolean
    /** Something shows before the box's end (the composer's Send button), on its last line. */
    children?: import('svelte').Snippet
    /** The person changed the text: all of it, as stored. */
    onchange?: (text: string) => void
    /** Return (a composer), or Cmd-Return: the text, as stored. */
    onsubmit?: (text: string) => void
    /** Escape with no menu open (an edit box closes). */
    oncancel?: () => void
    onfocus?: () => void
    /** The keyboard left the box (not for one of its own menus). */
    onblur?: () => void
  }

  let {
    snap,
    text,
    label,
    placeholder,
    editable,
    people,
    project,
    place,
    tables = false,
    compose = false,
    autofocus = false,
    children,
    onchange,
    onsubmit,
    oncancel,
    onfocus,
    onblur,
  }: Props = $props()

  const id = $props.id()
  const editorCode = new Lazy(() => import('../lib/page-editor'))
  const markdown = new Lazy(() => import('../lib/markdown'))
  const reader = $derived(readerOf(snap))

  let host = $state<HTMLElement | null>(null)
  let frame = $state<HTMLElement | null>(null)
  let fileInput = $state<HTMLInputElement | null>(null)
  let box: PageEditor | null = null
  /** The text as last written or set, for what shows while the editor's code loads. */
  let current = untrack(() => text)
  let ready = $state(false)

  // --- The editor ---

  $effect(() => {
    const parent = host
    const code = editorCode.get()
    if (parent === null || code === null) return
    return untrack(() => {
      const made = code.createEditor(parent, {
        text: current,
        reader,
        label,
        placeholder,
        editable,
        mac: IS_MAC,
        handles: false,
        onchange: typed,
        oncaret: caretMoved,
        onkey: key,
        onfocus: () => {
          onfocus?.()
          queueMicrotask(showBar)
        },
        onblur: () =>
          queueMicrotask(() => {
            // Gone with the box: what it was for may be gone too.
            if (box !== made) return
            picker = null
            slash = null
            showBar()
            // A menu of the box's own (the bar's link field, a block's menu) has the keyboard.
            if (frame !== null && frame.contains(document.activeElement)) return
            onblur?.()
          }),
        onmenu: openMenu,
        onlink: () => {
          showBar()
          if (bar !== null) linking = true
        },
        onfiles: place === null ? undefined : send,
        open: (address) => go(address),
      })
      box = made
      ready = true
      if (autofocus) made.focusEnd()
      return () => {
        made.destroy()
        box = null
        ready = false
        closeAll()
      }
    })
  })

  // Read-only, it says so as a disabled field does.
  $effect(() => {
    const on = editable
    void ready
    untrack(() => {
      box?.setEditable(on)
      box?.attributes({ 'aria-disabled': on ? null : 'true' })
      if (!on) closeAll()
    })
  })

  $effect(() => {
    const [name, empty] = [label, placeholder]
    void ready
    untrack(() => box?.setWords(name, empty))
  })

  $effect(() => {
    const now = reader
    untrack(() => box?.setReader(now))
  })

  /** Shows `next` in place of what is written: not the person's change (a save from elsewhere
   * followed, a message sent and the composer emptied). */
  export function set(next: string) {
    current = next
    closeAll()
    box?.set(next)
  }

  export function focus() {
    box?.focus()
  }

  /** Whether the editor is here (its code loaded). */
  export function loaded(): boolean {
    return box !== null
  }

  function typed(next: string) {
    current = next
    onchange?.(next)
    suggest()
    showBar()
  }

  function caretMoved() {
    if (picker !== null || slash !== null) suggest()
    showBar()
  }

  function closeAll() {
    picker = null
    slash = null
    bar = null
    linking = false
    if (blockMenu !== null) {
      blockMenu = null
      box?.closeMenu(false)
    }
  }

  // --- `@` and `/` ---

  let picker = $state<Picker | null>(null)
  let pickerAt = $state<At | null>(null)
  let slash = $state<Slash | null>(null)
  let slashAt = $state<At | null>(null)
  const listId = `${id}-mentions`
  const kindsId = `${id}-blocks`
  let dismissed: number | null = null

  function suggest() {
    const typing = box?.typing() ?? null
    picker = typing === null ? null : pickerFor(snap, [...people], project, typing.text, typing.text.length)
    const slashed = typing === null || picker !== null || typing.cell ? null : slashQuery(typing.text)
    if (slashed === null) dismissed = null
    slash =
      slashed === null
        ? null
        : slashFor(typing!.text, dismissed === null ? null : dismissed - typing!.start, {
            tables,
            files: place !== null,
          })
    const at = picker === null && slash === null ? null : (box?.caretBox() ?? null)
    const where = (width: number) => {
      if (at === null || frame === null) return null
      const rect = frame.getBoundingClientRect()
      // Above the caret when the box is low in the window (a composer at the page's foot).
      return placeBy(at, rect, width, 8, { top: 0, height: window.innerHeight })
    }
    pickerAt = picker === null ? null : where(380)
    slashAt = slash === null ? null : where(300)
  }

  function key(e: KeyboardEvent): boolean {
    if (picker !== null) {
      const used = pickerKey(e)
      if (used === null) return false
      if (used === 'pick') choose(picker.selected)
      else if (used === 'close') picker = null
      else picker = moved(picker, used === 'down' ? 1 : -1)
      return true
    }
    if (slash !== null) {
      const used = pickerKey(e)
      if (used === null) return false
      if (used === 'pick') pickKind(slash.selected)
      else if (used === 'close') {
        const typing = box?.typing() ?? null
        dismissed = typing === null ? null : typing.start + slash.at
        slash = null
      } else slash = moved(slash, used === 'down' ? 1 : -1)
      return true
    }
    if (e.key === 'Escape' && oncancel !== undefined && !e.isComposing) {
      e.stopPropagation()
      oncancel()
      return true
    }
    if (e.key === 'Enter' && !e.isComposing && !e.altKey && onsubmit !== undefined && box !== null) {
      const mod = IS_MAC ? e.metaKey : e.ctrlKey
      const sends = mod || (compose && !e.shiftKey && !box.inListOrCode())
      if (sends) {
        submit()
        return true
      }
    }
    return false
  }

  /** Sends what is written (a composer), unless nothing is, or a file is still on its way. */
  export function submit() {
    if (box === null || onsubmit === undefined) return
    if (uploads.busy) {
      toasts.show('A file is still on its way. Send once it is in.')
      return
    }
    // Empty, what it is for says what that means (a composer sends nothing, an edit can't be saved).
    onsubmit(box.isEmpty() ? '' : current)
  }

  function choose(index: number) {
    const typing = box?.typing() ?? null
    if (picker === null || box === null || typing === null) return
    const what = picked(snap, picker, index)
    const from = typing.start + picker.at
    picker = null
    if (what === null) return
    box.mention(from, what)
    box.focus()
  }

  function pickKind(index: number) {
    const typing = box?.typing() ?? null
    const kind = slash?.items[index]
    if (slash === null || box === null || typing === null || kind === undefined) return
    const from = typing.start + slash.at
    slash = null
    box.slash(from, kind.id)
    if (kind.id === 'file') fileInput?.click()
    else box.focus()
  }

  // --- A block's menu (Cmd-/) ---

  let blockMenu = $state<{ info: BlockInfo; at: Box } | null>(null)

  function openMenu(pos: number, at: Box) {
    const info = box?.block(pos) ?? null
    if (info === null) {
      box?.closeMenu(false)
      return
    }
    picker = null
    slash = null
    bar = null
    linking = false
    blockMenu = { info, at }
  }

  function menuPicked(what: KindId | BlockAction) {
    blockMenu = null
    box?.act(what)
  }

  function menuClosed(back: boolean) {
    if (blockMenu === null) return
    blockMenu = null
    box?.closeMenu(back)
    showBar()
  }

  // --- The bar over chosen text ---

  let bar = $state<(ChosenText & { frame: DOMRect; sight: DOMRect }) | null>(null)
  let linking = $state(false)
  let barWidth = $state(0)
  let barHeight = $state(0)
  let choosing = false
  const barAt = $derived(
    bar === null ? null : placeOver(bar.box, bar.frame, { width: barWidth, height: barHeight }, bar.sight),
  )

  $effect(() => {
    const parent = host
    if (parent === null) return
    const down = (e: PointerEvent) => {
      if (e.button !== 0) return
      choosing = true
      bar = null
    }
    parent.addEventListener('pointerdown', down)
    return () => parent.removeEventListener('pointerdown', down)
  })

  function showBar() {
    const open = picker !== null || slash !== null || blockMenu !== null || !editable
    const chosen = open || choosing || box === null || (!box.hasFocus() && !linking) ? null : box.chosen()
    if (chosen === null || frame === null) {
      bar = null
      linking = false
      return
    }
    const rect = frame.getBoundingClientRect()
    bar = { ...chosen, frame: rect, sight: new DOMRect(0, 0, window.innerWidth, window.innerHeight) }
  }

  function linked(href: string | null) {
    linking = false
    box?.link(href)
    box?.focus()
  }

  function linkClosed(back: boolean) {
    linking = false
    if (back) box?.focus()
    else showBar()
  }

  // The list that shows, and its chosen option, are the editor's.
  $effect(() => {
    const shown =
      picker !== null ? { id: listId, at: picker.selected } : slash !== null ? { id: kindsId, at: slash.selected } : null
    untrack(() =>
      box?.attributes({
        'aria-controls': shown === null ? null : shown.id,
        'aria-activedescendant': shown === null ? null : `${shown.id}-${shown.at}`,
      }),
    )
  })

  // --- Files ---

  /** Files on their way to the server, with their names, shown under the text. */
  const uploads = new Uploads()
  onDestroy(() => uploads.stop())

  /** Sends each file; once the server has one, it goes in where the caret is then. */
  function send(files: File[]) {
    if (place === null) return
    uploads.send(snap.workspace.id, place, files, (f) => box?.insertFiles([f]))
  }

  function picked_(e: Event & { currentTarget: HTMLInputElement }) {
    const files = [...(e.currentTarget.files ?? [])]
    e.currentTarget.value = ''
    if (files.length > 0) send(files)
    box?.focus()
  }

  // While the editor's code loads, the text shows formatted (or the placeholder).
  const before = $derived.by(() => {
    if (ready) return null
    const m = markdown.get()
    return m === null || current.trim() === '' ? '' : m.renderMarkdown(current, reader)
  })
</script>

<div class={['rt', compose && 'compose', !editable && 'off']} bind:this={frame}>
  {#if !ready}
    <div class="md pm wait" aria-busy="true">
      {#if before}{@html before}{:else}<p class="ph">{placeholder}</p>{/if}
    </div>
  {/if}
  <div class="host" bind:this={host}></div>
  {#if uploads.busy}
    <ul class="ups" aria-live="polite">
      {#each uploads.list as u (u.key)}<li><Icon name="clip" /> <bdi>{u.name}</bdi> <span class="faint">Adding…</span></li>{/each}
    </ul>
  {/if}
  {#if place !== null || children}
    <div class="tools">
      {#if place !== null}
        <button
          type="button"
          class="clip"
          title="Add an image or a file (or paste or drop it)"
          aria-label="Add an image or a file"
          disabled={!editable}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => fileInput?.click()}><Icon name="clip" /></button
        >
        <input type="file" multiple hidden bind:this={fileInput} onchange={picked_} />
      {/if}
      <span class="sp"></span>
      {@render children?.()}
    </div>
  {/if}
  {#if picker !== null}
    <Suggestions {snap} {picker} id={listId} at={pickerAt} onpick={choose} />
  {:else if slash !== null}
    <BlockKinds {slash} id={kindsId} at={slashAt} onpick={pickKind} />
  {/if}
  {#if bar !== null && barAt !== null}
    <TextBar
      marks={bar.marks}
      at={barAt}
      {linking}
      bind:width={barWidth}
      bind:height={barHeight}
      ontoggle={(name) => box?.toggle(name)}
      onlinking={() => (linking = true)}
      onlink={linked}
      oncancel={linkClosed}
    />
  {/if}
  {#if blockMenu !== null}
    <BlockMenu info={blockMenu.info} at={blockMenu.at} onpick={menuPicked} onclose={menuClosed} />
  {/if}
</div>

<svelte:window
  onpointerup={() => {
    if (!choosing) return
    choosing = false
    showBar()
  }}
/>

<style>
  /* A box as the app's fields are, the text in it formatted as a page is. */
  .rt {
    position: relative;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
    padding: 6px 10px 4px;
  }
  .rt:focus-within {
    border-color: var(--acc);
    box-shadow: 0 0 0 3px var(--sel);
  }
  .rt.off {
    background: var(--side);
  }
  .host :global(.pm) {
    min-height: 1.6em;
    max-height: 50vh;
    overflow-y: auto;
  }
  .rt.compose .host :global(.pm) {
    max-height: 40vh;
  }
  /* A box's text is tighter than a page's: its first and last block meet its edges. */
  .host :global(.pm > :first-child),
  .wait > :global(:first-child) {
    margin-top: 0;
  }
  .host :global(.pm > :last-child),
  .wait > :global(:last-child) {
    margin-bottom: 0;
  }
  .wait {
    min-height: 1.6em;
  }
  .ph {
    color: var(--faint);
    margin: 0;
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
  }
  .clip {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--mute);
    padding: 0;
  }
  .clip:hover:not(:disabled) {
    background: var(--hover);
    color: var(--ink);
  }
  .ups {
    list-style: none;
    margin: 4px 0 0;
    padding: 0;
    font-size: 12px;
    color: var(--mute);
  }
  .sp {
    flex: 1;
  }
</style>
