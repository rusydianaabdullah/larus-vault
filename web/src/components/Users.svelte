<script>
  import { onMount } from 'svelte'
  import { api } from '../lib/api.js'
  import { toast, copyText, ask } from '../lib/store.svelte.js'

  let users = $state([])
  let username = $state('')
  let email = $state('')
  let invite = $state(null)

  const load = async () => (users = await api('GET', '/api/users').catch(() => []))
  onMount(load)

  async function act(fn) {
    try {
      await fn()
    } catch (e) {
      toast(e.message, 'error')
    }
  }
  const add = () =>
    act(async () => {
      invite = { username, ...(await api('POST', '/api/users', { username: username.trim(), email: email.trim() })) }
      username = email = ''
      load()
    })
  const resend = (u) => act(async () => (invite = { username: u.username, ...(await api('POST', `/api/users/${u.id}/invite`)) }))
  const remove = async (u) =>
    (await ask({ title: 'Delete user?', message: `"${u.username}" and all of their vaults and folders will be permanently deleted. This cannot be undone.`, confirmLabel: 'Delete user', danger: true })) &&
    act(async () => {
      await api('DELETE', `/api/users/${u.id}`)
      toast('User deleted')
      load()
    })
</script>

<div class="stack" style="padding:8px 0;overflow:auto;max-width:720px">
  <form class="card row" onsubmit={(e) => { e.preventDefault(); add() }}>
    <input class="grow" style="min-width:140px" placeholder="username" bind:value={username} autocapitalize="off" />
    <input class="grow" style="min-width:180px" type="email" placeholder="email" bind:value={email} />
    <button class="btn primary" disabled={!username || !email}>Add user</button>
  </form>
  {#if invite}
    <div class="card stack">
      <div class="small">Invite for <b>{invite.username}</b> {invite.emailed ? 'was emailed.' : 'could not be emailed (SMTP not set). Send this link yourself:'} It expires in 72 hours.</div>
      <div class="row" style="flex-wrap:nowrap"><input class="mono grow small" readonly value={invite.inviteLink} /><button class="btn sm" onclick={() => copyText(invite.inviteLink)}>Copy</button></div>
    </div>
  {/if}
  <div class="card stack" style="gap:6px">
    {#each users as u (u.id)}
      <div class="row">
        <div class="grow"><b>{u.username}</b> {#if u.isRoot}<span class="chip">root</span>{/if} {#if !u.active}<span class="chip">invited</span>{/if}<div class="small muted">{u.email}</div></div>
        {#if !u.isRoot}
          {#if !u.active}<button class="btn sm" onclick={() => resend(u)}>Resend invite</button>{/if}
          <button class="btn sm danger" onclick={() => remove(u)}>Delete</button>
        {/if}
      </div>
    {/each}
  </div>
</div>
