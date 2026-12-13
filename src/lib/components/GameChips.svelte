<script lang="ts">
  import { DUR, fade, pop } from '$lib/motion';

  let { games, total, active, onselect }: {
    /** Chips in display order (see `groupByGame`; keys stay unique even if a game is named like a bucket). */
    games: { key: string; label: string; count: number }[];
    total: number;
    /** Label of the chosen chip; null = All games. */
    active: string | null;
    onselect: (label: string | null) => void;
  } = $props();

  const GAP = 8;
  let row = $state<HTMLDivElement>();
  let measure = $state<HTMLDivElement>();
  let width = $state(0);
  // Chip widths only change with the chip list, so measure them once per change, not per resize.
  let widths = $state<number[]>([]);
  let moreWidth = $state(0);
  let open = $state(false);

  $effect(() => {
    if (!row) return;
    const ro = new ResizeObserver(([e]) => (width = e.contentRect.width));
    ro.observe(row);
    return () => ro.disconnect();
  });

  $effect(() => {
    void games; void active;
    if (!measure) return;
    const els = [...measure.children] as HTMLElement[];
    // Children: "All games", one per game, then the More button with and without the active label.
    widths = els.slice(0, games.length + 1).map((el) => el.offsetWidth);
    moreWidth = Math.max(...els.slice(games.length + 1).map((el) => el.offsetWidth));
  });

  // Until the first measure the chips stay hidden, so they never flash at full length.
  let ready = $derived(width > 0 && widths.length === games.length + 1);
  // How many game chips fit on one line next to "All games" (and the More button if needed).
  let fit = $derived.by(() => {
    if (!ready) return games.length;
    const sum = (n: number) => widths.slice(0, n + 1).reduce((a, w) => a + w + GAP, -GAP);
    if (sum(games.length) <= width) return games.length;
    let n = games.length;
    while (n > 0 && sum(n) + GAP + moreWidth > width) n--;
    return n;
  });
  let shown = $derived(games.slice(0, fit));
  let overflow = $derived(games.slice(fit));
  let activeInOverflow = $derived(active !== null && overflow.some((g) => g.label === active));

  $effect(() => { if (overflow.length === 0) open = false; });

  function choose(label: string | null) {
    open = false;
    onselect(label);
  }

  const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

  // One amber highlight flows like a liquid from the old chip to the newly picked one: two round
  // caps and a stretched middle, so it can grow across both chips mid-way without distorting.
  let hl = $state<HTMLSpanElement>();
  let hlMid = $state<HTMLSpanElement>();
  let hlCapL = $state<HTMLSpanElement>();
  let hlCapR = $state<HTMLSpanElement>();
  type Spot = { x: number; y: number; w: number; h: number };
  let hlAt: { key: string | null; spot: Spot } | null = null;
  const spotOf = (c: HTMLElement): Spot => {
    let x = c.offsetLeft, y = c.offsetTop;
    const wrap = c.parentElement?.classList.contains('more-wrap') ? c.parentElement : null;
    if (wrap) { x += wrap.offsetLeft; y += wrap.offsetTop; }
    return { x, y, w: c.offsetWidth, h: c.offsetHeight };
  };
  const frames = (s: Spot) => ({
    root: { transform: `translate(${s.x}px, ${s.y}px)` },
    mid: { transform: `translateX(${s.h / 2}px) scaleX(${Math.max(s.w - s.h, 0)})` },
    capR: { transform: `translateX(${s.w - s.h}px)` },
  });

  $effect(() => {
    void width; void shown; void activeInOverflow;
    const key = active;
    if (!ready || !row || !hl || !hlMid || !hlCapL || !hlCapR) return;
    const target = row.querySelector<HTMLElement>(':scope > .chip.on, :scope > .more-wrap > .chip.on');
    if (!target) { hl.style.opacity = '0'; hlAt = null; return; }
    const b = spotOf(target);
    const f = frames(b);
    hl.style.opacity = '';
    hl.style.transform = f.root.transform;
    hlMid.style.transform = f.mid.transform;
    hlCapR.style.transform = f.capR.transform;
    for (const el of [hl, hlMid, hlCapL, hlCapR]) el.style.height = `${b.h}px`;
    hlCapL.style.width = hlCapR.style.width = `${b.h}px`;
    const prev = hlAt;
    hlAt = { key, spot: b };
    if (!prev || prev.key === key) return; // a resize or a new chip list just moves it
    if (reduced()) { hl.animate([{ opacity: 0 }, { opacity: 0.22 }], { duration: 200 }); return; }
    const a = prev.spot;
    const x0 = Math.min(a.x, b.x), x1 = Math.max(a.x + a.w, b.x + b.w);
    const m: Spot = { x: x0 + (b.x > a.x ? (x1 - x0) * 0.08 : 0), y: b.y, w: (x1 - x0) * 0.92, h: b.h };
    const [fa, fm, fb] = [frames(a), frames(m), frames(b)];
    const opt: KeyframeAnimationOptions = { duration: 480, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' };
    const at = <T extends object>(k: T[]) => k.map((x, i) => ({ ...x, offset: [0, 0.45, 1][i] }));
    hl.animate(at([fa.root, fm.root, fb.root]), opt);
    hlMid.animate(at([fa.mid, fm.mid, fb.mid]), opt);
    hlCapR.animate(at([fa.capR, fm.capR, fb.capR]), opt);
  });

  // More ▾ menu: one shared highlight slides between the items; arrows move through them.
  let menuEl = $state<HTMLDivElement>();
  let moreBtn = $state<HTMLButtonElement>();
  let mhlY = $state<number | null>(null);
  let mhlInstant = $state(true);
  function hover(item: HTMLElement) {
    mhlInstant = mhlY === null;
    mhlY = item.offsetTop;
  }
  function menuKeys(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    const items = [...(menuEl?.querySelectorAll<HTMLElement>('button') ?? [])];
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (i < 0) return;
    e.preventDefault();
    items[(i + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length].focus();
  }
  $effect(() => {
    if (!open) { mhlY = null; return; }
    // Keyboard users land on the first item.
    const first = menuEl?.querySelector<HTMLElement>('button');
    setTimeout(() => first?.focus({ preventScroll: true }), 30);
  });
</script>

<svelte:window onkeydown={(e) => { if (open && e.key === 'Escape') { e.stopPropagation(); open = false; moreBtn?.focus(); } }} />

<div class="row" class:pending={!ready} bind:this={row} role="radiogroup" aria-label="Game">
  <span class="chip-hl" bind:this={hl} aria-hidden="true"><span class="cap" bind:this={hlCapL}></span><span class="mid" bind:this={hlMid}></span><span class="cap" bind:this={hlCapR}></span></span>
  <button class="chip" class:on={active === null} role="radio" aria-checked={active === null} data-no-ripple onclick={() => choose(null)}>
    All games <b>{total}</b>
  </button>
  {#each shown as g (g.key)}
    <button class="chip" class:on={active === g.label} role="radio" aria-checked={active === g.label} title={g.label} data-no-ripple
      onclick={() => choose(g.label)} in:pop={{ y: 0, from: 0.85 }}>
      <span class="label">{g.label}</span> <b>{g.count}</b>
    </button>
  {/each}
  {#if overflow.length > 0}
    <div class="more-wrap">
      <button class="chip more" class:on={activeInOverflow} class:open aria-haspopup="menu" aria-expanded={open} bind:this={moreBtn} data-no-ripple
        title={activeInOverflow ? active : `${overflow.length} more`} onclick={() => (open = !open)}>
        <span class="label">{activeInOverflow ? active : 'More'}</span> {@render chevron()}
      </button>
      {#if open}
        <div class="catcher" role="presentation" onclick={() => (open = false)}></div>
        <div class="menu" role="menu" tabindex="-1" bind:this={menuEl} onkeydown={menuKeys} onpointerleave={() => { if (!menuEl?.contains(document.activeElement)) mhlY = null; }}
          in:pop={{ from: 0.94, y: -10, duration: 360, spring: true }} out:fade={{ duration: DUR.fast }}>
          <span class="mhl" class:on={mhlY !== null} class:instant={mhlInstant} style:transform="translateY({mhlY ?? 0}px)" aria-hidden="true"></span>
          {#each overflow as g (g.key)}
            <button role="menuitemradio" aria-checked={active === g.label} class:on={active === g.label} data-no-ripple
              onpointerenter={(e) => hover(e.currentTarget)} onfocus={(e) => hover(e.currentTarget)} onclick={() => choose(g.label)}>
              <span class="check">{active === g.label ? '✓' : ''}</span>
              <span class="label">{g.label}</span>
              <b>{g.count}</b>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>

{#snippet chevron()}
  <span class="chev"><svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="m6.5 9.5 5.5 5.5 5.5-5.5" /></svg></span>
{/snippet}

<!-- Invisible copy of every chip, used only to measure widths for the overflow. -->
<!-- The zero-size, clipped wrapper keeps it from widening the page however many games there are. -->
<div class="measure-wrap" aria-hidden="true">
<div class="row measure" bind:this={measure}>
  <span class="chip">All games <b>{total}</b></span>
  {#each games as g (g.key)}<span class="chip"><span class="label">{g.label}</span> <b>{g.count}</b></span>{/each}
  <span class="chip more"><span class="label">More</span> {@render chevron()}</span>
  {#if active !== null}<span class="chip more"><span class="label">{active}</span> {@render chevron()}</span>{/if}
</div>
</div>

<style>
  /* Never wider than the page: chips past the edge are clipped sideways (the dropdown still
     opens downwards), with room left for the hover lift and focus ring. */
  .row { position: relative; display: flex; align-items: center; gap: 8px; min-width: 0; overflow-x: clip; overflow-clip-margin: 4px; }
  .row.pending { visibility: hidden; }
  .measure-wrap { position: absolute; left: 0; top: 0; width: 0; height: 0; overflow: hidden; contain: strict; visibility: hidden; pointer-events: none; }
  .measure { width: max-content; }
  /* The flowing amber highlight sits under the chips; it is the active chip's fill. */
  .chip-hl { position: absolute; left: 0; top: 0; z-index: 0; opacity: 0.22; pointer-events: none; }
  .chip-hl > span { position: absolute; left: 0; top: 0; background: var(--amber); }
  .chip-hl .cap { border-radius: 50%; }
  .chip-hl .mid { width: 1px; transform-origin: left; }
  .chip {
    position: relative;
    z-index: 1;
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: var(--surface);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
    transition:
      translate 260ms var(--ease-out),
      scale var(--dur-fast) var(--ease-spring),
      box-shadow 260ms var(--ease-out),
      color var(--dur) var(--ease-out),
      background-color var(--dur) var(--ease-out),
      outline-offset var(--dur-fast) var(--ease-spring);
  }
  .label { max-width: 180px; overflow: hidden; text-overflow: ellipsis; }
  .chip b { font-weight: 400; opacity: 0.65; font-variant-numeric: tabular-nums; }
  /* Hover: lifts 2px with a soft amber glow. */
  .chip:hover { translate: 0 -2px; color: var(--text); box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.22), 0 6px 16px rgb(245 180 60 / 0.12); }
  .chip:active:not(:disabled) { box-shadow: inset 0 0 0 1px var(--line), var(--press-shadow); }
  .chip.on { color: var(--amber); background: transparent; box-shadow: inset 0 0 0 1px rgb(245 180 60 / 0.5); }
  .more-wrap { position: relative; flex: none; }
  /* More ▾: the chevron bounces on hover and flips when the menu is open. */
  .chev { display: inline-grid; line-height: 0; transition: transform var(--dur-slow) var(--ease-spring); }
  .more:hover .chev svg { animation: mv-bounce-down 460ms var(--ease-out); }
  .more.open .chev { transform: rotate(180deg); }
  .catcher { position: fixed; inset: 0; z-index: 30; }
  .menu {
    position: absolute;
    z-index: 31;
    right: 0;
    top: calc(100% + 8px);
    display: grid;
    min-width: 210px;
    max-height: min(60vh, 420px);
    overflow-y: auto;
    transform-origin: top right;
    padding: 5px;
    border-radius: var(--r-lg);
    corner-shape: squircle;
    background: linear-gradient(150deg, rgb(48 52 64 / 0.78), rgb(26 28 36 / 0.86));
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim), var(--elev-3);
  }
  .menu:focus { outline: none; }
  /* Items and their shared highlight are concentric with the menu: radius minus the 5px padding. */
  .mhl {
    position: absolute;
    left: 5px;
    right: 5px;
    top: 0;
    height: 32px;
    border-radius: calc(var(--r-lg) - 5px);
    corner-shape: squircle;
    background: rgb(255 255 255 / 0.11);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.12);
    opacity: 0;
    pointer-events: none;
    transition: transform 220ms var(--ease-out), opacity 160ms var(--ease-out);
  }
  .mhl.on { opacity: 1; }
  .mhl.instant { transition: opacity 160ms var(--ease-out); }
  .menu button {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: calc(var(--r-lg) - 5px);
    corner-shape: squircle;
    background: none;
    color: var(--text);
    font-size: 13px;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }
  .menu button:hover:not(:disabled) { translate: none; }
  .menu button:active:not(:disabled) { scale: 0.98; box-shadow: none; }
  .menu button:focus-visible { outline-offset: -2px; }
  .menu button.on { color: var(--amber); }
  .menu .label { flex: 1; max-width: 240px; }
  .menu b { font-weight: 400; color: var(--muted); font-variant-numeric: tabular-nums; }
  .check { width: 12px; color: var(--amber); }
</style>
