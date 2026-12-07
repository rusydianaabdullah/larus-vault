<script>
  import { passwordProblems } from '../lib/crypto.js'
  let { password = $bindable(''), label = 'New password' } = $props()
  let confirm = $state('')
  let show = $state(false)
  const problems = $derived(passwordProblems(password))
  export function valid() {
    return problems.length === 0 && password === confirm
  }
</script>

<label>{label}
  <input type={show ? 'text' : 'password'} bind:value={password} autocomplete="new-password" />
</label>
<label>Confirm password
  <input type={show ? 'text' : 'password'} bind:value={confirm} autocomplete="new-password" />
</label>
<label class="check"><input type="checkbox" bind:checked={show} /> Show</label>
{#if password && problems.length}
  <div class="error">Needs {problems.join(', ')}.</div>
{:else if confirm && password !== confirm}
  <div class="error">Passwords do not match.</div>
{/if}
