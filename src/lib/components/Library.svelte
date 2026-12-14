<script lang="ts">
  import type { ClipInfo } from '$lib/api';
  import { dayLabel, monthLabel } from '$lib/format';
  import { groupByGame } from '$lib/games';
  import { flip } from 'svelte/animate';
  import { untrack } from 'svelte';
  import { DUR, fade, flipDuration, pop, shrink } from '$lib/motion';
  import { changedPaths } from '$lib/selection';
  import ClipCard from './ClipCard.svelte';
  import Slice from './Slice.svelte';

  let { clips, groupBy = 'day', favorites, selected, downloads = new Map(), onopen, oncontext, onfavorite }: {
    /** Newest first; in Game grouping already in `groupByGame` order. */
    clips: ClipInfo[];
    groupBy?: 'day' | 'month' | 'game';
    favorites: Set<string>;
    /** Paths of the multi-selected clips. */
    selected: Set<string>;
    /** Cloud clips downloading to play: path -> progress 0..1. */
    downloads?: Map<string, number>;
    onopen: (index: number, e: MouseEvent, from: () => DOMRect) => void;
    oncontext: (clip: ClipInfo, e: MouseEvent) => void;
    /** Resolves true once the favorite was really saved. */
    onfavorite: (clip: ClipInfo) => Promise<boolean>;
  } = $props();

  // Reordering thousands of cards with flip stalls the grid, so big libraries render without it.
  const FLIP_MAX_CLIPS = 300;
  let animateFlip = $derived(clips.length <= FLIP_MAX_CLIPS);

  // Day/Game restack: switching grouping rebuilds every section, so each card flies from where it
  // was to its new place (one measure before, one after, then translate only). Same <=300 rule as
  // flip; above it, or under reduced motion, the new groups simply fade in.
  const RESTACK_MS = 460;
  const cardEls = new Map<string, HTMLElement>();
  function track(node: HTMLElement, path: string) {
    cardEls.set(path, node);
    return { destroy: () => { if (cardEls.get(path) === node) cardEls.delete(path); } };
  }
  let restacking = false;
  let restackFrom: Map<string, DOMRect> | null = null;
  let shownGroupBy = untrack(() => groupBy);
  $effect.pre(() => {
    if (groupBy === shownGroupBy) return;
    shownGroupBy = groupBy;
    if (!animateFlip || flipDuration() === 0) return;
    restackFrom = new Map([...cardEls].map(([path, el]) => [path, el.getBoundingClientRect()]));
    restacking = true;
  });
  $effect(() => {
    void groupBy;
    const from = restackFrom;
    if (!from) return;
    restackFrom = null;
    // After this flush, once every new card is mounted and laid out, but before the next paint.
    queueMicrotask(() => {
      const viewH = window.innerHeight;
      // Read every new rect first, then start the animations, so layout is computed only once.
      const moves: { el: HTMLElement; dx: number; dy: number; i: number }[] = [];
      clips.forEach((clip, i) => {
        const el = cardEls.get(clip.path);
        const a = from.get(clip.path);
        if (!el || !a) return;
        const b = el.getBoundingClientRect();
        const dx = a.left - b.left, dy = a.top - b.top;
        if (!dx && !dy) return;
        if ((a.bottom < 0 || a.top > viewH) && (b.bottom < 0 || b.top > viewH)) return;
        moves.push({ el, dx, dy, i });
      });
      for (const { el, dx, dy, i } of moves) {
        el.animate([{ translate: `${dx}px ${dy}px` }, { translate: '0 0' }], {
          duration: RESTACK_MS, delay: Math.min(i, 12) * 25, easing: 'cubic-bezier(0.34, 1.56, 0.64, 1)', fill: 'backwards',
        });
      }
      requestAnimationFrame(() => (restacking = false));
    });
  });
  // During a restack the cards fly instead of popping in.
  const introMs = (ms: number) => (restacking ? 0 : ms);

  // Selection rings animate only on the cards whose state changed (CSS does that by itself); one
  // change that flips more than 300 cards (Shift+click over a big range, clearing a big selection)
  // appears at once instead of animating every ring. It stays instant until the next selection
  // change, so day groups skipped by content-visibility don't animate when scrolled into view.
  const SELECT_ANIM_MAX = 300;
  let selInstant = $state(false);
  let shownSelected = untrack(() => selected);
  $effect.pre(() => {
    const next = selected;
    if (next === shownSelected) return;
    const many = changedPaths(shownSelected, next).length > SELECT_ANIM_MAX;
    shownSelected = next;
    selInstant = many;
  });

  // Clips arrive newest first; group consecutive clips by day (or by game), remembering each
  // clip's index.
  let groups = $derived.by(() => {
    const out: { key: string; label: string; items: { clip: ClipInfo; index: number }[] }[] = [];
    if (groupBy === 'game') {
      const index = new Map(clips.map((c, i) => [c, i]));
      for (const g of groupByGame(clips)) out.push({ key: g.key, label: g.label, items: g.items.map((clip) => ({ clip, index: index.get(clip)! })) });
      return out;
    }
    const by = groupBy === 'month' ? monthLabel : dayLabel;
    clips.forEach((clip, index) => {
      const label = by(clip.modifiedMs);
      if (out.at(-1)?.label !== label) out.push({ key: `${groupBy}:${label}`, label, items: [] });
      out.at(-1)!.items.push({ clip, index });
    });
    return out;
  });
