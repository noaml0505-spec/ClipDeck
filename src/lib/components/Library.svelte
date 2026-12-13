<script lang="ts">
  import type { ClipInfo } from '$lib/api';
  import { dayLabel } from '$lib/format';
  import { groupByGame } from '$lib/games';
  import { flip } from 'svelte/animate';
  import { fade, flipDuration, pop, shrink } from '$lib/motion';
  import ClipCard from './ClipCard.svelte';
  import Slice from './Slice.svelte';

  let { clips, groupBy = 'day', favorites, selected, onopen, oncontext, onfavorite }: {
    /** Newest first; in Game grouping already in `groupByGame` order. */
    clips: ClipInfo[];
    groupBy?: 'day' | 'game';
    favorites: Set<string>;
    /** Paths of the multi-selected clips. */
    selected: Set<string>;
    onopen: (index: number, e: MouseEvent) => void;
    oncontext: (clip: ClipInfo, e: MouseEvent) => void;
    onfavorite: (clip: ClipInfo) => void;
  } = $props();

  // Reordering thousands of cards with flip stalls the grid, so big libraries render without it.
  const FLIP_MAX_CLIPS = 300;
  let animateFlip = $derived(clips.length <= FLIP_MAX_CLIPS);

  // Clips arrive newest first; group consecutive clips by day (or by game), remembering each
  // clip's index.
  let groups = $derived.by(() => {
    const out: { key: string; label: string; items: { clip: ClipInfo; index: number }[] }[] = [];
    if (groupBy === 'game') {
      const index = new Map(clips.map((c, i) => [c, i]));
      for (const g of groupByGame(clips)) out.push({ key: g.key, label: g.label, items: g.items.map((clip) => ({ clip, index: index.get(clip)! })) });
      return out;
    }
    clips.forEach((clip, index) => {
      const label = dayLabel(clip.modifiedMs);
      if (out.at(-1)?.label !== label) out.push({ key: `day:${label}`, label, items: [] });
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
    onopen={(e) => onopen(index, e)}
    oncontext={(e) => oncontext(clip, e)}
    onfavorite={() => onfavorite(clip)}
  />
{/snippet}

{#each groups as group (group.key)}
  <section in:fade|global>
    <h2>{group.label} <span><Slice text={String(group.items.length)} /></span></h2>
    <div class="grid">
      <!-- Two variants: an animate: directive measures every card on each update, even at 0 ms. -->
      {#if animateFlip}
        {#each group.items as { clip, index }, i (clip.path)}
          <div animate:flip={{ duration: flipDuration() }} in:pop|global={{ delay: Math.min(i, 12) * 25, y: 14 }} out:shrink>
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
    /* Paint containment clips at the padding box: leave room for the card's hover lift and
       2px ring at the group edges, and cancel it out with a negative margin. */
    padding: 4px;
    margin: -4px;
  }
  section + section { margin-top: 32px; } /* 36px gap minus the 4px+4px compensation */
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
