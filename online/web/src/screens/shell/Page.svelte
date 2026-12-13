<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { action, type ActionId } from '../../lib/actions'
  import { ariaShortcuts, IS_MAC, shortcutText } from '../../lib/keys'
  import { Lazy } from '../../lib/lazy.svelte'
  import { go } from '../../lib/router.svelte'
  import { Uploads } from '../../lib/uploads.svelte'
  import { BlockRenderer, Chunker, type Chunk } from '../../lib/markdown'
  import { MentionedIn } from '../../lib/mentioned-in'
  import { moved, picked, pickerFor, pickerKey, placeBy, type At, type Picker } from '../../lib/mention-picker'
  import { mentionsOf, pageNote, pagePeople, saveText, showsEditor, shownText, titleSave } from '../../lib/page'
  import type { BlockAction, BlockInfo, Box, ChosenText, PageEditor } from '../../lib/page-editor'
  import { placeOver, slashFor, slashQuery, type KindId, type Slash } from '../../lib/page-menus'
  import { readerOf } from '../../lib/reader'
  import { workspacePath } from '../../lib/route'
  import { ago, fullTime } from '../../lib/sheet'
  import { shellContext } from '../../lib/shell-context'
  import { Level } from '../../lib/state/access'
  import { channelPlace } from '../../lib/state/chat'
  import { crumbs, level, levelUnarchived } from '../../lib/state/docs'
  import { taskRef } from '../../lib/state/query'
  import { REFUSALS } from '../../lib/state/store'
  import { toasts } from '../../lib/toasts'
  import type { CommentRecord } from '../../lib/types/CommentRecord'
  import type { DocRecord } from '../../lib/types/DocRecord'
  import type { MessageRecord } from '../../lib/types/MessageRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import { itemHref, pathOf } from '../../lib/view'
  import Avatar from '../../parts/Avatar.svelte'
  import BlockKinds from '../../parts/BlockKinds.svelte'
  import BlockMenu from '../../parts/BlockMenu.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Suggestions from '../../parts/Suggestions.svelte'
  import TextBar from '../../parts/TextBar.svelte'

  interface Props {
    snap: Snapshot
    /** The page, which this person can see. */
    doc: DocRecord
    /** The shell's clock, for how long ago a message that mentions the page was said. */
    now: Date
    /** Whether the connection is live: the page can be changed only then. */
    live: boolean
    /** The person picked View: they read the page until they pick Edit, or open it again. */
    reading: boolean
    /** View (true) or Edit picked. */
    onread: (reading: boolean) => void
    /** Runs one of the Page menu's actions, as its keys do. */
    onaction: (id: ActionId) => void
  }

  let { snap, doc, now, live, reading, onread, onaction }: Props = $props()
  const { call, change, chat, comments, pages } = shellContext()
  const id = $props.id()
  const slug = $derived(snap.workspace.slug)

  // Who is editing the page. While it is someone else, what it says is read again each second, so
  // their time left counts down; the store ends the lease once it has run out.
  const lease = $derived(pages.lease(doc.id))
  const theirs = $derived(lease !== null && lease.user_id !== snap.me)
  const mine = $derived(lease !== null && lease.user_id === snap.me)
  let second = $state(0)
  $effect(() => {
    if (!theirs) return
    const ticking = setInterval(() => second++, 1000)
    return () => clearInterval(ticking)
  })
  const note = $derived.by(() => {
    void second
    return pageNote(snap, doc, lease, Date.now())
  })
  const editor = $derived(
    note?.kind === 'editing' && Object.hasOwn(snap.people, note.user) ? snap.people[note.user] : undefined,
  )

  // --- Editing: the page in view is edited unless the person picked View. ---

  const canWrite = $derived(level(snap, doc) >= Level.Edit)
  // This person's editing here: which start it is and how often its text was replaced (the editor
  // shows its text again when either changes), what they typed, and how that stands.
  const editKey = $derived.by(() => {
    const e = pages.editing(doc.id)
    return e === undefined ? null : `${e.run}.${e.replaced}`
  })
  const typed = $derived(pages.editing(doc.id)?.text)
  const saveState = $derived.by(() => {
    const e = pages.editing(doc.id)
    return saveText(e === undefined ? null : e.state(live), doc.version)
  })
  const inEditor = $derived(showsEditor(canWrite, editKey !== null, lease?.user_id ?? null, snap.me, reading))

  // Editing starts when the page opens, and again once someone else stops editing it or the
  // connection is back; the store refuses while someone else edits it or it can only be read.
  $effect(() => {
    if (!reading && editKey === null && canWrite && !theirs && live) untrack(() => pages.start(doc.id))
  })

  // History, Move, Archive and Restore are the Page menu's actions: their buttons run them, and say
  // their keys. Move, Archive and Restore wait for the connection.
  const offline = $derived(live ? undefined : REFUSALS.offline)
  const keys = (id: ActionId) => action(id).keys
  const said = (id: ActionId) => shortcutText(keys(id)[0]!, IS_MAC).join(' ')
  const archived = $derived(doc.archived_at !== null)
  /** Archived, it is restored by those who could edit it if it weren't (its project live). */
  const restorable = $derived(archived && levelUnarchived(snap, doc) >= Level.Edit)

  // The editor (ProseMirror) comes in a chunk of its own the first time a page is edited.
  const editorCode = new Lazy(() => import('../../lib/page-editor'))
  // Where the editor goes, the box around it that what `@` offers is placed in, and the box that
  // scrolls them.
  let host = $state<HTMLElement | null>(null)
  let frame = $state<HTMLElement | null>(null)
  let scroller = $state<HTMLElement | null>(null)
  let textBox: PageEditor | null = null
  /** The editing the editor shows (`editKey`). */
  let shownKey: string | null = null

  $effect(() => {
    const parent = host
    if (parent === null) return
    const code = editorCode.get()
    if (code === null) return
    return untrack(() => {
      const e = pages.editing(doc.id)
      if (e === undefined) return
      shownKey = `${e.run}.${e.replaced}`
      const made = code.createEditor(parent, {
        text: e.text,
        reader,
        label: 'Page text',
        placeholder: 'Write here. Markdown works as you type; @ mentions people, work items and pages.',
        editable: live,
        mac: IS_MAC,
        onchange: typedText,
        oncaret: caretMoved,
        onkey: key,
        onfocus: () => queueMicrotask(showBar),
        // After the event: the editor also loses the keyboard while the page takes it away (the
        // browser says so as its node goes), when the page's state can't change.
        onblur: () => queueMicrotask(left),
        onmenu: openMenu,
        onfiles: sendFiles,
        open: (address) => go(address),
        onlink: () => {
          showBar()
          if (bar !== null) linking = true
        },
      })
      textBox = made
      // Return in the title before the editor was here: the keyboard goes on to the text now, unless
      // the person went elsewhere meanwhile.
      if (textNext) {
        textNext = false
        if (document.activeElement === titleField) made.focus()
      }
      return () => {
        made.destroy()
        textBox = null
        shownKey = null
        closeAll()
      }
    })
  })

  // The editor shows the text again when it was replaced: someone's save followed while nothing
  // typed waited, or a conflict settled.
  $effect(() => {
    const key = editKey
    untrack(() => {
      if (textBox === null || key === null || key === shownKey) return
      const e = pages.editing(doc.id)
      if (e === undefined) return
      shownKey = key
      closeAll()
      textBox.set(e.text)
    })
  })

  // Offline, the editor stays, and nothing can be typed in it until the connection is back (nor
  // changed from its menus).
  $effect(() => {
    const on = live
    untrack(() => {
      textBox?.setEditable(on)
      if (!on) closeAll()
    })
  })

  // Its mentions show people and pages as this person sees them now.
  $effect(() => {
    const now = reader
    untrack(() => textBox?.setReader(now))
  })

  /** The person changed the text: it goes to the page's editing, as stored; `@` offers mentions, and
   * `/` kinds of block. */
  function typedText(text: string) {
    pages.type(doc.id, text)
    suggest()
    showBar()
  }

  function caretMoved() {
    if (picker !== null || slash !== null) suggest()
    showBar()
  }

  /** The keyboard left the editor: what it offered goes, and the bar, unless the bar has it. */
  function left() {
    picker = null
    slash = null
    showBar()
  }

  /** Every menu the editor shows closes (its text replaced, it went, or offline). */
  function closeAll() {
    picker = null
    slash = null
    bar = null
    linking = false
    if (blockMenu !== null) {
      blockMenu = null
      textBox?.closeMenu(false)
    }
  }

  // --- What `@` offers: the people who can read the page, the work items this person can see, its
  // project's first, and pages; and what `/` offers: the kinds of block the words after it find.
  // They follow the text as it is written, and the caret while they show.
  let picker = $state<Picker | null>(null)
  let pickerAt = $state<At | null>(null)
  const listId = `${id}-mentions`
  let slash = $state<Slash | null>(null)
  let slashAt = $state<At | null>(null)
  const kindsId = `${id}-blocks`
  /** Where the `/` is whose list Escape closed: it doesn't open again for it. */
  let dismissed: number | null = null

  function suggest() {
    const typing = textBox?.typing() ?? null
    picker =
      typing === null
        ? null
        : pickerFor(snap, pagePeople(snap, doc), doc.project_id, typing.text, typing.text.length)
    // Not in a table's cell: its lines can't be another kind of block.
    const slashed = typing === null || picker !== null || typing.cell ? null : slashQuery(typing.text)
    if (slashed === null) dismissed = null
    slash = slashed === null ? null : slashFor(typing!.text, dismissed === null ? null : dismissed - typing!.start)
    const at = picker === null && slash === null ? null : (textBox?.caretBox() ?? null)
    // Under the caret's line, or above it when it is low in what is in sight.
    const place = (width: number) =>
      at === null || frame === null || scroller === null
        ? null
        : placeBy(at, frame.getBoundingClientRect(), width, 8, scroller.getBoundingClientRect())
    pickerAt = picker === null ? null : place(380)
    slashAt = slash === null ? null : place(300)
  }

  /** The keys a list uses while it shows: up and down choose, Return and Tab pick, Escape closes
   * it. */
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
      if (used === 'pick') {
        pickKind(slash.selected)
      } else if (used === 'close') {
        const typing = textBox?.typing() ?? null
        dismissed = typing === null ? null : typing.start + slash.at
        slash = null
      } else {
        slash = moved(slash, used === 'down' ? 1 : -1)
      }
      return true
    }
    return false
  }

  /** Picks kind `index` from what `/` offers: the `/` and the words after it go, and the line turns
   * into it (or a divider or `@` goes in, which offers mentions). */
  function pickKind(index: number) {
    const typing = textBox?.typing() ?? null
    const kind = slash?.items[index]
    if (slash === null || textBox === null || typing === null || kind === undefined) return
    const from = typing.start + slash.at
    slash = null
    textBox.slash(from, kind.id)
    if (kind.id === 'file') fileInput?.click()
    else textBox.focus()
  }

  // --- Files: put in with `/`, or pasted or dropped. A project's page keeps them with the project,
  // a workspace's page with the workspace's pages. ---
  const uploads = new Uploads()
  onDestroy(() => uploads.stop())
  let fileInput = $state<HTMLInputElement | null>(null)

  function sendFiles(files: File[]) {
    uploads.send(snap.workspace.id, { project: doc.project_id }, files, (f) => textBox?.insertFiles([f]))
  }

  function filesPicked(e: Event & { currentTarget: HTMLInputElement }) {
    const files = [...(e.currentTarget.files ?? [])]
    e.currentTarget.value = ''
    if (files.length > 0) sendFiles(files)
    textBox?.focus()
  }

  // --- A block's menu: its grip clicked, or Cmd-/ in it. ---
  let blockMenu = $state<{ info: BlockInfo; at: Box } | null>(null)

  function openMenu(pos: number, at: Box) {
    const info = textBox?.block(pos) ?? null
    if (info === null) {
      textBox?.closeMenu(false)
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
    textBox?.act(what)
  }

  function menuClosed(back: boolean) {
    if (blockMenu === null) return
    blockMenu = null
    textBox?.closeMenu(back)
    showBar()
  }

  // --- The bar over chosen text: while the editor has the keyboard (or the bar's field has it),
  // nothing else shows over the text, and the mouse isn't still choosing it. ---
  let bar = $state<(ChosenText & { frame: DOMRect; sight: DOMRect }) | null>(null)
  let linking = $state(false)
  let barWidth = $state(0)
  let barHeight = $state(0)
  /** The mouse is down in the editor: the text it chooses isn't chosen yet. */
  let choosing = false
  const barAt = $derived(
    bar === null ? null : placeOver(bar.box, bar.frame, { width: barWidth, height: barHeight }, bar.sight),
  )

  // The mouse down in the text: the bar waits until it is up, as the text it chooses isn't chosen yet.
  $effect(() => {
    const parent = host
    if (parent === null) return
    const down = (e: PointerEvent) => {
      if (e.button !== 0 || !(e.target instanceof Element) || e.target.closest('.handle') !== null) return
      choosing = true
      bar = null
    }
    parent.addEventListener('pointerdown', down)
    return () => parent.removeEventListener('pointerdown', down)
  })

  function showBar() {
    const open = picker !== null || slash !== null || blockMenu !== null || !live
    const chosen =
      open || choosing || textBox === null || (!textBox.hasFocus() && !linking) ? null : textBox.chosen()
    if (chosen === null || frame === null || scroller === null) {
      bar = null
      linking = false
      return
    }
    bar = { ...chosen, frame: frame.getBoundingClientRect(), sight: scroller.getBoundingClientRect() }
  }

  function linked(href: string | null) {
    linking = false
    textBox?.link(href)
    textBox?.focus()
  }

  function linkClosed(back: boolean) {
    linking = false
    if (back) textBox?.focus()
    else showBar()
  }

  /** Writes suggestion `index` over the `@` and what was typed after it: a person or a page as a
   * mention, a work item by its id. */
  function choose(index: number) {
    const typing = textBox?.typing() ?? null
    if (picker === null || textBox === null || typing === null) return
    const what = picked(snap, picker, index)
    const from = typing.start + picker.at
    picker = null
    if (what === null) return
    textBox.mention(from, what)
    textBox.focus()
  }

  // The list that shows, and its chosen option, are the editor's.
  $effect(() => {
    const shown =
      picker !== null ? { id: listId, at: picker.selected } : slash !== null ? { id: kindsId, at: slash.selected } : null
    untrack(() =>
      textBox?.attributes({
        'aria-controls': shown === null ? null : shown.id,
        'aria-activedescendant': shown === null ? null : `${shown.id}-${shown.at}`,
      }),
    )
  })

  // --- The title: a field while editing. Return or leaving it saves it; an empty one goes back. ---
  // A page just made here opens with its title chosen, to type over.

  let title = $state(untrack(() => doc.title))
  /** What the field last showed, or saved: a field that differs holds a rename not saved yet. */
  let titleShown = untrack(() => doc.title)
  let titleField = $state<HTMLInputElement | null>(null)
  /** Return was pressed in the title before the editor came (its chunk loads the first time). */
  let textNext = false
  let fresh = untrack(() => pages.made(doc.id))
  $effect(() => {
    const field = titleField
    if (!fresh || field === null) return
    fresh = false
    field.focus()
    field.select()
  })

  // The field follows renames from elsewhere, unless the person is typing one.
  $effect(() => {
    const now = doc.title
    untrack(() => {
      const typing = titleField !== null && document.activeElement === titleField
      if (!typing && title === titleShown && now !== titleShown) {
        title = now
        titleShown = now
      }
    })
  })

  /** Saves the title as typed, or goes back to the page's: false when it can't be saved, and the
   * toast says why. */
  function saveTitle(): boolean {
    const saved = titleSave(title, doc.title)
    if (saved.kind === 'invalid') {
      toasts.show(saved.message)
      return false
    }
    if (saved.kind !== 'keep') title = saved.title
    titleShown = title
    if (saved.kind === 'rename') change({ type: 'RenameDoc', id: doc.id, title: saved.title })
    return true
  }

  function titleKey(e: KeyboardEvent) {
    if (e.key !== 'Enter' || e.isComposing) return
    e.preventDefault()
    // On to the text, so a new page can be written straight away, as soon as the editor is here; a
    // title that can't be saved keeps the keyboard, to be put right.
    if (!saveTitle()) return
    if (textBox === null) textNext = true
    else textBox.focus()
  }

  // Closing the tab with a title typed and not saved: it is saved now, and the browser asks first.
  function closing(e: BeforeUnloadEvent) {
    if (!inEditor || titleSave(title, doc.title).kind !== 'rename') return
    saveTitle()
    e.preventDefault()
    e.returnValue = true
  }

  // Leaving the page saves the title as typed, and the text, then lets the page go.
  onDestroy(() => {
    if (inEditor) saveTitle()
    pages.stop(doc.id)
  })

  // --- The text: what someone else types while they hold the page, else what this person typed
  // here, else the page's. ---
  const text = $derived(shownText(doc, pages.liveText(doc.id), typed))
  const reader = $derived(readerOf(snap))
  // Rendered by markdown-it with HTML off (only its own markup and escaped text), a block at a time:
  // what is typed changes one block, and only that block is made and drawn again. The blocks come in
  // runs that the browser skips while they are out of sight, so a key lays out and paints only the
  // run it changed and those in sight, not the whole text. Not while the editor shows the page.
  const renderer = new BlockRenderer()
  const chunker = new Chunker()
  const editorShown = $derived(inEditor && editorCode.get() !== null)
  const runs = $derived(editorShown || text.trim() === '' ? null : chunker.chunk(renderer.render(text, reader)))

  // --- Where the page is mentioned, among the places this person can see: messages, read from the
  // server (again whenever messages change), then pages and work items. ---
  let messages = $state.raw<readonly MessageRecord[]>([])
  const mentionReads = new MentionedIn(
    () => call<MessageRecord[]>({ type: 'DocMentions', doc: doc.id }),
    () => untrack(() => chat.messageEvents()),
    (list) => (messages = list),
  )
  $effect(() => {
    void chat.messageEvents()
    untrack(() => mentionReads.follow())
  })
  onDestroy(() => mentionReads.stop())
  // And comments on work items, read again whenever comments change.
  let commented = $state.raw<readonly CommentRecord[]>([])
  const commentReads = new MentionedIn<CommentRecord>(
    () => call<CommentRecord[]>({ type: 'DocCommentMentions', doc: doc.id }),
    () => untrack(() => comments.events()),
    (list) => (commented = list),
  )
  $effect(() => {
    void comments.events()
    untrack(() => commentReads.follow())
  })
  onDestroy(() => commentReads.stop())
  const mentions = $derived(mentionsOf(snap, doc.id, messages, commented))
  const href = (to: Parameters<typeof pathOf>[0]) => workspacePath(slug, ...pathOf(to))
</script>

<svelte:window
  onbeforeunload={closing}
  onpagehide={() => inEditor && saveTitle()}
  onpointerup={() => {
    if (!choosing) return
    choosing = false
    showBar()
  }}
/>

<!-- The prototype's page: where it is and its title (a field while editing), how its text stands,
     Edit and View; who is editing it or why it can only be read; its text, formatted and edited in
     place (W7, as in Notion), with where it is mentioned below. -->
<div class="head">
  <Icon name="doc" />
  <!-- Each name keeps its own direction; the marks between them point to the title. -->
  <span class="muted place"
    >{#each crumbs(snap, doc) as name, i (i)}<bdi>{name}</bdi> ›{' '}{/each}</span
  >
  {#if inEditor}
    <h1 class="named" aria-label={doc.title}>
      <input
        class="ttl"
        dir="auto"
        aria-label="Page title"
        readonly={!live}
        bind:value={title}
        bind:this={titleField}
        onkeydown={titleKey}
        onblur={saveTitle}
      />
    </h1>
  {:else}
    <h1 dir="auto">{doc.title}</h1>
  {/if}
  {#if doc.archived_at !== null}<span class="chip">Archived: read-only</span>{/if}
  <span class="sp"></span>
  <span class="muted save">{saveState}</span>
  <button
    type="button"
    class="btn s"
    title="History ({said('page-history')})"
    aria-keyshortcuts={ariaShortcuts(keys('page-history'), IS_MAC)}
    onclick={() => onaction('page-history')}>History</button
  >
  {#if canWrite && !theirs}
    <div class="tabs" role="group" aria-label="Edit or view">
      <button
        type="button"
        class={[!reading && 'on']}
        aria-pressed={!reading}
        title="Edit ({said('edit-page')})"
        aria-keyshortcuts={ariaShortcuts(keys('edit-page'), IS_MAC)}
        onclick={() => onread(false)}>Edit</button
      >
      <button
        type="button"
        class={[reading && 'on']}
        aria-pressed={reading}
        title="View ({said('edit-page')})"
        aria-keyshortcuts={ariaShortcuts(keys('edit-page'), IS_MAC)}
        onclick={() => onread(true)}>View</button
      >
    </div>
  {/if}
  {#if canWrite}
    <button
      type="button"
      class="btn s"
      disabled={!live}
      title={offline ?? `Move… (${said('move-page')})`}
      aria-keyshortcuts={ariaShortcuts(keys('move-page'), IS_MAC)}
      onclick={() => onaction('move-page')}>Move…</button
    >
  {/if}
  <!-- One button, Archive then Restore, so the keyboard stays on it. Not while someone else edits
       the page: it would turn read-only under their typing. -->
  {#if (canWrite && !theirs) || restorable}
    <button
      type="button"
      class={['btn s', archived && 'p']}
      disabled={!live}
      title={offline ?? `${archived ? 'Restore' : 'Archive'} (${said('archive-page')})`}
      aria-keyshortcuts={ariaShortcuts(keys('archive-page'), IS_MAC)}
      onclick={() => onaction('archive-page')}>{archived ? 'Restore' : 'Archive'}</button
    >
  {/if}
</div>
{#if note?.kind === 'editing'}
  <div class="lease">
    {#if editor !== undefined}<Avatar name={editor.name} color={editor.color} beside />{/if}
    <span
      ><b><bdi>{note.name}</bdi></b> is editing. You see their changes live{note.canEdit
        ? `; you can edit when they stop (${note.seconds} s)`
        : ''}.</span
    >
  </div>
{:else if mine && inEditor}
  <div class="lease mine">
    <Icon name="edit" /> You are editing. Others see your text live and can't edit until you stop for 30 s. Autosaves.
  </div>
{:else if note?.kind === 'read-only'}
  <div class="lease"><Icon name="eye" /> {note.text}</div>
{/if}
<div class="body">
  <div class="pv" bind:this={scroller}>
    <div class="column">
      {#if inEditor}
        <!-- The editor, which looks as the formatted text does: that shows until its code is here. -->
        <div class="ed" bind:this={frame}>
          {#if runs !== null}{@render formatted(runs)}{/if}
          <!-- Reaching into the margins, where the handle beside each block shows. -->
          <div class="host" bind:this={host}></div>
          <input type="file" multiple hidden bind:this={fileInput} onchange={filesPicked} />
          {#if uploads.busy}
            <ul class="ups" aria-live="polite">
              {#each uploads.list as u (u.key)}<li><Icon name="clip" /> <bdi>{u.name}</bdi> <span class="faint">Adding…</span></li>{/each}
            </ul>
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
              ontoggle={(name) => textBox?.toggle(name)}
              onlinking={() => (linking = true)}
              onlink={linked}
              oncancel={linkClosed}
            />
          {/if}
          {#if blockMenu !== null}
            <BlockMenu info={blockMenu.info} at={blockMenu.at} onpick={menuPicked} onclose={menuClosed} />
          {/if}
        </div>
      {:else if runs === null}
        <p class="note">This page is empty.</p>
      {:else}
        {@render formatted(runs)}
      {/if}
      {#if mentions.length > 0}
        <h3 id="{id}-mentioned">Mentioned in <span class="cnt">{mentions.length}</span></h3>
        <ul class="plain" aria-labelledby="{id}-mentioned">
          {#each mentions as m (m.kind === 'message' ? m.message.id : m.kind === 'page' ? m.page.id : m.kind === 'comment' ? m.comment.id : m.task.id)}
            <li>
              {#if m.kind === 'message'}
                {@const author = Object.hasOwn(snap.people, m.message.author_id)
                  ? snap.people[m.message.author_id]
                  : undefined}
                <a class="li" href={href({ kind: 'channel', id: m.channel.id })}>
                  <Icon name="msg" />
                  <span class="t line" dir="auto">{channelPlace(snap, m.channel)}</span>
                  <span class="cnt"
                    ><bdi>{author?.name ?? 'Someone'}</bdi> ·
                    <time datetime={m.message.created_at} title={fullTime(m.message.created_at)}
                      >{ago(m.message.created_at, now)}</time
                    ></span
                  >
                </a>
              {:else if m.kind === 'page'}
                <a class="li" href={href({ kind: 'doc', id: m.page.id })}>
                  <Icon name="doc" />
                  <span class="t line" dir="auto">{m.page.title}</span>
                </a>
              {:else if m.kind === 'comment'}
                {@const ref = taskRef(snap, m.task)}
                {@const author = Object.hasOwn(snap.people, m.comment.author_id)
                  ? snap.people[m.comment.author_id]
                  : undefined}
                <a class="li" href={itemHref(ref)}>
                  <Icon name="msg" />
                  <span class="t line" dir="auto">Comment on {ref} {m.task.title}</span>
                  <span class="cnt"
                    ><bdi>{author?.name ?? 'Someone'}</bdi> ·
                    <time datetime={m.comment.created_at} title={fullTime(m.comment.created_at)}
                      >{ago(m.comment.created_at, now)}</time
                    ></span
                  >
                </a>
              {:else}
                {@const ref = taskRef(snap, m.task)}
                <a class="li" href={itemHref(ref)}>
                  <Icon name="task" />
                  <span class="t line" dir="auto">{ref} {m.task.title}</span>
                </a>
              {/if}
            </li>
          {/each}
        </ul>
        <p class="note">Only places you can see are listed.</p>
      {/if}
    </div>
  </div>
</div>

{#snippet formatted(chunks: readonly Chunk[])}
  <div class="md">
    {#each chunks as run (run.key)}
      <div class="chunk">{#each run.blocks as block (block.key)}{@html block.html}{/each}</div>
    {/each}
  </div>
{/snippet}

<style>
  .ups {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    font-size: 12px;
    color: var(--mute);
  }
  .place {
    max-width: 360px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* While editing, the title is a field drawn as one: its text starts at the edge it reads from. */
  .named {
    flex: 1 1 auto;
    min-width: 160px;
    max-width: 520px;
  }
  /* As tall as the Edit and View buttons beside it: the page doesn't move as it goes from one to the
     other. */
  .ttl {
    width: 100%;
    font: inherit;
    color: inherit;
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 1px 8px;
    background: var(--bg);
  }
  .save {
    font-size: 12px;
  }
  /* The prototype's page: the text in one column that scrolls, kept to a line length that reads;
     edited in place, it looks the same. */
  .body {
    overflow: hidden;
  }
  .pv {
    height: 100%;
    overflow: auto;
  }
  /* Room in the margins for the handle beside each block, where a mouse can show it. */
  .column {
    padding: 20px 56px;
    max-width: 836px;
  }
  @media (hover: none) {
    .column {
      padding: 20px 28px;
      max-width: 780px;
    }
  }
  /* What `@` and `/` offer, the bar over chosen text and the handles are placed in the editor's box;
     the mouse over the margins beside the text shows the handle too. */
  .ed {
    position: relative;
  }
  .host {
    margin-inline: -56px;
    padding-inline: 56px;
  }
  @media (hover: none) {
    .host {
      margin-inline: 0;
      padding-inline: 0;
    }
  }
  h3 {
    margin: 18px 0 6px;
    font-size: 14px;
  }
  /* The prototype's: green while this person holds the page. */
  .lease.mine {
    background: light-dark(#ebfbee, #1d3323);
    color: light-dark(#2b8a3e, #8ce99a);
  }
</style>
