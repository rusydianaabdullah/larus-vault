<script>
  import Modal from './Modal.svelte'
  import { generatePassword } from '../lib/crypto.js'
  import { copyText } from '../lib/store.svelte.js'

  let { onuse, onclose } = $props()
  const saved = JSON.parse(localStorage.getItem('lv-gen') || 'null')
  let opts = $state(saved || { length: 20, upper: true, lower: true, digits: true, symbols: true, avoidAmbiguous: false })
  let value = $state('')

  const regen = () => (value = generatePassword(opts))
  $effect(() => {
    localStorage.setItem('lv-gen', JSON.stringify(opts))
    regen()
  })
</script>

<Modal title="Password generator" narrow {onclose}>
  <div class="card mono" style="word-break:break-all;font-size:1.071rem;min-height:44px">{value || '—'}</div>
  <label>Length: {opts.length}
    <input type="range" min="8" max="128" bind:value={opts.length} />
  </label>
  <div class="row">
    <label class="check"><input type="checkbox" bind:checked={opts.upper} /> A-Z</label>
    <label class="check"><input type="checkbox" bind:checked={opts.lower} /> a-z</label>
    <label class="check"><input type="checkbox" bind:checked={opts.digits} /> 0-9</label>
    <label class="check"><input type="checkbox" bind:checked={opts.symbols} /> !@#</label>
  </div>
  <label class="check"><input type="checkbox" bind:checked={opts.avoidAmbiguous} /> Avoid ambiguous (O 0 I l 1)</label>
  {#snippet footer()}
    <button class="btn" onclick={regen}>↻ Regenerate</button>
    <button class="btn" onclick={() => copyText(value)}>Copy</button>
    {#if onuse}<button class="btn primary" disabled={!value} onclick={() => onuse(value)}>Use password</button>{/if}
  {/snippet}
</Modal>
