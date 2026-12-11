<script lang="ts">
  import { api, ApiError } from './lib/api'
  import type { Back, Meta } from './lib/auth'
  import type { Me } from './lib/me'
  import { applyLook, prefs } from './lib/prefs.svelte'
  import { parseRoute, workspacePath } from './lib/route'
  import { followAddresses, go, here } from './lib/router.svelte'
  import { SETTINGS_KEY } from './lib/settings'
  import Toasts from './parts/Toasts.svelte'
  import Join from './screens/Join.svelte'
  import Link from './screens/Link.svelte'
  import NotFound from './screens/NotFound.svelte'
  import Reset from './screens/Reset.svelte'
  import Setup from './screens/Setup.svelte'
  import Shell from './screens/Shell.svelte'
  import SignIn from './screens/SignIn.svelte'

  /** What sign-in says when the server ended the session (M2's wording). */
  const SIGNED_OUT =
    'You were signed out: your session ended or your account was deactivated. Sign in again to continue.'
  /** The server's answer to signing in without a workspace (`service::auth::login`). */
  const DEACTIVATED = 'This account is deactivated. Ask an admin.'

  let me = $state<Me | null>(null)
  let checking = $state(true)
  let problem = $state('')
  let notice = $state('')
  let setUp = $state<boolean | null>(null)

  const route = $derived(parseRoute(here.path, here.hash))
  const home = $derived(me?.workspaces[0] ?? null)
  const back = $derived<Back>(
    home === null
      ? { href: '/', label: 'Back to sign in' }
      : { href: workspacePath(home.slug), label: `Back to ${home.name}` },
  )

  $effect(() => followAddresses())

  // Light or dark and the accent color as this browser's Settings say, on every screen.
  $effect(() => applyLook(document.documentElement, prefs.now))
  // Settings changed in another tab of this browser show here too.
  $effect(() => {
    const changed = (e: StorageEvent) => {
      if (e.key === SETTINGS_KEY || e.key === null) prefs.reread()
    }
    addEventListener('storage', changed)
    return () => removeEventListener('storage', changed)
  })

  async function load() {
    try {
      const answer = await api<Me>('GET', '/me')
      if (answer.workspaces.length > 0) {
        me = answer
        setUp = true
      } else {
        problem = DEACTIVATED
      }
    } catch (e) {
      if (!(e instanceof ApiError && e.signedOut)) {
        problem = e instanceof Error ? e.message : String(e)
        return
      }
      try {
        setUp = (await api<Meta>('GET', '/meta')).set_up
      } catch {
        setUp = null
      }
      // A new server opens on setup: nobody can sign in before it.
      if (setUp === false && (route.screen === 'sign-in' || route.screen === 'workspace')) {
        go('/setup', { replace: true })
      }
    } finally {
      checking = false
    }
  }

  load()

  // Signed in, the app's own address opens the workspace.
  $effect(() => {
    if (me !== null && home !== null && route.screen === 'sign-in') go(workspacePath(home.slug), { replace: true })
  })

  // The notice is for sign-in, where the session ended; another screen ends it.
  $effect(() => {
    if (route.screen !== 'sign-in' && route.screen !== 'workspace') notice = ''
  })

  function signedIn(signed: Me) {
    me = signed
    setUp = true
    problem = ''
    notice = ''
  }

  /** Signed in from a setup, invite or reset screen: the workspace takes the place of that
   * address, so Back doesn't return to a used link. */
  function signedInFromLink(signed: Me) {
    signedIn(signed)
    const first = signed.workspaces[0]
    go(first === undefined ? '/' : workspacePath(first.slug), { replace: true })
  }

  function signedOut(ended: boolean) {
    me = null
    notice = ended ? SIGNED_OUT : ''
    // Signing out leaves the workspace's address; a session that ended keeps it, to sign in again.
    if (!ended) go('/', { replace: true })
  }
</script>

{#if checking}
  <!-- Asking the server who is signed in takes a moment; nothing flashes meanwhile. -->
{:else if route.screen === 'setup'}
  <Setup {setUp} {back} onSignedIn={signedInFromLink} />
{:else if route.screen === 'link'}
  <Link {back} />
{:else if route.screen === 'join'}
  {#key route.token}
    <Join token={route.token} {back} onSignedIn={signedInFromLink} />
  {/key}
{:else if route.screen === 'reset'}
  {#key route.token}
    <Reset token={route.token} {back} onSignedIn={signedInFromLink} />
  {/key}
{:else if route.screen === 'not-found'}
  <NotFound {back} />
{:else if me === null}
  <SignIn {problem} {notice} {setUp} onSignedIn={signedIn} />
{:else if route.screen === 'workspace'}
  {@const workspace = me.workspaces.find((w) => w.slug === route.slug)}
  {#if workspace === undefined}
    <NotFound {back} />
  {:else}
    {#key workspace.id}
      <Shell {me} {workspace} path={route.path} search={here.search} onSignedOut={signedOut} />
    {/key}
  {/if}
{/if}
<Toasts />
