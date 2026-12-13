<script lang="ts">
  import { DUR, fade, pop, rise } from '$lib/motion';
  import { onMount } from 'svelte';
  import { backOut } from 'svelte/easing';
  import type { TransitionConfig } from 'svelte/transition';
  /** A row runs `run`, or (with `children`) opens a submenu instead. */
  export type MenuItem = { label: string; run?: () => void; danger?: boolean; checked?: boolean; icon?: 'plus'; children?: MenuItem[] };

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
  });

  // Keyboard: the first row takes focus once the menu is up (the highlight follows it), and focus
  // goes back to where it was (the card) when the menu closes, unless something else took it
  // meanwhile (a dialog or the player opened by the chosen row).
  onMount(() => {
    const returnTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const frame = requestAnimationFrame(() => menu.querySelector<HTMLElement>(':scope > button')?.focus({ preventScroll: true }));
    return () => {
      cancelAnimationFrame(frame);
      const a = document.activeElement;
      if (returnTo?.isConnected && (!a || a === document.body || menu.contains(a) || sub?.contains(a))) returnTo.focus({ preventScroll: true });
    };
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

  function openSub(index: number, row: HTMLElement, focus = false) {
    if (open?.index !== index) {
      subPos = { left: -9999, top: 0 }; // measured off-screen first, then placed
      open = { index, row: row.getBoundingClientRect() };
    }
    if (focus) requestAnimationFrame(() => sub?.querySelector<HTMLElement>(':scope > button')?.focus({ preventScroll: true }));
  }

  function choose(item: MenuItem, index: number, e: MouseEvent) {
    if (item.children) {
      openSub(index, e.currentTarget as HTMLElement, e.detail === 0);
      return;
    }
    // Delete… flashes red; the flash plays on while the menu fades out (the action never waits).
    if (item.danger) (e.currentTarget as HTMLElement).classList.add('flash');
    onclose();
    item.run?.();
  }

  // Ahead of every other Esc handler, so Esc closes only the menu (not the selection or a panel).
  function keydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.stopPropagation();
    if (open) closeSub();
    else onclose();
  }

  // Pointer onto a plain row closes the submenu; focus inside it moves to that row, not to <body>.
  function leaveSub(row: HTMLElement) {
    if (!open) return;
    const focusInSub = !!sub?.contains(document.activeElement);
    open = null;
    if (focusInSub) row.focus({ preventScroll: true });
  }

  function closeSub() {
    const i = open?.index;
    open = null;
    if (i !== undefined) menu.querySelectorAll<HTMLElement>(':scope > button')[i]?.focus();
  }

  // Arrow keys walk the rows of a menu; → opens the Game submenu, ← goes back.
  function arrows(e: KeyboardEvent, inSub: boolean) {
    const list = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>(':scope > button')];
    const i = list.indexOf(document.activeElement as HTMLElement);
    if (i < 0) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      list[(i + (e.key === 'ArrowDown' ? 1 : -1) + list.length) % list.length].focus();
    } else if (!inSub && e.key === 'ArrowRight' && items[i]?.children) {
      e.preventDefault();
      openSub(i, list[i], true);
    } else if (inSub && e.key === 'ArrowLeft') {
      e.preventDefault();
      closeSub();
    }
  }

  /** One shared glass highlight that slides to the row under the pointer or with focus. */
  function highlight(box: HTMLElement) {
    const hl = box.querySelector<HTMLElement>(':scope > .hl')!;
    const go = (e: Event) => {
      const row = (e.target as Element).closest<HTMLElement>('button');
      if (!row || row.parentElement !== box) return;
      const was = box.classList.contains('hl-on');
      // Appearing: jump to the row, then fade in; afterwards slide from row to row.
      if (!was) hl.style.transition = 'none';
      hl.style.height = `${row.offsetHeight}px`;
      hl.style.transform = `translateY(${row.offsetTop}px)`;
      hl.classList.toggle('red', row.classList.contains('danger'));
      if (!was) { void hl.offsetWidth; hl.style.transition = ''; }
      box.classList.add('hl-on');
    };
    const leave = () => {
      if (box.contains(document.activeElement)) return;
      // The pointer went into the open submenu: the Game row keeps the highlight.
      const expanded = box.querySelector<HTMLElement>(':scope > .expanded');
      if (expanded) go({ target: expanded } as unknown as Event);
      else box.classList.remove('hl-on');
    };
    const out = (e: FocusEvent) => { if (!box.contains(e.relatedTarget as Node | null) && !box.querySelector(':scope > .expanded')) box.classList.remove('hl-on'); };
    box.addEventListener('pointerover', go);
    box.addEventListener('focusin', go);
    box.addEventListener('pointerleave', leave);
    box.addEventListener('focusout', out);
    return {
      destroy() {
        box.removeEventListener('pointerover', go);
        box.removeEventListener('focusin', go);
        box.removeEventListener('pointerleave', leave);
        box.removeEventListener('focusout', out);
      },
    };
  }

  /** The submenu slides out sideways from its row. */
  function slideOut(_node: Element): TransitionConfig {
    return {
      duration: matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 300,
      easing: backOut,
      css: (t, u) => `opacity: ${Math.min(1, t * 1.7)}; transform: translateX(${u * -8}px) scale(${0.98 + 0.02 * t});`,
    };
  }
