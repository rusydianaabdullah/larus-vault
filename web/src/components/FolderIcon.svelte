<script>
  let { color = '#64748b', open = false, size = 16 } = $props()
</script>

<svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" style="flex:none">
  {#if open}
    <path d="M3 6.5A1.5 1.5 0 0 1 4.5 5h4.6l2 2h8.4A1.5 1.5 0 0 1 21 8.5V10H6.2a1.5 1.5 0 0 0-1.4 1L3 16.5z" fill={color} opacity="0.55" />
    <path d="M5 11h17l-2.6 7.9a1.5 1.5 0 0 1-1.4 1.1H3.6a.8.8 0 0 1-.8-1L4.6 12A1.5 1.5 0 0 1 5 11z" fill={color} />
  {:else}
    <path d="M3 6.5A1.5 1.5 0 0 1 4.5 5h4.6l2 2h8.4A1.5 1.5 0 0 1 21 8.5v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z" fill={color} />
    <path d="M3 9h18" stroke="#fff" stroke-opacity="0.35" stroke-width="1" />
  {/if}
</svg>
