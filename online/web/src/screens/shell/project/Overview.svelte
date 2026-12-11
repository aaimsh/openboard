<script lang="ts">
  import { named } from '../../../lib/colors'
  import { PATHS } from '../../../lib/icons'
  import { filters } from '../../../lib/filters.svelte'
  import { glyphColors } from '../../../lib/look'
  import { OVERVIEW_ICONS as ICONS, PROGRESS_TITLES, progressParts, share } from '../../../lib/overview'
  import { inAppTarget, workspacePath } from '../../../lib/route'
  import { shellContext } from '../../../lib/shell-context'
  import { overview, type Filter } from '../../../lib/state/query'
  import { REFUSALS } from '../../../lib/state/store'
  import { modulePin } from '../../../lib/structure'
  import { themePreview } from '../../../lib/theme-preview.svelte'
  import type { ProjectRecord } from '../../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../../lib/types/Snapshot'
  import type { TaskRecord } from '../../../lib/types/TaskRecord'
  import { pathOf, type Tab } from '../../../lib/view'
  import Avatar from '../../../parts/Avatar.svelte'
  import Icon from '../../../parts/Icon.svelte'
  import TaskRow from '../../../parts/TaskRow.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    slug: string
    today: string
    /** The person can edit the project: the empty Labels and Modules cards offer to make some. */
    canEdit: boolean
    /** The page is live: pins can change now. */
    live: boolean
  }

  let { snap, project, slug, today, canEdit, live }: Props = $props()
  const shell = shellContext()
  const id = $props.id()
  const o = $derived(overview(snap, project.id, today))
  const parts = $derived(progressParts(o))
  // Its theme's first color (the theme editor's, while it is open).
  const color = $derived(glyphColors(project, themePreview.themeOf(project))[0])
  const offline = $derived(live ? undefined : REFUSALS.offline)

  function tabHref(tab: Tab): string {
    return workspacePath(slug, ...pathOf({ kind: 'project', key: project.key, tab }))
  }

  /** A label's or module's row opens the board filtered by it: on a click the page follows here
   * (not one that opens a new tab). */
  function filtered(e: MouseEvent, filter: Filter) {
    const link = e.currentTarget as HTMLAnchorElement
    const here = { href: link.href, target: link.target, download: false }
    if (inAppTarget(e, here, location.origin) !== null) filters.set(project.id, filter)
  }
</script>

<!-- A project's Overview (the Mac app's, M6, with the prototype's description, Per lane and Open
     work per person): its numbers, progress by status, what is due soon and what was finished
     last, each lane, open work per person, and each label's and module's done of all. -->
