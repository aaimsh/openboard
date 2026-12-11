<script lang="ts">
  import { action, PAGE_MENUS, type ActionContext, type ActionId } from '../lib/actions'
  import { grain } from '../lib/grain.svelte'
  import { ariaShortcuts, IS_MAC } from '../lib/keys'
  import { tintedGreys, type PageTint } from '../lib/look'
  import { workspacePath } from '../lib/route'
  import { isStaff } from '../lib/people'
  import { pageRows } from '../lib/page'
  import { connection } from '../lib/shell'
  import { canMakeChannels, channelTitle, dmOther, sidebar, unread } from '../lib/state/chat'
  import { canCreate } from '../lib/state/docs'
  import { activeCount, assignedToMe, me as meIn, openInvites, pinned, projects } from '../lib/state/query'
  import { REFUSALS, type Conn } from '../lib/state/store'
  import { timeAt } from '../lib/state/time'
  import type { ChannelRecord } from '../lib/types/ChannelRecord'
  import type { Snapshot } from '../lib/types/Snapshot'
  import type { User } from '../lib/types/User'
  import type { WorkspaceRef } from '../lib/types/WorkspaceRef'
  import { pathOf, type Place, type View } from '../lib/view'
  import Avatar from './Avatar.svelte'
  import Icon from './Icon.svelte'
  import Keys from './Keys.svelte'
  import Menu from './Menu.svelte'
  import ProjectGlyph from './ProjectGlyph.svelte'

  interface Props {
    /** Null until the workspace is loaded: then only the workspace and the person show. */
    snap: Snapshot | null
    user: User
    workspace: WorkspaceRef
    conn: Conn
    view: View
    /** The project on screen. */
    project: string | null
    /** The channel on screen. */
    channel: string | null
    /** The page on screen. */
    page: string | null
    /** Whether someone is online now. */
    online: (user: string) => boolean
    /** The clock, which closes invites as they expire. */
    now: Date
    /** Something is open over the page: the sidebar can't be used meanwhile. */
    inert?: boolean
    /** What the workspace menu's actions act on; null until the workspace is loaded. */
    context: ActionContext | null
    /** The theme of the project on screen, when Settings say it tints the sidebar. */
    tint?: PageTint['side']
    onaction: (id: ActionId) => void
    onNewProject: () => void
    /** Makes a workspace page. */
    onNewPage: () => void
    onSignOut: () => void
  }

  let {
    snap,
    user,
    workspace,
    conn,
    view,
    project,
    channel,
    page,
    online,
    now,
    inert = false,
    context,
    tint = null,
    onaction,
    onNewProject,
    onNewPage,
    onSignOut,
  }: Props = $props()
  // Over a theme, grey text and lines are the text color, partly transparent.
  const GREYS = Object.entries(tintedGreys())
    .map(([name, value]) => `${name}:${value}`)
    .join(';')
  const grainTile = $derived(tint !== null && tint.grain > 0 ? grain.url(tint.dark) : null)
  const search = action('search')
  // What the snapshot says wins: names and roles change while the page is open.
  const person = $derived((snap && meIn(snap)) ?? { ...user, role: workspace.role })
  const name = $derived(snap?.workspace.name ?? workspace.name)
  const [active, archived] = $derived(snap === null ? [[], []] : projects(snap))
  const [channels, dms] = $derived(snap === null ? [[], []] : sidebar(snap))
  // The workspace's pages; a project's are in its Docs tab.
  const pages = $derived(snap === null ? [] : pageRows(snap, null))
  const href = (to: Place) => workspacePath(workspace.slug, ...pathOf(to))
  const board = (key: string) => href({ kind: 'project', key, tab: 'board' })
  const current = (on: boolean) => (on ? 'page' : undefined)
  const ICONS = {
    home: 'home',
    assigned: 'user',
    pinned: 'pin',
    members: 'users',
    invites: 'mail',
    audit: 'shield',
  } as const
</script>

