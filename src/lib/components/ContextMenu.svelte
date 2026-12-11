<script lang="ts">
  import { DUR, fade, pop, rise } from '$lib/motion';
  export type MenuItem = { label: string; run: () => void; danger?: boolean };

  let { x, y, items, onclose }: { x: number; y: number; items: MenuItem[]; onclose: () => void } = $props();

  let menu: HTMLDivElement;
  // Keep the menu inside the window.
  let pos = $state({ left: 0, top: 0 });
  $effect(() => {
    const r = menu.getBoundingClientRect();
    pos = {
      left: Math.min(x, window.innerWidth - r.width - 8),
      top: Math.min(y, window.innerHeight - r.height - 8),
    };
    menu.querySelector('button')?.focus();
  });
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />
<div class="catcher" role="presentation" onclick={onclose} oncontextmenu={(e) => { e.preventDefault(); onclose(); }}></div>
<div class="menu" role="menu" bind:this={menu} in:pop={{ from: 0.92, y: -4, duration: DUR.base }} out:fade={{ duration: DUR.fast }} style="left: {pos.left}px; top: {pos.top}px">
  {#each items as item, i (item.label)}
    <button role="menuitem" in:rise|global={{ y: 4, delay: 20 + i * 18, duration: DUR.base }} class:danger={item.danger} onclick={() => { onclose(); item.run(); }}>{item.label}</button>
  {/each}
</div>

<style>
  .catcher { position: fixed; inset: 0; z-index: 30; }
  .menu {
    position: fixed;
    z-index: 31;
    min-width: 190px;
    transform-origin: top left;
    padding: 5px;
    border-radius: 9px;
    background: var(--surface-2);
    box-shadow: 0 0 0 1px var(--line), 0 12px 30px rgb(0 0 0 / 0.45);
  }
  button {
    display: block;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: 6px;
    background: none;
    text-align: left;
    cursor: pointer;
  }
  button { transition: background-color var(--dur-fast) var(--ease-out), padding-left var(--dur) var(--ease-spring), color var(--dur); }
  button:hover, button:focus-visible { background: var(--line); outline: none; padding-left: 14px; }
  .danger { color: #ff8a7a; }
</style>
