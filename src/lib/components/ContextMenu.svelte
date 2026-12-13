<script lang="ts">
  import { DUR, fade, pop, rise } from '$lib/motion';
  /** A row runs `run`, or (with `children`) opens a submenu instead. */
  export type MenuItem = { label: string; run?: () => void; danger?: boolean; checked?: boolean; children?: MenuItem[] };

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

  // The open submenu: which row it belongs to, and where that row is.
  let open = $state<{ index: number; row: DOMRect } | null>(null);
  let sub = $state<HTMLDivElement>();
  let subPos = $state({ left: -9999, top: 0 });
  $effect(() => {
    if (!open || !sub) return;
    const r = sub.getBoundingClientRect();
    const right = open.row.right + 2;
    // Flip to the left of the menu when there is no room on the right.
    const left = right + r.width > window.innerWidth - 8 ? Math.max(8, open.row.left - r.width - 2) : right;
    subPos = { left, top: Math.max(8, Math.min(open.row.top - 5, window.innerHeight - r.height - 8)) };
  });

  function openSub(index: number, row: HTMLElement) {
    if (open?.index === index) return;
    subPos = { left: -9999, top: 0 }; // measured off-screen first, then placed
    open = { index, row: row.getBoundingClientRect() };
  }

  function choose(item: MenuItem, index: number, e: MouseEvent) {
    if (item.children) {
      openSub(index, e.currentTarget as HTMLElement);
      return;
    }
    onclose();
    item.run?.();
  }

  // Ahead of every other Esc handler, so Esc closes only the menu (not the selection or a panel).
  function keydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.stopPropagation();
    if (open) open = null;
    else onclose();
  }
</script>

<svelte:window onkeydowncapture={keydown} />
<div class="catcher" role="presentation" onclick={onclose} oncontextmenu={(e) => { e.preventDefault(); onclose(); }}></div>
<div class="menu" role="menu" bind:this={menu} in:pop={{ from: 0.92, y: -4, duration: DUR.base }} out:fade={{ duration: DUR.fast }} style="left: {pos.left}px; top: {pos.top}px">
  {#each items as item, i (i)}
    <button
      role="menuitem"
      aria-haspopup={item.children ? 'menu' : undefined}
      aria-expanded={item.children ? open?.index === i : undefined}
      in:rise|global={{ y: 4, delay: 20 + i * 18, duration: DUR.base }}
      class:danger={item.danger}
      class:parent={item.children}
      class:expanded={open?.index === i}
      onpointerenter={(e) => (item.children ? openSub(i, e.currentTarget) : (open = null))}
      onclick={(e) => choose(item, i, e)}
    >{item.label}{#if item.children}<span class="mark" aria-hidden="true">▸</span>{/if}</button>
  {/each}
</div>
{#if open && items[open.index]?.children}
  <div class="menu sub" role="menu" bind:this={sub} in:pop={{ from: 0.96, y: 0, duration: DUR.fast }} out:fade={{ duration: DUR.fast }} style="left: {subPos.left}px; top: {subPos.top}px">
    {#each items[open.index].children ?? [] as item, i (i)}
      <button role="menuitemcheckbox" aria-checked={!!item.checked} class:danger={item.danger} onclick={(e) => choose(item, i, e)}
        ><span class="label" title={item.label}>{item.label}</span>{#if item.checked}<span class="mark check" aria-hidden="true">✓</span>{/if}</button>
    {/each}
  </div>
{/if}

<style>
  .catcher { position: fixed; inset: 0; z-index: 30; }
  .menu {
    position: fixed;
    z-index: 31;
    min-width: 190px;
    transform-origin: top left;
    padding: 5px;
    border-radius: var(--r-xl);
    corner-shape: squircle;
    background: var(--glass-fill), rgb(24 26 34 / 0.6);
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim), 0 12px 30px rgb(0 0 0 / 0.45);
  }
  /* A long list of games scrolls instead of running off the window. */
  .sub { z-index: 32; min-width: 170px; max-width: 280px; max-height: min(420px, calc(100vh - 16px)); overflow-y: auto; }
  button {
    display: block;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--r-sm);
    corner-shape: squircle;
    background: none;
    text-align: left;
    cursor: pointer;
  }
  .sub button { display: flex; align-items: center; gap: 14px; }
  .label { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .parent { display: flex; align-items: center; gap: 14px; }
  .mark { margin-left: auto; color: var(--muted); }
  .check { color: var(--amber); }
  button { position: relative; transition: background-color var(--dur-fast) var(--ease-out), padding-left var(--dur) var(--ease-spring), color var(--dur); }
  button:hover, button:focus-visible, .expanded { background: var(--line); outline: none; padding-left: 14px; }
  /* An accent bar grows out of the row's middle. */
  button::before {
    content: '';
    position: absolute;
    left: 3px;
    top: 7px;
    bottom: 7px;
    width: 3px;
    border-radius: var(--r-xs);
    corner-shape: squircle;
    background: var(--amber);
    transform: scaleY(0);
    transition: transform var(--dur) var(--ease-spring);
  }
  button:hover::before, button:focus-visible::before, .expanded::before { transform: scaleY(1); }
  .danger { color: #ff8a7a; }
  .danger::before { background: #e5534b; }
  .danger:hover { animation: mv-shake 420ms var(--ease-out); }
</style>
