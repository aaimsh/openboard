<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte'
  import { action, ITEM_MENUS, type ActionContext, type ActionId } from '../../lib/actions'
  import { api } from '../../lib/api'
  import { named } from '../../lib/colors'
  import { ariaShortcuts, IS_MAC, shortcutText } from '../../lib/keys'
  import { CARET_KEYS, moved, pick, pickerFor, pickerKey, type Picker } from '../../lib/mention-picker'
  import { MentionedIn } from '../../lib/mentioned-in'
  import { formatted } from '../../lib/notes.svelte'
  import { workspacePath } from '../../lib/route'
  import {
    ago,
    assigneeOptions,
    changeTitle,
    changeValue,
    dueEdit,
    fullTime,
    laneMove,
    notesEdit,
    showsValues,
    storedNotes,
    titleEdit,
    toggledLabels,
  } from '../../lib/sheet'
  import { shellContext } from '../../lib/shell-context'
  import { Level } from '../../lib/state/access'
  import { channelPlace, mentionedInNotes, notePeople } from '../../lib/state/chat'
  import { pagesMentioningTask } from '../../lib/state/docs'
  import { readable, type Named } from '../../lib/state/chat-rules'
  import { KIND_TITLES, PRIORITIES, PRIORITY_TITLES, TASK_KINDS } from '../../lib/state/model'
  import { standInPinId, type Op, type TaskPatch } from '../../lib/state/ops'
  import { labels, lanes, level, modules, pinOf, taskRef } from '../../lib/state/query'
  import { REFUSALS } from '../../lib/state/store'
  import { toasts } from '../../lib/toasts'
  import type { MessageRecord } from '../../lib/types/MessageRecord'
  import type { Priority } from '../../lib/types/Priority'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import type { TaskChange } from '../../lib/types/TaskChange'
  import type { TaskKind } from '../../lib/types/TaskKind'
  import type { TaskRecord } from '../../lib/types/TaskRecord'
  import { itemHref, pathOf } from '../../lib/view'
  import Avatar from '../../parts/Avatar.svelte'
  import Icon from '../../parts/Icon.svelte'
  import KindIcon from '../../parts/KindIcon.svelte'
  import Menu from '../../parts/Menu.svelte'
  import Overlay from '../../parts/Overlay.svelte'
  import Suggestions from '../../parts/Suggestions.svelte'

  interface Props {
    snap: Snapshot
    /** The item, as it is now. The shell makes a new sheet for another item. */
    task: TaskRecord
    /** Connected, so changes can be made. */
    live: boolean
    /** The clock, for how long ago things happened. */
    now: Date
    change: (op: Op) => boolean
    /** Where the page is, for the item's menu: the table of actions' Work Item menu. */
    context: ActionContext
    onaction: (id: ActionId) => void
    onclose: () => void
  }

  let { snap, task, live, now, change, context, onaction, onclose }: Props = $props()
  const id = $props.id()
  const { call, chat } = shellContext()

  const project = $derived(snap.projects[task.project_id]!)
  const ref = $derived(taskRef(snap, task))
  const canEdit = $derived(level(snap, task.project_id) >= Level.Edit)
  const editable = $derived(live && canEdit)
  const archived = $derived(task.archived_at !== null)
  const pin = $derived(pinOf(snap, task.id))
  // A pin the server hasn't made yet has no id there to take away.
  const pinning = $derived(pin !== undefined && pin.id === standInPinId(task.id))
  const creator = $derived(task.created_by === null ? undefined : snap.people[task.created_by])
  const readOnly = $derived(
    editable
      ? null
      : !live
        ? 'Offline: read-only.'
        : project.archived_at !== null
          ? 'This project is archived: read-only.'
          : 'You can view this project. Ask a project manager for edit access.',
  )
  const notesHtml = $derived(task.notes === '' ? null : formatted(task.notes, snap))
  const offline = $derived(live ? undefined : REFUSALS.offline)
  // Pin and Archive are the Work Item menu's actions: their buttons run them, and say their keys.
  const pinKeys = action('pin').keys
  const archiveKeys = action('archive-task').keys
  const said = (keys: readonly string[]) => shortcutText(keys[0]!, IS_MAC).join(' ')

  // What each text field last showed of the item, or last saved. A field holding something else
  // holds an edit not saved yet: that is what leaving the field (or closing the sheet) saves, and
  // a change from elsewhere doesn't overwrite it.
  let title = $state(untrack(() => task.title))
  let titleShown = untrack(() => task.title)
  // The notes box shows people by name, as a message being edited does; `noteNames` says which
  // mention each name stands for. `notesText` is the text the box last showed, of `notesShown`.
  const [firstNotes, firstNames] = untrack(() => readable(task.notes))
  let notes = $state(firstNotes)
  let noteNames: Named[] = firstNames
  let notesText = firstNotes
  let notesShown = untrack(() => task.notes)
  // The version of the notes an edit started from, sent with it: saved over someone else's newer
  // notes, it conflicts instead, and both texts are kept.
  let notesBase = untrack(() => task.notes_version)
  let due = $state(untrack(() => task.due_date ?? ''))
  let dueShown = untrack(() => task.due_date ?? '')
  let dueError = $state('')
  let dueField: HTMLInputElement | undefined

  // The item as last shown, which the fields save against: still there while the sheet closes,
  // when the item may be gone from the page.
  let item = untrack(() => task)
  $effect.pre(() => {
    item = task
  })

  /** Fields holding no edit of the person's show the item as it is now: what others change, and a
   * change of theirs that the server refused. (A date typed only in part is an edit too.) */
  function follow() {
    const task = item
    if (title === titleShown && task.title !== titleShown) {
      titleShown = task.title
      title = task.title
    }
    if (notes === notesText && task.notes !== notesShown) {
      notesShown = task.notes
      ;[notesText, noteNames] = readable(task.notes)
      notes = notesText
      notesBase = task.notes_version
    }
    const date = task.due_date ?? ''
    if (due === dueShown && !dueField?.validity.badInput && date !== dueShown) {
      dueShown = date
      due = date
    }
  }

  $effect(() => {
    void task
    untrack(follow)
  })

  /** After a field is left: it saves, then follows the item if it holds no edit any more, once
   * the page has the change (the item shown is updated before the next paint, not at once). */
  function leave(save: () => void) {
    return () => {
      save()
      void tick().then(() => {
        if (!closed) follow()
      })
    }
  }

  function patch(fields: TaskPatch): boolean {
    return change({ type: 'UpdateTask', id: item.id, patch: fields })
  }

  function saveTitle() {
    const edit = titleEdit(title, titleShown, item.title)
    if (edit === 'restore') {
      titleShown = item.title
      title = item.title
    } else if (edit !== null && patch({ title: edit.save })) {
      titleShown = edit.save
      title = edit.save
    }
  }

  function saveNotes() {
    const edit = notesEdit(storedNotes(notes, notesText, noteNames, notesShown), notesShown, item.notes)
    if (edit !== null && patch({ notes: edit, notes_version: notesBase })) {
      notesShown = edit
      notesText = notes
    }
  }

  function saveDue(closing: boolean) {
    const edit = dueEdit(due, !(dueField?.validity.badInput ?? false), dueShown, item.due_date)
    if (edit !== null && 'error' in edit) {
      if (closing) toasts.show("The due date wasn't saved: it was only partly filled in.")
      else dueError = edit.error
      return
    }
    dueError = ''
    if (edit !== null && patch({ due_date: edit.save })) dueShown = due
  }

  /** An edit begins from the version shown; one not saved yet keeps the version it began on. */
  function startNotes() {
    if (notes === notesText) notesBase = item.notes_version
  }

  // --- What `@` offers in the notes: the people who can see the project, and work items, its own
  // first (the prototype's notes picker). ---

  let notesBox = $state<HTMLTextAreaElement>()
  let picker = $state<Picker | null>(null)
  const listId = `${id}-mentions`

  function suggest() {
    if (!notesBox) return
    const { value, selectionStart: caret, selectionEnd } = notesBox
    // Text chosen isn't a place to write a mention.
    picker =
      caret !== selectionEnd ? null : pickerFor(snap, notePeople(snap, item.project_id), item.project_id, value, caret)
  }

  /** The caret moved in the same text. */
  function caretMoved() {
    if (picker !== null) suggest()
  }

  /** While suggestions show, the arrows choose, Enter or Tab picks and Escape closes them (not the
   * sheet, which leaves an Escape taken here alone). */
  function notesKey(e: KeyboardEvent) {
    const key = picker === null ? null : pickerKey(e)
    if (picker === null || key === null) return
    e.preventDefault()
    if (key === 'pick') pickSuggestion(picker.selected)
    else if (key === 'close') picker = null
    else picker = moved(picker, key === 'down' ? 1 : -1)
  }

  /** Writes suggestion `index` over the `@` and what was typed after it: a person by name, a work
   * item by its id. */
  function pickSuggestion(index: number) {
    if (picker === null || !notesBox) return
    const done = pick(snap, picker, index, notesBox.value, notesBox.selectionStart, noteNames)
    picker = null
    if (done === null) return
    notesBox.value = done.text
    notesBox.setSelectionRange(done.caret, done.caret)
    notes = done.text
    noteNames = done.named
    notesBox.focus()
  }

  function enter(save: () => void) {
    return (e: KeyboardEvent) => {
      if (e.key === 'Enter' && !e.isComposing) {
        e.preventDefault()
        save()
      }
    }
  }

  // Closing the sheet, however it closes, saves what its fields hold. (A field the browser takes
  // away while it has the keyboard may tell it was left first, and save then.)
  let closed = false
  onDestroy(() => {
    closed = true
    saveTitle()
    saveNotes()
    saveDue(true)
  })

  /** A choice made in a select: the change, or the select back as it was when it can't be made. */
  function choose(e: Event & { currentTarget: HTMLSelectElement }, op: Op | null, current: string) {
    const select = e.currentTarget
    if (op === null || !change(op)) select.value = current
  }

  function patchOp(fields: TaskPatch): Op {
    return { type: 'UpdateTask', id: task.id, patch: fields }
  }

  function toggleLabel(e: Event & { currentTarget: HTMLInputElement }, label: string) {
    if (!change(patchOp({ label_ids: toggledLabels(snap, task, label) }))) {
      e.currentTarget.checked = task.label_ids.includes(label)
    }
  }

  // --- Where the item is mentioned, among the places this person can see: messages, read from the
  // server (again whenever messages change), pages, and other work items' notes. ---

  let mentions = $state.raw<readonly MessageRecord[]>([])
  const mentionReads = new MentionedIn(
    () => call<MessageRecord[]>({ type: 'TaskMentions', task: item.id }),
    () => untrack(() => chat.messageEvents()),
    (list) => (mentions = list),
  )
  $effect(() => {
    void chat.messageEvents()
    // A work item on its way to the server has no id there for a message to name.
    if (task.number > 0) untrack(() => mentionReads.follow())
  })
  onDestroy(() => mentionReads.stop())
  const mentionedMessages = $derived(mentions.filter((m) => Object.hasOwn(snap.channels, m.channel_id)))
  const mentionedPages = $derived(pagesMentioningTask(snap, task))
  const mentionedNotes = $derived(mentionedInNotes(snap, task))
  const mentionCount = $derived(mentionedMessages.length + mentionedPages.length + mentionedNotes.length)
  const channelHref = (channel: string) => workspacePath(context.slug, ...pathOf({ kind: 'channel', id: channel }))

  // The history comes from the server: again whenever the item changes (each change is a new
  // record), and when the connection is back.
  let history = $state.raw<TaskChange[] | null>(null)
  let historyFailed = $state(false)
  $effect(() => {
    const shown = task
    void live
    if (shown.number === 0) return
    let current = true
    api<TaskChange[]>('GET', `/tasks/${shown.id}/history`).then(
      (list) => {
        if (!current) return
        history = list
        historyFailed = false
      },
      () => {
        if (current) historyFailed = true
      },
    )
    return () => {
      current = false
    }
  })
