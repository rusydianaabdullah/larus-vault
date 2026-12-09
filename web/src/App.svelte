<script>
  import { onMount } from 'svelte'
  import { app, boot, unlock, logout } from './lib/store.svelte.js'
  import Auth from './components/Auth.svelte'
  import TokenPage from './components/TokenPage.svelte'
  import Vaults from './components/Vaults.svelte'
  import Folders from './components/Folders.svelte'
  import Tools from './components/Tools.svelte'
  import Settings from './components/Settings.svelte'
  import Users from './components/Users.svelte'
  import Confirm from './components/Confirm.svelte'

  let hash = $state(location.hash)
  let tab = $state('vaults')
  let unlockPw = $state('')
  let unlockErr = $state('')
  let busy = $state(false)

  const tokenRoute = $derived(hash.match(/^#\/(invite|reset)\/([\w-]+)$/))
  const tabs = $derived([['vaults', 'Vaults'], ['folders', 'Folders'], ['tools', 'Tools'], ['settings', 'Settings'], ...(app.user?.isRoot ? [['users', 'Users']] : [])])

  onMount(() => {
    const onHash = () => (hash = location.hash)
    window.addEventListener('hashchange', onHash)
    boot()
    return () => window.removeEventListener('hashchange', onHash)
  })

  function leaveToken() {
    history.replaceState(null, '', '/')
    hash = ''
  }

  async function doUnlock() {
    busy = true
    unlockErr = ''
    try {
      await unlock(unlockPw)
      unlockPw = ''
    } catch (e) {
      unlockErr = e.message
    } finally {
      busy = false
    }
  }
</script>

{#if tokenRoute}
  <TokenPage kind={tokenRoute[1]} token={tokenRoute[2]} ondone={leaveToken} />
{:else if app.phase === 'loading'}
  <div style="flex:1;display:grid;place-items:center" class="muted">Loading…</div>
{:else if app.phase === 'login'}
  <Auth />
{:else if app.phase === 'unlock'}
  <div style="flex:1;display:grid;place-items:center;padding:16px">
    <form class="card stack" style="width:min(360px,100%)" onsubmit={(e) => { e.preventDefault(); doUnlock() }}>
      <h2>Unlock vault</h2>
      <div class="small muted">Signed in as <b>{app.user.username}</b>. Enter your password to decrypt.</div>
      <input type="password" bind:value={unlockPw} autocomplete="current-password" />
      {#if unlockErr}<div class="error">{unlockErr}</div>{/if}
      <button class="btn primary" disabled={busy || !unlockPw}>{busy ? 'Unlocking…' : 'Unlock'}</button>
      <button type="button" class="btn" onclick={logout}>Sign out</button>
    </form>
  </div>
{:else}
  <header class="topbar">
    <img src="/icon.svg" alt="" width="26" height="26" />
    <nav class="row" style="gap:2px;flex-wrap:nowrap;overflow-x:auto">
      {#each tabs as [key, label]}
        <button class="tab" class:active={tab === key} onclick={() => (tab = key)}>{label}</button>
      {/each}
    </nav>
    <span class="grow"></span>
    <span class="small muted hide-sm">{app.user.username}</span>
    <button class="btn sm" onclick={logout}>Sign out</button>
  </header>
  <main>
    {#if tab === 'vaults'}<Vaults />
    {:else if tab === 'folders'}<Folders />
    {:else if tab === 'tools'}<Tools />
    {:else if tab === 'settings'}<Settings />
    {:else if tab === 'users'}<Users />{/if}
  </main>
{/if}

<Confirm />
{#if app.toast}<div class="toast {app.toast.kind}">{app.toast.message}</div>{/if}

<style>
  .topbar { flex: none; display: flex; align-items: center; gap: 10px; padding: 8px 12px; padding-top: calc(8px + env(safe-area-inset-top)); background: var(--panel); border-bottom: 1px solid var(--line); }
  .tab { background: none; border: none; padding: 6px 10px; border-radius: 6px; cursor: pointer; color: var(--muted); }
  .tab.active { color: var(--text); background: var(--panel2); font-weight: 600; }
  main > :global(*) { min-height: 0; flex-shrink: 1; }
  main { flex: 1; min-height: 0; display: flex; flex-direction: column; padding: 0 12px calc(12px + env(safe-area-inset-bottom)); }
</style>
