<script>
  import { onMount } from 'svelte'
  import { app, rawKeyFromPassword, toast } from '../lib/store.svelte.js'
  import { api } from '../lib/api.js'
  import { buildKeyMaterial, newRecoveryCode, wrapWithRecovery } from '../lib/crypto.js'
  import NewPassword from './NewPassword.svelte'
  import RecoveryCode from './RecoveryCode.svelte'
  import Modal from './Modal.svelte'
  import { applyTheme, getTheme, applyFontSize, getFontSize, FONT_MIN, FONT_MAX } from '../lib/ui.js'

  let current = $state('')
  let next = $state('')
  let pwForm
  let busy = $state(false)
  let error = $state('')
  let sessions = $state([])
  let audit = $state([])
  let recoveryPw = $state('')
  let newCode = $state('')
  let saved = $state(false)

  let theme = $state(getTheme())
  const setTheme = (t) => applyTheme((theme = t))
  let fontSize = $state(getFontSize())
  const setFontSize = (px) => (fontSize = applyFontSize(px))

  const fmt = (ts) => new Date(ts * 1000).toLocaleString()

  async function loadLists() {
    try {
      ;[sessions, audit] = await Promise.all([api('GET', '/api/sessions'), api('GET', '/api/audit')])
    } catch (e) {
      toast(e.message, 'error')
    }
  }
  onMount(loadLists)

  async function changePassword() {
    error = ''
    if (!pwForm.valid()) return (error = 'Fix the new password first.')
    busy = true
    try {
      const { authKey, raw } = await rawKeyFromPassword(current)
      const keys = await buildKeyMaterial(next, raw, null)
      raw.fill(0)
      await api('POST', '/api/me/password', { currentAuthKey: authKey, keys })
      app.protectedKey = keys.protectedKey
      current = next = ''
      toast('Password changed. Other devices were signed out.')
      loadLists()
    } catch (e) {
      error = e.message
    } finally {
      busy = false
    }
  }

  async function rotateRecovery() {
    busy = true
    try {
      const { authKey, raw } = await rawKeyFromPassword(recoveryPw)
      const code = newRecoveryCode()
      const recoveryKey = await wrapWithRecovery(code, raw)
      raw.fill(0)
      await api('POST', '/api/me/recovery', { currentAuthKey: authKey, recoveryKey })
      recoveryPw = ''
      saved = false
      newCode = code
    } catch (e) {
      toast(e.message, 'error')
    } finally {
      busy = false
    }
  }

  async function revoke(id) {
    await api('DELETE', `/api/sessions/${id}`).catch((e) => toast(e.message, 'error'))
    loadLists()
  }
</script>

<div class="stack" style="padding:8px 0;overflow:auto">
  <div class="card row">
    <h3 class="grow">Theme</h3>
    <div class="seg" role="group" aria-label="Theme">
      {#each [['system', 'System'], ['light', 'Light'], ['dark', 'Dark']] as [key, label]}
        <button class:on={theme === key} onclick={() => setTheme(key)}>{label}</button>
      {/each}
    </div>
  </div>
  <div class="card row">
    <h3 class="grow">Font size <span class="small muted">(this device only)</span></h3>
    <div class="row" style="gap:6px;flex-wrap:nowrap">
      <button class="btn icon" title="Smaller" aria-label="Smaller font" disabled={fontSize <= FONT_MIN} onclick={() => setFontSize(fontSize - 1)}>−</button>
      <span class="mono" style="min-width:3ch;text-align:center">{fontSize}</span>
      <button class="btn icon" title="Larger" aria-label="Larger font" disabled={fontSize >= FONT_MAX} onclick={() => setFontSize(fontSize + 1)}>+</button>
      <button class="btn sm" disabled={fontSize === 14} onclick={() => setFontSize(14)}>Reset</button>
    </div>
  </div>
  <div class="row" style="align-items:stretch">
    <form class="card stack grow" style="min-width:280px;max-width:420px" onsubmit={(e) => e.preventDefault()}>
      <h3>Change password</h3>
      <label>Current password <input type="password" bind:value={current} autocomplete="current-password" /></label>
      <NewPassword bind:this={pwForm} bind:password={next} />
      {#if error}<div class="error">{error}</div>{/if}
      <div><button class="btn primary" disabled={busy || !current} onclick={changePassword}>Change password</button></div>
    </form>
    <form class="card stack grow" style="min-width:280px;max-width:420px" onsubmit={(e) => e.preventDefault()}>
      <h3>Recovery code</h3>
      <p class="small muted">Lost your recovery code? Generate a new one. The old code stops working.</p>
      <label>Current password <input type="password" bind:value={recoveryPw} autocomplete="current-password" /></label>
      <div><button class="btn" disabled={busy || !recoveryPw} onclick={rotateRecovery}>New recovery code</button></div>
    </form>
  </div>

  <div class="card stack">
    <h3>Active sessions <span class="small muted">(max 5 devices)</span></h3>
    {#each sessions as s (s.id)}
      <div class="row small" style="border-bottom:1px solid var(--line);padding-bottom:6px">
        <div class="grow">
          <b>{s.device}</b> {#if s.current}<span class="chip">this device</span>{/if} {#if s.remember}<span class="chip">remembered</span>{/if}
          <div class="muted">{s.ip} · last used {fmt(s.lastUsedAt)} · expires {fmt(s.expiresAt)}</div>
        </div>
        {#if !s.current}<button class="btn sm danger" onclick={() => revoke(s.id)}>Sign out</button>{/if}
      </div>
    {/each}
  </div>

  <div class="card stack">
    <h3>Audit log {#if app.user.isRoot}<span class="small muted">(all users)</span>{/if}</h3>
    <div style="max-height:320px;overflow:auto">
      <table>
        <thead><tr><th>Time</th><th>User</th><th>Action</th><th>IP</th><th>Detail</th></tr></thead>
        <tbody>
          {#each audit as a}
            <tr style="cursor:default"><td class="small">{fmt(a.createdAt)}</td><td>{a.username}</td><td>{a.action}</td><td class="mono small">{a.ip}</td><td class="small muted">{a.detail}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  </div>
</div>

{#if newCode}
  <Modal title="New recovery code" narrow onclose={saved ? () => (newCode = '') : null}>
    <RecoveryCode code={newCode} bind:saved />
    {#snippet footer()}<button class="btn primary" disabled={!saved} onclick={() => (newCode = '')}>Done</button>{/snippet}
  </Modal>
{/if}