<div class="body">
  <div class="pad overview">
    {#if project.notes.trim() === ''}
      <p class="about muted">No description.</p>
    {:else}
      <p class="about" dir="auto">{project.notes}</p>
    {/if}

    <dl class="stats">
      {@render stat('Open', ICONS.open, 'var(--mute)', o.open)}
      {@render stat('In progress', ICONS.doing, 'var(--warn)', o.inProgress)}
      {@render stat('Overdue', ICONS.overdue, 'var(--red)', o.overdue)}
      {@render stat('Done', ICONS.done, 'var(--ok)', o.done)}
    </dl>

    <section class="card2" aria-labelledby="{id}-progress">
      <h3 id="{id}-progress"><Icon path={ICONS.chart} /> Progress</h3>
      <div class="parts">
        {#each parts as part (part.status)}<i class="st-{part.status}" style:width="{part.share * 100}%"></i>{/each}
      </div>
      <div class="legend">
        {#each o.byStatus as [status, n] (status)}
          <span><i class="dot st-{status}"></i>{PROGRESS_TITLES[status]} {n}</span>
        {/each}
        <b class="pct">{o.percentDone}% done</b>
      </div>
    </section>

    <div class="grid2">
      {@render tasks('Due soon', PATHS.cal, o.dueSoon, 'Nothing due in the next 7 days.')}
      {@render tasks('Recently completed', ICONS.done, o.recentlyCompleted, 'Nothing finished yet.')}
    </div>

    <div class="grid2">
      <section class="card2" aria-labelledby="{id}-lanes">
        <h3 id="{id}-lanes"><Icon name="board" /> Per lane</h3>
        <ul class="plain">
          {#each o.perLane as [lane, n] (lane.id)}
            <li class="prog">
              <span class="row"><span class="t line" dir="auto">{lane.name}</span><span class="n">{n}</span></span>
              <span class="bar"><i style:width="{share(n, o.total) * 100}%" style:background={color}></i></span>
            </li>
          {/each}
        </ul>
      </section>
      <section class="card2" aria-labelledby="{id}-people">
        <h3 id="{id}-people"><Icon name="users" /> Open work per person</h3>
        <ul class="plain">
          {#each o.perPerson as [person, n] (person.id)}
            <li class="person">
              <Avatar name={person.name} color={person.color} off={person.deactivated} beside />
              <span class="t line" dir="auto">{person.name}</span>
              <span class="cnt">{n}</span>
            </li>
          {/each}
        </ul>
        <p class="note">Only people who can edit this project can be assigned.</p>
      </section>
    </div>

    <div class="grid2">
      <section class="card2" aria-labelledby="{id}-labels">
        <h3 id="{id}-labels"><Icon path={ICONS.tag} /> Labels</h3>
        {#if o.labels.length === 0}
          {@render none('No labels yet.', 'Add Labels…')}
        {:else}
          <ul class="plain">
            {#each o.labels as [label, done, all] (label.id)}
              <li class="linked">
                {@render progress(label.name, done, all, { label: label.id }, named(label.color))}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      <section class="card2" aria-labelledby="{id}-modules">
        <h3 id="{id}-modules"><Icon name="folder" /> Modules</h3>
        {#if o.modules.length === 0}
          {@render none('No modules yet.', 'New Module…')}
        {:else}
          <ul class="plain">
            {#each o.modules as [module, done, all] (module.id)}
              {@const pin = modulePin(snap, module)}
              <li class="linked">
                {@render progress(module.name, done, all, { module: module.id }, null)}
                <!-- Pinning stays on the Overview; the row beside it opens the board. -->
                <button
                  type="button"
                  class="btn s"
                  disabled={!live || !pin.ready}
                  title={offline}
                  aria-label="{pin.pinned ? 'Unpin' : 'Pin'} {module.name}"
                  onclick={() => shell.change(pin.op)}>{pin.pinned ? 'Unpin' : 'Pin'}</button
                >
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    </div>
  </div>
</div>

{#snippet stat(title: string, icon: string, tint: string, n: number)}
  <div class="stat">
    <dt style:color={tint}><Icon path={icon} /> {title}</dt>
    <dd>{n}</dd>
  </div>
{/snippet}

{#snippet tasks(title: string, icon: string, list: TaskRecord[], empty: string)}
  <section class="card2" aria-label={title}>
    <h3><Icon path={icon} /> {title}</h3>
    {#each list as task (task.id)}
      <TaskRow {snap} {task} {today} />
    {:else}
      <p class="note">{empty}</p>
    {/each}
  </section>
{/snippet}

<!-- A label's or module's name, its done of all and a bar: the board, filtered by it. -->
{#snippet progress(name: string, done: number, all: number, filter: Filter, dot: string | null)}
  <a class="open" href={tabHref('board')} onclick={(e) => filtered(e, filter)}>
    <span class="row">
      {#if dot !== null}<span class="dot" style:background={dot}></span>{/if}
      <span class="t line" dir="auto">{name}</span>
      <span class="n">{done}/{all}</span>
    </span>
    <span class="bar"><i style:width="{share(done, all) * 100}%" style:background="var(--ok)"></i></span>
  </a>
{/snippet}

<!-- An empty card says so, and offers people who can edit the project to make some. -->
{#snippet none(text: string, action: string)}
  <div class="none">
    <p class="note">{text}</p>
    {#if canEdit}<a class="btn s" href={tabHref('labels')}>{action}</a>{/if}
  </div>
{/snippet}

<style>
  .overview {
    max-width: 1100px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .about {
    margin: 0;
    white-space: pre-line;
    unicode-bidi: plaintext;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 12px;
    margin: 0;
  }
  .stat {
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--panel);
    padding: 12px 14px;
  }
  .stat dt {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 500;
  }
  .stat dd {
    margin: 4px 0 0;
    font-size: 26px;
    font-weight: 600;
    line-height: 1.2;
  }
  .parts {
    display: flex;
    gap: 2px;
    height: 10px;
    border-radius: 5px;
    overflow: hidden;
    background: var(--line);
  }
  .parts i {
    display: block;
    height: 100%;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 16px;
    margin-top: 10px;
    font-size: 12px;
    color: var(--mute);
  }
  .legend span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .pct {
    margin-inline-start: auto;
    color: var(--ink);
  }
  .st-done {
    background: var(--ok);
  }
  .st-doing {
    background: var(--warn);
  }
  .st-todo {
    background: #868e96;
  }
  .st-backlog {
    background: rgb(134 142 150 / 0.5);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
  }
  .prog {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px;
    font-size: 13px;
  }
  .linked {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .open {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 4px;
    border-radius: 6px;
    color: inherit;
    text-decoration: none;
  }
  .open:hover {
    background: var(--hover);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .row .t {
    flex: 1;
  }
  .row .n {
    color: var(--mute);
    font-size: 12px;
  }
  .bar {
    display: block;
  }
  .person {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px;
    font-size: 13px;
  }
  .person .t {
    flex: 1;
  }
  .none {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .none .note {
    flex: 1;
    margin: 0;
  }
</style>
