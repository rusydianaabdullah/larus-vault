<script>
  // Handles both invite links (#/invite/TOKEN) and password reset links (#/reset/TOKEN).
  import { onMount } from 'svelte'
  import { publicApi } from '../lib/api.js'
  import { buildKeyMaterial, newRecoveryCode, randomBytes, unwrapWithRecovery, wrapWithRecovery } from '../lib/crypto.js'
  import { toast } from '../lib/store.svelte.js'
  import NewPassword from './NewPassword.svelte'
  import RecoveryCode from './RecoveryCode.svelte'

  let { kind, token, ondone } = $props()
  let info = $state(null)
  let error = $state('')
  let busy = $state(false)
  let password = $state('')
  let oldCode = $state('')
  let lostCode = $state(false)
  let step = $state('password')
  let newCode = $state('')
  let saved = $state(false)
  let pwForm

  onMount(async () => {
    try {
      info = await publicApi('POST', '/api/auth/token/info', { token })
    } catch (e) {
      error = e.message
    }
  })

  async function next() {
    error = ''
    if (!pwForm.valid()) return (error = 'Fix the password first.')
    if (kind === 'reset' && !lostCode) {
      busy = true
      try {
        const raw = await unwrapWithRecovery(oldCode, info.recoveryKey)
        const keys = await buildKeyMaterial(password, raw, null)
        keys.recoveryKey = await wrapWithRecovery(oldCode, raw)
        raw.fill(0)
        await publicApi('POST', '/api/auth/token/complete', { token, wipe: false, keys })
        toast('Password reset. Your vault is intact. Please sign in.')
        ondone()
      } catch (e) {
        error = e.message.includes('operation') || e.name === 'OperationError' ? 'Recovery code is wrong.' : e.message
      } finally {
        busy = false
      }
      return
    }
    newCode = newRecoveryCode()
    step = 'recovery'
  }

  async function finishFresh() {
    busy = true
    error = ''
    try {
      const raw = randomBytes(32)
      const keys = await buildKeyMaterial(password, raw, newCode)
      raw.fill(0)
      await publicApi('POST', '/api/auth/token/complete', { token, wipe: kind === 'reset', keys })
      toast('Password set. Please sign in.')
      ondone()
    } catch (e) {
      error = e.message
    } finally {
      busy = false
    }
  }
</script>

<div style="flex:1;display:grid;place-items:center;padding:16px;overflow:auto">
  <form class="card stack" style="width:min(400px,100%)" onsubmit={(e) => e.preventDefault()}>
    <h2>{kind === 'invite' ? 'Set up your account' : 'Reset password'}</h2>
    {#if !info}
      {#if error}<div class="error">{error}</div>{:else}<div class="muted">Checking link…</div>{/if}
      <a class="small" href="#/" onclick={ondone}>Back to sign in</a>
    {:else if step === 'password'}
      <div class="muted small">Account: <b>{info.username}</b></div>
      <NewPassword bind:this={pwForm} bind:password />
      {#if kind === 'reset'}
        {#if !lostCode}
          <label>Recovery code <input bind:value={oldCode} class="mono" autocapitalize="characters" placeholder="XXXX-XXXX-…" /></label>
        {/if}
        <label class="check"><input type="checkbox" bind:checked={lostCode} /> I lost my recovery code</label>
        {#if lostCode}<div class="error">Without the recovery code, your existing vault data and folders are <b>permanently deleted</b> and you start empty.</div>{/if}
      {/if}
      {#if error}<div class="error">{error}</div>{/if}
      <button class="btn primary" class:danger={lostCode} disabled={busy} onclick={next}>{busy ? 'Working…' : 'Continue'}</button>
    {:else}
      <RecoveryCode code={newCode} bind:saved />
      {#if error}<div class="error">{error}</div>{/if}
      <button class="btn primary" disabled={!saved || busy} onclick={finishFresh}>{busy ? 'Saving…' : 'Finish'}</button>
    {/if}
  </form>
</div>
