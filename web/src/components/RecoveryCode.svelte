<script>
  import { copyText } from '../lib/store.svelte.js'
  let { code, saved = $bindable(false) } = $props()
</script>

<div class="stack">
  <p class="small">This is your <b>recovery code</b>. It is the only way to keep your vault data if you forget your password. It is shown once and the server cannot recover it. Store it offline.</p>
  <div class="card mono" style="font-size:1.143rem;text-align:center;letter-spacing:1px;user-select:all">{code}</div>
  <div class="row"><button class="btn sm" type="button" onclick={() => copyText(code)}>Copy</button></div>
  <label class="check"><input type="checkbox" bind:checked={saved} /> I have stored my recovery code safely</label>
</div>
