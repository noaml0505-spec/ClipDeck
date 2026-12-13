<script lang="ts">
  type Name = 'star' | 'star-filled' | 'copy' | 'trim' | 'music' | 'trash' | 'check' | 'search' | 'pencil';
  let { name, size = 18 }: { name: Name; size?: number } = $props();
</script>

<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
  {#if name === 'star' || name === 'star-filled'}
    <path d="m12 3.5 2.6 5.3 5.9.9-4.3 4.1 1 5.8-5.2-2.7-5.2 2.7 1-5.8-4.3-4.1 5.9-.9z" fill={name === 'star-filled' ? 'currentColor' : 'none'} />
  {:else if name === 'copy'}
    <rect x="8.5" y="8.5" width="11" height="11" rx="2" /><path d="M15.5 8.5V6.5a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2" />
  {:else if name === 'trim'}
    <!-- Two blades, so the player can close them (PlayerOverlay .snipping). -->
    <g class="bladeA"><circle cx="6.5" cy="6.5" r="2.5" /><path d="m8.6 8 11.4 9" /></g><g class="bladeB"><circle cx="6.5" cy="17.5" r="2.5" /><path d="M8.6 16 20 7" /></g>
  {:else if name === 'music'}
    <path d="M9 18V5.5l11-2V16" /><circle cx="6.5" cy="18" r="2.5" /><circle cx="17.5" cy="16" r="2.5" />
  {:else if name === 'trash'}
    <!-- The lid is its own group, so the player can lift it (PlayerOverlay .lid-open). -->
    <g class="lid"><path d="M4.5 7h15M9.5 7V4.5h5V7" /></g><path d="M6.5 7l1 12.5h9l1-12.5M10 11v5M14 11v5" />
  {:else if name === 'check'}
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  {:else if name === 'pencil'}
    <path d="M15.5 5.5l3 3L8 19H5v-3z" /><path d="m13.5 7.5 3 3" />
  {:else if name === 'search'}
    <circle cx="11" cy="11" r="6.5" /><path d="m16 16 4 4" />
  {/if}
</svg>
