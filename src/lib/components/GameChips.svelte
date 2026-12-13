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

  const GAP = 6;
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
</script>

<svelte:window onkeydown={(e) => { if (open && e.key === 'Escape') { e.stopPropagation(); open = false; } }} />

<div class="row" class:pending={!ready} bind:this={row} role="radiogroup" aria-label="Game">
  <button class="chip" class:on={active === null} role="radio" aria-checked={active === null} onclick={() => choose(null)}>
    All games <b>{total}</b>
  </button>
  {#each shown as g (g.key)}
    <button class="chip" class:on={active === g.label} role="radio" aria-checked={active === g.label} title={g.label}
      onclick={() => choose(g.label)} in:pop={{ y: 0, from: 0.85 }}>
      <span class="label">{g.label}</span> <b>{g.count}</b>
    </button>
  {/each}
  {#if overflow.length > 0}
    <div class="more-wrap">
      <button class="chip more" class:on={activeInOverflow} class:open aria-haspopup="menu" aria-expanded={open}
        title={activeInOverflow ? active : `${overflow.length} more`} onclick={() => (open = !open)}>
        <span class="label">{activeInOverflow ? active : 'More'}</span> <span class="caret">▾</span>
      </button>
      {#if open}
        <div class="catcher" role="presentation" onclick={() => (open = false)}></div>
        <div class="menu" role="menu" in:pop={{ from: 0.92, y: -4, duration: DUR.base }} out:fade={{ duration: DUR.fast }}>
          {#each overflow as g (g.key)}
            <button role="menuitemradio" aria-checked={active === g.label} class:on={active === g.label} onclick={() => choose(g.label)}>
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

<!-- Invisible copy of every chip, used only to measure widths for the overflow. -->
<!-- The zero-size, clipped wrapper keeps it from widening the page however many games there are. -->
<div class="measure-wrap" aria-hidden="true">
<div class="row measure" bind:this={measure}>
  <span class="chip">All games <b>{total}</b></span>
  {#each games as g (g.key)}<span class="chip"><span class="label">{g.label}</span> <b>{g.count}</b></span>{/each}
  <span class="chip more"><span class="label">More</span> <span class="caret">▾</span></span>
  {#if active !== null}<span class="chip more"><span class="label">{active}</span> <span class="caret">▾</span></span>{/if}
</div>
</div>

<style>
  /* Never wider than the page: chips past the edge are clipped sideways (the dropdown still
     opens downwards), with room left for the hover ring. */
  .row { display: flex; align-items: center; gap: 6px; min-width: 0; overflow-x: clip; overflow-clip-margin: 4px; }
  .row.pending { visibility: hidden; }
  .measure-wrap { position: absolute; left: 0; top: 0; width: 0; height: 0; overflow: hidden; contain: strict; visibility: hidden; pointer-events: none; }
  .measure { width: max-content; }
  .chip {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 5px;
    padding: 5px 12px;
    border: 0;
    border-radius: 999px;
    background: var(--glass-fill);
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim);
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
    transition: color var(--dur) var(--ease-out), background-color var(--dur) var(--ease-out), box-shadow var(--dur) var(--ease-out), transform var(--dur-slow) var(--ease-spring);
  }
  .label { max-width: 180px; overflow: hidden; text-overflow: ellipsis; }
  .chip b { font-weight: 400; opacity: 0.65; font-variant-numeric: tabular-nums; }
  .chip:hover { color: var(--text); transform: translateY(-1px); }
  .chip:active { transform: scale(0.96); }
  /* Same amber tint as the Favorites segment. */
  .chip.on { color: var(--amber); background: rgb(245 180 60 / 0.16); box-shadow: 0 0 0 1px rgb(245 180 60 / 0.45); }
  .chip:focus-visible { outline: 2px solid var(--amber); outline-offset: 1px; }
  .more-wrap { position: relative; flex: none; }
  .caret { display: inline-block; font-size: 12px; transition: transform var(--dur-slow) var(--ease-spring); }
  .more.open .caret { transform: rotate(180deg); }
  .catcher { position: fixed; inset: 0; z-index: 30; }
  .menu {
    position: absolute;
    z-index: 31;
    right: 0;
    top: calc(100% + 6px);
    min-width: 200px;
    max-height: min(60vh, 420px);
    overflow-y: auto;
    transform-origin: top right;
    padding: 5px;
    border-radius: var(--r-xl);
    corner-shape: squircle;
    background: var(--glass-fill), rgb(24 26 34 / 0.6);
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim), 0 12px 30px rgb(0 0 0 / 0.45);
  }
  .menu button {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--r-sm);
    corner-shape: squircle;
    background: none;
    text-align: left;
    cursor: pointer;
    transition: background-color var(--dur-fast) var(--ease-out), padding-left var(--dur) var(--ease-spring), color var(--dur);
  }
  .menu button:hover, .menu button:focus-visible { background: var(--line); outline: none; padding-left: 14px; }
  .menu button.on { color: var(--amber); }
  .menu .label { flex: 1; max-width: 240px; }
  .menu b { font-weight: 400; color: var(--muted); font-variant-numeric: tabular-nums; }
  .check { width: 12px; color: var(--amber); }
</style>
