<script>
  import { copyText } from '../lib/store.svelte.js'
  let { value = $bindable(''), editable = false, ongenerate } = $props()
  let shown = $state(false)
</script>

<div class="row" style="flex-wrap:nowrap;gap:4px">
  {#if editable}
    <input class="mono grow" type={shown ? 'text' : 'password'} bind:value autocomplete="off" spellcheck="false" placeholder="value" />
  {:else}
    <span class="mono grow" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">{shown ? value : value ? '••••••••' : ''}</span>
  {/if}
  <button type="button" class="btn icon sm" title={shown ? 'Hide' : 'Show'} onclick={() => (shown = !shown)}>{shown ? '🙈' : '👁'}</button>
  <button type="button" class="btn icon sm" title="Copy" disabled={!value} onclick={() => copyText(value)}>⧉</button>
  {#if editable && ongenerate}<button type="button" class="btn icon sm" title="Generate" onclick={ongenerate}>⚄</button>{/if}
</div>