</script>

<svelte:window onkeydowncapture={keydown} />
<div class="catcher" role="presentation" onclick={onclose} oncontextmenu={(e) => { e.preventDefault(); onclose(); }}></div>
<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="menu" role="menu" tabindex="-1" bind:this={menu} use:highlight onkeydown={(e) => arrows(e, false)} in:pop={{ from: 0.92, y: -4, duration: DUR.base }} out:fade={{ duration: DUR.fast }} style="left: {pos.left}px; top: {pos.top}px">
  <span class="hl" aria-hidden="true"></span>
  {#each items as item, i (i)}
    <button
      role="menuitem"
      data-no-ripple
      aria-haspopup={item.children ? 'menu' : undefined}
      aria-expanded={item.children ? open?.index === i : undefined}
      in:rise|global={{ y: 4, delay: 20 + i * 18, duration: DUR.base }}
      class:danger={item.danger}
      class:parent={item.children}
      class:expanded={open?.index === i}
      onpointerenter={(e) => (item.children ? openSub(i, e.currentTarget) : leaveSub(e.currentTarget))}
      onclick={(e) => choose(item, i, e)}
    ><span class="label">{item.label}</span>{#if item.children}<span class="chev" aria-hidden="true">▸</span>{/if}</button>
  {/each}
</div>
{#if open && items[open.index]?.children}
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div class="menu sub" role="menu" tabindex="-1" bind:this={sub} use:highlight onkeydown={(e) => arrows(e, true)} in:slideOut out:fade={{ duration: DUR.fast }} style="left: {subPos.left}px; top: {subPos.top}px">
    <span class="hl" aria-hidden="true"></span>
    {#each items[open.index].children ?? [] as item, i (i)}
      <button role={item.icon ? 'menuitem' : 'menuitemcheckbox'} aria-checked={item.icon ? undefined : !!item.checked} data-no-ripple class:danger={item.danger} onclick={(e) => choose(item, i, e)}
        ><span class="ck" aria-hidden="true">{#if item.icon === 'plus'}<svg class="plus" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14" /></svg
        >{:else if item.checked}<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path class="ckp" pathLength="1" d="m5 12.5 4.5 4.5L19 7.5" /></svg
        >{/if}</span><span class="label" title={item.label}>{item.label}</span></button>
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
    box-shadow: var(--glass-rim), var(--elev-3);
  }
  .menu:focus { outline: none; }
  /* A long list of games scrolls instead of running off the window. */
  .sub { z-index: 32; min-width: 170px; max-width: 280px; max-height: min(420px, calc(100vh - 16px)); overflow-y: auto; }

  /* The shared highlight, concentric with the menu (menu radius minus its 5px padding). */
  .hl {
    position: absolute;
    left: 5px;
    right: 5px;
    top: 0;
    border-radius: calc(var(--r-xl) - 5px);
    corner-shape: squircle;
    background: rgb(255 255 255 / 0.11);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.12);
    opacity: 0;
    pointer-events: none;
    transition: transform 220ms var(--ease-out), opacity 160ms var(--ease-out), background-color 160ms;
  }
  .menu:global(.hl-on) > .hl { opacity: 1; }
  .hl:global(.red) { background: rgb(229 83 75 / 0.2); }

  button {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: calc(var(--r-xl) - 5px);
    corner-shape: squircle;
    background: none;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
    transition: scale var(--dur-fast) var(--ease-spring), translate var(--dur) var(--ease-spring), color var(--dur);
  }
  /* The highlight is the hover; no base lift or press shadow on rows. The ring sits inside the row
     so the scrolling submenu never clips it. */
  button:hover:not(:disabled) { translate: none; }
  button:active:not(:disabled) { translate: none; scale: 0.98; box-shadow: none; }
  button:focus-visible { outline-offset: -2px; }
  .label { min-width: 0; overflow: hidden; text-overflow: ellipsis; }

  /* Game ▸: the arrow nudges right and the submenu slides out. */
  .chev { margin-left: auto; color: var(--muted); transition: transform 220ms var(--ease-out); }
  .parent:hover .chev, .expanded .chev { transform: translateX(3px); }

  /* Submenu: a leading column for the ✓ (drawn in) and the New game… plus (turns 90° on hover). */
  .ck { flex: none; display: grid; place-items: center; width: 18px; color: var(--amber); }
  .ckp { stroke-dasharray: 1; stroke-dashoffset: 0; animation: draw 340ms var(--ease-out) 60ms backwards; }
  .plus { color: var(--muted); transition: transform 300ms var(--ease-spring); }
  button:hover .plus, button:focus-visible .plus { transform: rotate(90deg); }

  /* Delete…: its contents shake on hover; a click flashes the row red. */
  .danger { color: #ff9c94; }
  .danger:hover > * { animation: mv-shake 420ms var(--ease-out); }
  .danger:global(.flash) { animation: red-flash 360ms var(--ease-out) forwards; }
</style>