</script>

<!-- The prototype's task sheet: the title, the notes and their history on the left; the item's
     properties, pin and archive on the right. Viewers and an offline page see it read-only. -->
<Overlay wide tall name="{ref} {task.title}" {onclose}>
  {#snippet bar()}
    <KindIcon kind={task.kind} />
    <span class="mono faint">{ref}</span>
    <span class="muted" dir="auto">{project.name}</span>
    {#if archived}<span class="chip">Archived</span>{/if}
    <span class="sp"></span>
    {#if !archived}
      <button
        type="button"
        class="btn s"
        disabled={!live || pinning}
        title={offline ?? `${pin === undefined ? 'Pin' : 'Unpin'} (${said(pinKeys)})`}
        aria-keyshortcuts={ariaShortcuts(pinKeys, IS_MAC)}
        onclick={() => onaction('pin')}><Icon name="pin" /> {pin === undefined ? 'Pin' : 'Unpin'}</button
      >
    {/if}
    <Menu
      {context}
      menus={ITEM_MENUS}
      look="x"
      label="Work item actions"
      title="Work item actions"
      align="end"
      onrun={onaction}><Icon name="more" /></Menu
    >
  {/snippet}
  <div class="detail">
    <div class="l">
      {#if readOnly !== null}<div class="lease"><Icon name="eye" /> {readOnly}</div>{/if}
      <input
        class="ttlin"
        dir="auto"
        aria-label="Title"
        bind:value={title}
        disabled={!editable}
        onblur={leave(saveTitle)}
        onkeydown={enter(saveTitle)}
      />
      {#if canEdit}
        <label class="f" for="{id}-notes">Notes</label>
        <div class="nbox">
          <textarea
            class="in notes"
            id="{id}-notes"
            dir="auto"
            placeholder="Add notes (Markdown)"
            aria-autocomplete="list"
            aria-controls={picker === null ? undefined : listId}
            aria-activedescendant={picker === null ? undefined : `${listId}-${picker.selected}`}
            bind:this={notesBox}
            bind:value={notes}
            disabled={!editable}
            onfocus={startNotes}
            oninput={suggest}
            onkeydown={notesKey}
            onkeyup={(e) => {
              if (CARET_KEYS.has(e.key)) caretMoved()
            }}
            onclick={caretMoved}
            onblur={() => {
              picker = null
              leave(saveNotes)()
            }}
          ></textarea>
          {#if picker !== null}<Suggestions {snap} {picker} id={listId} below onpick={pickSuggestion} />{/if}
        </div>
        <p class="note">
          Saved when you leave the field. Edits by the same person within 60 s fold into one history entry.
        </p>
      {:else}
        <div class="f">Notes</div>
      {/if}
      {#if task.notes !== ''}
        <!-- Rendered by markdown-it with HTML off: only its own markup and escaped text. -->
        <div class="box"><div class="md">{@html notesHtml ?? ''}</div></div>
      {:else if !canEdit}
        <p class="muted">No notes.</p>
      {/if}
      {#if mentionCount > 0}
        <h3 class="hh mi" id="{id}-mentioned">
          Mentioned in <span class="cnt">{mentionCount}</span>
        </h3>
        <ul class="plain" aria-labelledby="{id}-mentioned">
          {#each mentionedMessages as m (m.id)}
            {@const channel = snap.channels[m.channel_id]!}
            {@const author = Object.hasOwn(snap.people, m.author_id) ? snap.people[m.author_id] : undefined}
            <li>
              <a class="li" href={channelHref(channel.id)}>
                <Icon name="msg" />
                <span class="t line" dir="auto">{channelPlace(snap, channel)}</span>
                <span class="cnt"
                  ><bdi>{author?.name ?? 'Someone'}</bdi> ·
                  <time datetime={m.created_at} title={fullTime(m.created_at)}>{ago(m.created_at, now)}</time></span
                >
              </a>
            </li>
          {/each}
          {#each mentionedPages as d (d.id)}
            <li>
              <a class="li" href={workspacePath(context.slug, ...pathOf({ kind: 'doc', id: d.id }))}>
                <Icon name="doc" />
                <span class="t line" dir="auto">{d.title}</span>
              </a>
            </li>
          {/each}
          {#each mentionedNotes as t (t.id)}
            {@const other = taskRef(snap, t)}
            <li>
              <a class="li" href={itemHref(other)}>
                <Icon name="task" />
                <span class="t line" dir="auto">{other} {t.title}</span>
              </a>
            </li>
          {/each}
        </ul>
        <p class="note">Only places you can see are listed.</p>
      {/if}
      <h3 class="hh" id="{id}-history">History</h3>
      {#if history === null}
        <p class="note">{historyFailed ? "Couldn't load the history." : 'Loading…'}</p>
      {:else if history.length === 0}
        <p class="note">No changes yet.</p>
      {:else}
        <ol class="hist" aria-labelledby="{id}-history">
          {#each history as h, i (i)}
            {@const actor = h.actor_id === null ? undefined : snap.people[h.actor_id]}
            <li>
              <div class="row">
                {#if actor}<Avatar name={actor.name} color={actor.color} off={actor.deactivated} beside />{/if}
                <b>{changeTitle(h.field)}</b>
                <span class="muted">by <bdi>{actor?.name ?? 'Someone'}</bdi></span>
                <span class="sp"></span>
                <time class="cnt" datetime={h.at} title={fullTime(h.at)}>{ago(h.at, now)}</time>
              </div>
              {#if h.field === 'created'}
                <div class="muted">In <bdi>{h.new_value}</bdi></div>
              {:else if showsValues(h.field)}
                <div class="old" dir="auto">{changeValue(h.old_value)}</div>
                <div dir="auto">↳ {changeValue(h.new_value)}</div>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    </div>
    <div class="r">
      <div class="prop">
        <label for="{id}-status">Status</label>
        <select
          id="{id}-status"
          value={task.lane_id}
          disabled={!editable}
          onchange={(e) => choose(e, laneMove(task, e.currentTarget.value), task.lane_id)}
        >
          {#each lanes(snap, task.project_id) as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
        </select>
      </div>
      <div class="prop">
        <label for="{id}-assignee">Assignee</label>
        <select
          id="{id}-assignee"
          value={task.assignee_id ?? ''}
          disabled={!editable}
          onchange={(e) => {
            const v = e.currentTarget.value
            choose(e, patchOp({ assignee_id: v === '' ? null : v }), task.assignee_id ?? '')
          }}
        >
          {#each assigneeOptions(snap, task) as c (c.value)}<option value={c.value}>{c.text}</option>{/each}
        </select>
      </div>
      <div class="prop">
        <label for="{id}-priority">Priority</label>
        <select
          id="{id}-priority"
          value={task.priority}
          disabled={!editable}
          onchange={(e) => choose(e, patchOp({ priority: e.currentTarget.value as Priority }), task.priority)}
        >
          {#each [...PRIORITIES].reverse() as p (p)}<option value={p}>{PRIORITY_TITLES[p]}</option>{/each}
        </select>
      </div>
      <div class="prop">
        <label for="{id}-kind">Type</label>
        <select
          id="{id}-kind"
          value={task.kind}
          disabled={!editable}
          onchange={(e) => choose(e, patchOp({ kind: e.currentTarget.value as TaskKind }), task.kind)}
        >
          {#each TASK_KINDS as k (k)}<option value={k}>{KIND_TITLES[k]}</option>{/each}
        </select>
      </div>
      <div class="prop">
        <label for="{id}-module">Module</label>
        <select
          id="{id}-module"
          value={task.module_id ?? ''}
          disabled={!editable}
          onchange={(e) => {
            const v = e.currentTarget.value
            choose(e, patchOp({ module_id: v === '' ? null : v }), task.module_id ?? '')
          }}
        >
          <option value="">No module</option>
          {#each modules(snap, task.project_id) as m (m.id)}<option value={m.id}>{m.name}</option>{/each}
        </select>
      </div>
      <div class="prop">
        <label for="{id}-due">Due</label>
        <input
          type="date"
          class="in"
          id="{id}-due"
          aria-describedby={dueError === '' ? undefined : `${id}-due-error`}
          bind:value={due}
          bind:this={dueField}
          disabled={!editable}
          onblur={leave(() => saveDue(false))}
          onkeydown={enter(() => saveDue(false))}
        />
      </div>
      {#if dueError !== ''}<p class="err" id="{id}-due-error" role="alert">{dueError}</p>{/if}
      <div class="prop top" role="group" aria-labelledby="{id}-labels">
        <span id="{id}-labels">Labels</span>
        <div class="ticks">
          {#each labels(snap, task.project_id) as l (l.id)}
            <label
              ><input
                type="checkbox"
                checked={task.label_ids.includes(l.id)}
                disabled={!editable}
                onchange={(e) => toggleLabel(e, l.id)}
              /><span class="dot" style:background={named(l.color)}></span><bdi>{l.name}</bdi></label
            >
          {:else}
            <span class="faint">No labels in this project</span>
          {/each}
        </div>
      </div>
      <div class="prop"><span>Created by</span><bdi>{creator?.name ?? 'Unknown'}</bdi></div>
      <p class="note">One assignee per work item. Only people who can edit {project.key} are listed.</p>
      {#if canEdit}
        <div class="row acts">
          <button
            type="button"
            class="btn s"
            disabled={!live}
            title={offline ?? `${archived ? 'Restore' : 'Archive'} (${said(archiveKeys)})`}
            aria-keyshortcuts={ariaShortcuts(archiveKeys, IS_MAC)}
            onclick={() => onaction('archive-task')}><Icon name="archive" /> {archived ? 'Restore' : 'Archive'}</button
          >
        </div>
      {/if}
    </div>
  </div>
</Overlay>
