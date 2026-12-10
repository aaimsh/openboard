<script lang="ts">
  // What `@` offers (the prototype's .sugg list, M4's picker), above the text it writes into, or
  // under it near the top of a sheet: people, then work items. The text keeps the keyboard and names
  // the chosen option (aria-activedescendant, ids `<id>-<n>`); a click picks without taking the
  // keyboard from it.
  import type { Picker } from '../lib/mention-picker'
  import { refFor } from '../lib/state/query'
  import type { Snapshot } from '../lib/types/Snapshot'
  import Avatar from './Avatar.svelte'
  import KindIcon from './KindIcon.svelte'

  interface Props {
    snap: Snapshot
    picker: Picker
    /** The list's id, which the text names in aria-controls. */
    id: string
    /** Under the text, lined up with its start (a work item's notes, which have the title above). */
    below?: boolean
    onpick: (index: number) => void
  }

  let { snap, picker, id, below = false, onpick }: Props = $props()

  const groups = $derived.by(() => {
    const people: number[] = []
    const tasks: number[] = []
    picker.items.forEach((item, n) => (item.kind === 'person' ? people : tasks).push(n))
    return [
      { title: 'People', items: people },
      { title: 'Work items', items: tasks },
    ].filter((g) => g.items.length > 0)
  })
</script>

<div class={['sugg', below && 'below']} {id} role="listbox" aria-label="Mentions">
  {#each groups as group (group.title)}
    <div role="group" aria-label={group.title}>
      <div class="g" aria-hidden="true">{group.title}</div>
      {#each group.items as n (n)}
        {@const item = picker.items[n]!}
        <div
          class={['o', n === picker.selected && 'on']}
          id="{id}-{n}"
          role="option"
          aria-selected={n === picker.selected}
          tabindex="-1"
          onmousedown={(e) => e.preventDefault()}
          onclick={() => onpick(n)}
          onkeydown={() => {}}
        >
          {#if item.kind === 'person'}
            {@const person = Object.hasOwn(snap.people, item.id) ? snap.people[item.id] : undefined}
            {#if person !== undefined}
              <Avatar name={person.name} color={person.color} beside />
              <span class="t line" dir="auto">{person.name}</span>
            {/if}
          {:else}
            {@const task = Object.hasOwn(snap.tasks, item.id) ? snap.tasks[item.id] : undefined}
            {@const project = task === undefined ? undefined : snap.projects[task.project_id]}
            {#if task !== undefined && project !== undefined}
              <KindIcon kind={task.kind} />
              <span class="mono faint">{refFor(project.key, task.number)}</span>
              <span class="t line" dir="auto">{task.title}</span>
            {/if}
          {/if}
        </div>
      {/each}
    </div>
  {/each}
</div>

<style>
  /* The prototype's, with its buttons as options. */
  .sugg {
    position: absolute;
    bottom: 100%;
    inset-inline-start: 20px;
    z-index: 40;
    width: min(380px, calc(100% - 40px));
    max-height: 320px;
    overflow: auto;
    background: var(--bg);
    box-shadow: var(--shadow);
    border-radius: 8px;
    padding: 4px;
  }
  .below {
    top: calc(100% + 4px);
    bottom: auto;
    inset-inline-start: 0;
    width: min(380px, 100%);
  }
  .g {
    font-size: 11px;
    font-weight: 600;
    color: var(--faint);
    padding: 6px 8px 2px;
  }
  .o {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 5px 8px;
    border-radius: 6px;
    cursor: pointer;
  }
  .o:hover,
  .o.on {
    background: var(--sel);
  }
  /* As the palette's: a title in its own direction, lined up with the others, its beginning kept. */
  .t {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    unicode-bidi: plaintext;
  }
</style>