<nav
  class="side"
  aria-label="Workspace"
  {inert}
  style={tint === null ? undefined : GREYS}
  style:color-scheme={tint === null ? undefined : tint.dark ? 'dark' : 'light'}
  style:background-image={tint?.background}
  style:--grain={grainTile === null ? undefined : `url(${grainTile})`}
  style:--grain-o={tint?.grain}
>
  <!-- The workspace's name opens the workspace menu: every action of the page, in the Mac app's
       menus, with its shortcut. -->
  <div class="ws">
    <Menu {context} menus={PAGE_MENUS} look="wsb" onrun={onaction}>
      <span class="logo" aria-hidden="true">{[...name.trim()][0]?.toUpperCase()}</span><b class="line" dir="auto"
        >{name}</b
      ><Icon name="chev" />
    </Menu>
    <!-- How the app looks and works in this browser, beside the workspace's name as in the Mac app. -->
    <a
      class="x"
      href={href({ kind: 'settings' })}
      title="Settings"
      aria-label="Settings"
      aria-current={current(view.kind === 'settings')}><Icon name="settings" /></a
    >
  </div>
  {#if snap !== null}
    <button
      type="button"
      class="search"
      aria-keyshortcuts={ariaShortcuts(search.keys, IS_MAC)}
      onclick={() => onaction(search.id)}
      ><Icon name="search" /><span class="t">Search</span><Keys keys={search.keys[0]!} /></button
    >
  {/if}
  <div class="nav">
    {#if snap !== null}
      {@render item('home', 'Home', null)}
      {@render item('assigned', 'Assigned to me', assignedToMe(snap).length)}
      {@render item('pinned', 'Pinned', pinned(snap).length)}
      <div class="sec">
        <span id="projects-title">Projects</span>
        {#if person.role !== 'guest'}
          <button
            type="button"
            title={conn === 'live' ? 'New project' : REFUSALS.offline}
            aria-label="New project"
            disabled={conn !== 'live'}
            onclick={onNewProject}><Icon name="plus" /></button
          >
        {/if}
      </div>
      {#if active.length + archived.length === 0}
        <div class="note">No projects you can see.</div>
      {:else}
        <ul class="plain" aria-labelledby="projects-title">
          {#each active as p (p.id)}
            <li>
              <a class={['it', p.id === project && 'on']} href={board(p.key)} aria-current={current(p.id === project)}>
                <ProjectGlyph project={p} />
                <span class="t line" dir="auto">{p.name}</span>
                {#if p.visibility === 'private'}
                  <span class="lock" role="img" title="Private" aria-label="Private"><Icon name="lock" /></span>
                {/if}
              </a>
            </li>
          {/each}
          {#each archived as p (p.id)}
            <li>
              <a class={['it', 'gone', p.id === project && 'on']} href={board(p.key)} aria-current={current(p.id === project)}>
                <Icon name="archive" />
                <span class="t line" dir="auto">{p.name}</span>
                <span class="cnt">archived</span>
              </a>
            </li>
          {/each}
        </ul>
      {/if}
      <div class="sec">
        <span id="channels-title">Channels</span>
        {#if canMakeChannels(snap)}
          <button
            type="button"
            title={conn === 'live' ? 'New channel' : REFUSALS.offline}
            aria-label="New channel"
            disabled={conn !== 'live'}
            onclick={() => onaction('new-channel')}><Icon name="plus" /></button
          >
        {/if}
      </div>
      {#if channels.length > 0}
        <ul class="plain" aria-labelledby="channels-title">
          {#each channels as c (c.id)}
            <li>{@render channelItem(snap, c)}</li>
          {/each}
        </ul>
      {/if}
      <!-- Opens offline too: a direct message there already opens. -->
      <div class="sec">
        <span id="dms-title">Direct messages</span>
        <button type="button" title="New message" aria-label="New message" onclick={() => onaction('new-dm')}
          ><Icon name="plus" /></button
        >
      </div>
      {#if dms.length === 0}
        <div class="note">None yet.</div>
      {:else}
        <ul class="plain" aria-labelledby="dms-title">
          {#each dms as c (c.id)}
            <li>{@render channelItem(snap, c)}</li>
          {/each}
        </ul>
      {/if}
      <!-- The workspace's pages as a tree, archived ones after them, dimmed (as the Mac app's). -->
      <div class="sec">
        <span id="docs-title">Docs</span>
        {#if canCreate(snap, null, null)}
          <button
            type="button"
            title={conn === 'live' ? 'New page' : REFUSALS.offline}
            aria-label="New page"
            disabled={conn !== 'live'}
            onclick={onNewPage}><Icon name="plus" /></button
          >
        {/if}
      </div>
      {#if pages.length === 0}
        <div class="note">
          {person.role === 'guest'
            ? 'Workspace pages are for members. Your project pages are in each project.'
            : 'No pages yet.'}
        </div>
      {:else}
        <ul class="plain" aria-labelledby="docs-title">
          {#each pages as [depth, d] (d.id)}
            {@const on = d.id === page}
            {@const gone = d.archived_at !== null}
            <li>
              <a
                class={['it', gone && 'gone', on && 'on']}
                style:padding-inline-start="{8 + depth * 14}px"
                href={href({ kind: 'doc', id: d.id })}
                aria-current={current(on)}
              >
                <Icon name="doc" />
                <span class="t line" dir="auto">{d.title}</span>
                {#if gone}<span class="cnt">archived</span>{/if}
              </a>
            </li>
          {/each}
        </ul>
      {/if}
      {#if isStaff(snap)}
        <div class="sec">Workspace</div>
        {@render item('members', 'Members', activeCount(snap))}
        {@render item('invites', 'Invites', openInvites(snap, timeAt(now.getTime())).length)}
        {@render item('audit', 'Audit log', null)}
      {/if}
    {/if}
  </div>
  <div class="me">
    <Avatar name={person.name} color={person.color} beside />
    <span class="t">
      <bdi>{person.name}</bdi>
      <small><span class={['pres', conn === 'live' && 'on']}></span> {connection(conn)} · {person.role}</small>
    </span>
    <a
      class="x"
      href={href({ kind: 'account' })}
      title="Account"
      aria-label="Account"
      aria-current={current(view.kind === 'account')}><Icon name="user" /></a
    >
    <button type="button" class="x" title="Sign out" aria-label="Sign out" onclick={onSignOut}><Icon name="out" /></button>
  </div>
</nav>

<!-- A channel or direct message: bold while it has unread messages, with their count, or the count
     of those that mention the person (red, with @). A direct message shows whether the other person
     is online. -->
{#snippet channelItem(snap: Snapshot, c: ChannelRecord)}
  {@const [unreadCount, mentionCount] = unread(snap, c.id)}
  {@const on = c.id === channel}
  <a
    class={['it', on && 'on', unreadCount > 0 && 'unread']}
    href={href({ kind: 'channel', id: c.id })}
    aria-current={current(on)}
  >
    {#if c.kind === 'dm'}
      {@const other = dmOther(snap, c.id)}
      {@const presence = other !== undefined && !other.deactivated && online(other.id) ? 'Online' : 'Offline'}
      <span class={['pres', presence === 'Online' && 'on']} role="img" title={presence} aria-label={presence}></span>
    {:else if c.kind === 'private'}
      <span class="mark" role="img" title="Private" aria-label="Private"><Icon name="lock" /></span>
    {:else}
      <span class="mark"><Icon name="hash" /></span>
    {/if}
    <span class="t line" dir="auto">{channelTitle(snap, c)}</span>
    {#if mentionCount > 0}
      {@const label = `${mentionCount} unread mentioning you`}
      <span class="badge m" role="img" title={label} aria-label={label}>@{mentionCount}</span>
    {:else if unreadCount > 0}
      <span class="badge" role="img" title="{unreadCount} unread" aria-label="{unreadCount} unread">{unreadCount}</span>
    {/if}
  </a>
{/snippet}

{#snippet item(kind: keyof typeof ICONS, title: string, count: number | null)}
  <a class={['it', view.kind === kind && 'on']} href={href({ kind })} aria-current={current(view.kind === kind)}>
    <Icon name={ICONS[kind]} />
    <span class="t">{title}</span>
    {#if count !== null}<span class="cnt">{count}</span>{/if}
  </a>
{/snippet}
