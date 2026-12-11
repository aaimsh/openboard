<script lang="ts">
  import { named, PRIORITY_MARKS } from '../lib/colors'
  import type { CardFields } from '../lib/settings'
  import { shortDate } from '../lib/shell'
  import { PRIORITY_TITLES } from '../lib/state/model'
  import { compareAscii } from '../lib/state/text'
  import type { Snapshot } from '../lib/types/Snapshot'
  import type { TaskRecord } from '../lib/types/TaskRecord'
  import Icon from './Icon.svelte'

  interface Props {
    task: TaskRecord
    /** The snapshot's tables the chips name things from: given apart, so the chips redraw only when
     * a table they read changed. */
    labels: Snapshot['labels']
    modules: Snapshot['modules']
    /** What Settings show on cards. */
    show: CardFields
    /** Its lane is a Done lane: finished work is never late. */
    done: boolean
    /** Where this browser is, for what is late. */
    today: string
    /** At most this many labels: a row of the List shows two. */
    most?: number
    /** Whether the item has notes shows too, as on a card. */
    notes?: boolean
  }

  let { task, labels, modules, show, done, today, most = Infinity, notes = false }: Props = $props()
  const tags = $derived(
    show.labels
      ? task.label_ids
          .flatMap((id) => labels[id] ?? [])
          .sort((a, b) => compareAscii(a.position, b.position) || compareAscii(a.id, b.id))
          .slice(0, most)
      : [],
  )
  const priority = $derived(show.priority && task.priority !== 'none')
  const due = $derived(show.due_date ? task.due_date : null)
  const module = $derived(show.module && task.module_id !== null ? modules[task.module_id] : undefined)
  const late = $derived(!done && due !== null && due < today)
  const hasNotes = $derived(notes && task.notes !== '')
</script>

<!-- A work item's chips, as Settings show them: priority, labels, due date, module, and (on a card)
     whether it has notes. -->
{#if priority || tags.length > 0 || due !== null || module !== undefined || hasNotes}
  <div class="props">
    {#if priority}
      <span
        class="chip pri"
        role="img"
        style:color={PRIORITY_MARKS[task.priority][1]}
        title={PRIORITY_TITLES[task.priority]}
        aria-label="{PRIORITY_TITLES[task.priority]} priority">{PRIORITY_MARKS[task.priority][0]}</span
      >
    {/if}
    {#each tags as tag (tag.id)}
      <span class="chip"><span class="dot" style:background={named(tag.color)}></span><bdi>{tag.name}</bdi></span>
    {/each}
    {#if due !== null}
      <span class={['chip', late && 'late']} title={late ? 'Overdue' : 'Due'}><Icon name="cal" />{shortDate(due)}</span>
    {/if}
    {#if module}<span class="chip" title="Module"><Icon name="folder" /><bdi>{module.name}</bdi></span>{/if}
    {#if hasNotes}
      <span class="chip" role="img" title="Has notes" aria-label="Has notes"><Icon name="doc" /></span>
    {/if}
  </div>
{/if}
