<script>
  import { app, login, toast } from '../lib/store.svelte.js'
  import { publicApi } from '../lib/api.js'
  import { buildKeyMaterial, newRecoveryCode, randomBytes } from '../lib/crypto.js'
  import NewPassword from './NewPassword.svelte'
  import RecoveryCode from './RecoveryCode.svelte'

  let mode = $state(app.needsSetup ? 'setup' : 'login')
  let username = $state('')
  let password = $state('')
  let remember = $state(false)
  let setupCode = $state('')
  let newPw = $state('')
  let recovery = $state('')
  let saved = $state(false)
  let busy = $state(false)
  let error = $state('')
  let pwForm

  async function run(fn) {
    busy = true
    error = ''
    try {
      await fn()
    } catch (e) {
      error = e.message
    } finally {
      busy = false
    }
  }

  const doLogin = () => run(() => login(username.trim(), password, remember))

  const doForgot = () =>
    run(async () => {
      const res = await publicApi('POST', '/api/auth/forgot', { username: username.trim() })
      toast(res.message)
      mode = 'login'
    })

  function toRecovery() {
    error = ''
    if (!username.trim() || !setupCode.trim()) return (error = 'Username and setup code are required.')
    if (!pwForm.valid()) return (error = 'Fix the password first.')
    recovery = newRecoveryCode()
    mode = 'setup-recovery'
  }

  const doSetup = () =>
    run(async () => {
      const raw = randomBytes(32)
      const keys = await buildKeyMaterial(newPw, raw, recovery)
      raw.fill(0)
      await publicApi('POST', '/api/auth/setup', { code: setupCode, username: username.trim(), keys })
      app.needsSetup = false
      await login(username.trim(), newPw, false)
    })
</script>

<div style="flex:1;display:grid;place-items:center;padding:16px;overflow:auto">
  <form class="card stack" style="width:min(380px,100%)" onsubmit={(e) => e.preventDefault()}>
    <div class="row"><img src="/icon.svg" alt="" width="32" height="32" /><h2>Larus Vault</h2></div>

    {#if mode === 'login'}
      <label>Username <input bind:value={username} autocomplete="username" autocapitalize="off" /></label>
      <label>Password <input type="password" bind:value={password} autocomplete="current-password" /></label>
      <label class="check"><input type="checkbox" bind:checked={remember} /> Keep me signed in for 3 days</label>
      {#if error}<div class="error">{error}</div>{/if}
      <button class="btn primary" disabled={busy || !username || !password} onclick={doLogin}>{busy ? 'Unlocking…' : 'Sign in'}</button>
      <div class="row small">
        {#if app.mail}<a href="#forgot" onclick={(e) => { e.preventDefault(); mode = 'forgot' }}>Forgot password?</a>{/if}
        {#if app.needsSetup}<a href="#setup" onclick={(e) => { e.preventDefault(); mode = 'setup' }}>First-time setup</a>{/if}
      </div>
    {:else if mode === 'forgot'}
      <p class="small muted">Enter your username or email. A reset link is sent to the account's email address.</p>
      <label>Username or email <input bind:value={username} autocapitalize="off" /></label>
      {#if error}<div class="error">{error}</div>{/if}
      <button class="btn primary" disabled={busy || !username} onclick={doForgot}>Send reset link</button>
      <a class="small" href="#login" onclick={(e) => { e.preventDefault(); mode = 'login' }}>Back to sign in</a>
    {:else if mode === 'setup'}
      <p class="small muted">Create the root admin password. The setup code is printed in the server logs (<span class="mono">docker compose logs vault</span>).</p>
      <label>Root username (from .env) <input bind:value={username} autocapitalize="off" /></label>
      <label>Setup code <input bind:value={setupCode} class="mono" autocapitalize="characters" /></label>
      <NewPassword bind:this={pwForm} bind:password={newPw} />
      {#if error}<div class="error">{error}</div>{/if}
      <button class="btn primary" onclick={toRecovery}>Continue</button>
      <a class="small" href="#login" onclick={(e) => { e.preventDefault(); mode = 'login' }}>Back to sign in</a>
    {:else if mode === 'setup-recovery'}
      <RecoveryCode code={recovery} bind:saved />
      {#if error}<div class="error">{error}</div>{/if}
      <button class="btn primary" disabled={!saved || busy} onclick={doSetup}>{busy ? 'Creating…' : 'Finish setup'}</button>
    {/if}
  </form>
</div>
