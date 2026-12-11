<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { action, type ActionId } from '../../lib/actions'
  import { ariaShortcuts, IS_MAC, shortcutText } from '../../lib/keys'
  import { Lazy } from '../../lib/lazy.svelte'
  import { BlockRenderer, Chunker } from '../../lib/markdown'
  import { MentionedIn } from '../../lib/mentioned-in'
  import { moved, pick, pickerFor, pickerKey, placeBy, type At, type Picker } from '../../lib/mention-picker'
  import { mentionsOf, pageNote, pagePeople, saveText, showsEditor, shownText, titleSave } from '../../lib/page'
  import type { PageEditor } from '../../lib/page-editor'
  import { readerOf } from '../../lib/reader'
  import { workspacePath } from '../../lib/route'
  import { ago, fullTime } from '../../lib/sheet'
  import { shellContext } from '../../lib/shell-context'
  import { Level } from '../../lib/state/access'
  import { channelPlace } from '../../lib/state/chat'
  import { readable, storable, type Named } from '../../lib/state/chat-rules'
  import { crumbs, level, levelUnarchived } from '../../lib/state/docs'
  import { taskRef } from '../../lib/state/query'
  import { REFUSALS } from '../../lib/state/store'
  import { toasts } from '../../lib/toasts'
  import type { DocRecord } from '../../lib/types/DocRecord'
  import type { MessageRecord } from '../../lib/types/MessageRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import { itemHref, pathOf } from '../../lib/view'
  import Avatar from '../../parts/Avatar.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Suggestions from '../../parts/Suggestions.svelte'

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
  const { call, change, chat, pages } = shellContext()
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

  // The editor (CodeMirror) comes in a chunk of its own the first time a page is edited.
  const editorCode = new Lazy(() => import('../../lib/page-editor'))
  // Where the editor goes, and the box around it that what `@` offers is placed in.
  let host = $state<HTMLElement | null>(null)
  let frame = $state<HTMLElement | null>(null)
  let textBox: PageEditor | null = null
  /** The editing the editor shows (`editKey`). */
  let shownKey: string | null = null
  /** The people and pages the editor shows by name, and the mentions they stand for. */
  let named: Named[] = []
  /** The editor's text as last heard, and its caret (null while text is chosen). */
  let written: { text: string; caret: number | null } = { text: '', caret: null }

  $effect(() => {
    const parent = host
    if (parent === null) return
    const code = editorCode.get()
    if (code === null) return
    return untrack(() => {
      const e = pages.editing(doc.id)
      if (e === undefined) return
      const [text, names] = readable(e.text)
      named = names
      shownKey = `${e.run}.${e.replaced}`
      written = { text, caret: null }
      const made = code.createEditor(parent, {
        text,
        label: 'Page text',
        placeholder: 'Write in Markdown. @ mentions people, work items and pages.',
        editable: live,
        onchange: typedText,
        oncaret: caretMoved,
        onkey: key,
        onblur: () => (picker = null),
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
        picker = null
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
      const [text, names] = readable(e.text)
      named = names
      shownKey = key
      written = { text, caret: written.caret }
      textBox.set(text)
    })
  })

  // Offline, the editor stays, and nothing can be typed in it until the connection is back.
  $effect(() => {
    const on = live
    untrack(() => textBox?.setEditable(on))
  })

  /** The person typed: the text, as stored, goes to the page's editing; `@` offers mentions. */
  function typedText(text: string, caret: number | null) {
    written = { text, caret }
    pages.type(doc.id, storable(text, named))
    suggest()
  }

  function caretMoved(text: string, caret: number | null) {
    written = { text, caret }
    if (picker !== null) suggest()
  }

  // --- What `@` offers: the people who can read the page, the work items this person can see, its
  // project's first, and pages. It follows the text as it is written, and the caret while it shows.
  let picker = $state<Picker | null>(null)
  let pickerAt = $state<At | null>(null)
  const listId = `${id}-mentions`

  function suggest() {
    const { text, caret } = written
    // Text chosen isn't a place to write a mention.
    picker = caret === null ? null : pickerFor(snap, pagePeople(snap, doc), doc.project_id, text, caret)
    const at = picker === null ? null : (textBox?.caretBox() ?? null)
    pickerAt = at === null || frame === null ? null : placeBy(at, frame.getBoundingClientRect(), 380)
  }

  /** The keys the list uses while it shows: up and down choose, Return and Tab pick, Escape closes
   * it. */
  function key(e: KeyboardEvent): boolean {
    const used = picker === null ? null : pickerKey(e)
    if (picker === null || used === null) return false
    if (used === 'pick') choose(picker.selected)
    else if (used === 'close') picker = null
    else picker = moved(picker, used === 'down' ? 1 : -1)
    return true
  }

  /** Writes suggestion `index` over the `@` and what was typed after it: a person or a page by name,
   * a work item by its id. */
  function choose(index: number) {
    const { text, caret } = written
    if (picker === null || textBox === null || caret === null) return
    const at = picker.at
    const done = pick(snap, picker, index, text, caret, named)
    picker = null
    if (done === null) return
    // Before the text changes, so the change is stored with it.
    named = done.named
    textBox.write(at, caret, done.text.slice(at, done.caret))
    textBox.focus()
  }

  $effect(() => {
    const p = picker
    untrack(() =>
      textBox?.attributes({
        'aria-controls': p === null ? null : listId,
        'aria-activedescendant': p === null ? null : `${listId}-${p.selected}`,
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
  // run it changed and those in sight, not the whole text.
  const renderer = new BlockRenderer()
  const chunker = new Chunker()
  const runs = $derived(text.trim() === '' ? null : chunker.chunk(renderer.render(text, reader)))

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
  const mentions = $derived(mentionsOf(snap, doc.id, messages))
  const href = (to: Parameters<typeof pathOf>[0]) => workspacePath(slug, ...pathOf(to))
</script>

<svelte:window onbeforeunload={closing} onpagehide={() => inEditor && saveTitle()} />

<!-- The prototype's page: where it is and its title (a field while editing), how its text stands,
     Edit and View; who is editing it or why it can only be read; the editor beside the text
     formatted, with where it is mentioned below. -->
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
  <div class={['docs', !inEditor && 'view']}>
    {#if inEditor}
      <div class="ed" bind:this={frame}>
        {#if editorCode.get() === null}<p class="note wait">Loading the editor…</p>{/if}
        <div class="cm" bind:this={host}></div>
        {#if picker !== null}
          <Suggestions {snap} {picker} id={listId} at={pickerAt} onpick={choose} />
        {/if}
      </div>
    {/if}
    <div class="pv">
      <div class="column">
        {#if runs === null}
          {#if !inEditor}<p class="note">This page is empty.</p>{/if}
        {:else}
          <div class="md">
            {#each runs as run (run.key)}
              <div class="chunk">{#each run.blocks as block (block.key)}{@html block.html}{/each}</div>
            {/each}
          </div>
        {/if}
        {#if mentions.length > 0}
          <h3 id="{id}-mentioned">Mentioned in <span class="cnt">{mentions.length}</span></h3>
          <ul class="plain" aria-labelledby="{id}-mentioned">
            {#each mentions as m (m.kind === 'message' ? m.message.id : m.kind === 'page' ? m.page.id : m.task.id)}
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
</div>

<style>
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
  .ttl {
    width: 100%;
    font: inherit;
    color: inherit;
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 2px 8px;
    background: var(--bg);
  }
  .save {
    font-size: 12px;
  }
  .body {
    overflow: hidden;
  }
  /* The prototype's page: the editor and the text side by side while editing, the text alone
     while reading. The text scrolls in its whole column, and keeps to a line length that reads. */
  .docs {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    height: 100%;
  }
  .docs.view {
    grid-template-columns: minmax(0, 1fr);
  }
  .ed {
    position: relative;
    min-height: 0;
    border-inline-end: 1px solid var(--line);
    background: var(--panel);
  }
  .cm {
    height: 100%;
  }
  .wait {
    position: absolute;
    inset: 20px 24px auto;
    margin: 0;
  }
  .pv {
    overflow: auto;
  }
  .column {
    padding: 20px 28px;
    max-width: 780px;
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
  /* A narrow window: the editor above the text. */
  @media (max-width: 760px) {
    .docs {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: 45vh minmax(0, 1fr);
    }
    .docs.view {
      grid-template-rows: minmax(0, 1fr);
    }
    .ed {
      border-inline-end: 0;
      border-bottom: 1px solid var(--line);
    }
  }
</style>