</script>

{#snippet card(clip: ClipInfo, index: number)}
  <ClipCard
    {clip}
    favorite={favorites.has(clip.path.toLowerCase())}
    selected={selected.has(clip.path)}
    download={downloads.get(clip.path) ?? null}
    onopen={(e, from) => onopen(index, e, from)}
    oncontext={(e) => oncontext(clip, e)}
    onfavorite={() => onfavorite(clip)}
  />
{/snippet}

{#each groups as group (group.key)}
  <section class:sel-instant={selInstant} in:fade|global={{ duration: introMs(DUR.base) }}>
    <h2>{group.label} <span><Slice text={String(group.items.length)} /></span></h2>
    <div class="grid">
      <!-- Two variants: an animate: directive measures every card on each update, even at 0 ms. -->
      {#if animateFlip}
        {#each group.items as { clip, index }, i (clip.path)}
          <div use:track={clip.path} animate:flip={{ duration: flipDuration() }} in:pop|global={{ delay: introMs(Math.min(i, 12) * 25), duration: introMs(DUR.base), y: 14 }} out:shrink>
            {@render card(clip, index)}
          </div>
        {/each}
      {:else}
        {#each group.items as { clip, index }, i (clip.path)}
          <div in:pop|global={{ delay: Math.min(i, 12) * 25, y: 14 }} out:shrink>
            {@render card(clip, index)}
          </div>
        {/each}
      {/if}
    </div>
  </section>
{/each}

<style>
  section {
    /* Skip painting off-screen day groups. */
    content-visibility: auto;
    contain-intrinsic-size: auto 420px;
    /* Paint containment clips at the padding box: leave room at the group edges for the card's
       3px hover lift plus its focus ring (4px), selection ring and glow (12px) and corner check
       (8px), and cancel it out with a negative margin. */
    padding: 16px;
    margin: -16px;
  }
  /* 36px gap: 16px padding + 16px padding + (20px - 16px) collapsed margins. */
  section + section { margin-top: 20px; }
  h2 {
    margin: 0 0 14px;
    font: 600 20px/1.2 var(--font-display);
    letter-spacing: -0.01em;
  }
  h2 span { color: var(--muted); font-weight: 400; font-size: 15px; margin-left: 6px; }
  .grid {
    display: grid;
    /* At most 4 clips per row: a column is never narrower than a quarter of the row. */
    grid-template-columns: repeat(auto-fill, minmax(max(260px, calc((100% - 3 * 18px) / 4)), 1fr));
    gap: 22px 18px;
  }
</style>
