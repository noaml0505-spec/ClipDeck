<script lang="ts">
  import type { ClipInfo } from '$lib/api';
  import { dayLabel } from '$lib/format';
  import { flip } from 'svelte/animate';
  import { fade, flipDuration, pop, shrink } from '$lib/motion';
  import ClipCard from './ClipCard.svelte';
  import Slice from './Slice.svelte';

  let { clips, favorites, onopen, oncontext, onfavorite }: {
    clips: ClipInfo[];
    favorites: Set<string>;
    onopen: (index: number) => void;
    oncontext: (clip: ClipInfo, e: MouseEvent) => void;
    onfavorite: (clip: ClipInfo) => void;
  } = $props();

  // Clips arrive newest first; group consecutive clips by day, remembering each clip's index.
  let groups = $derived.by(() => {
    const out: { label: string; items: { clip: ClipInfo; index: number }[] }[] = [];
    clips.forEach((clip, index) => {
      const label = dayLabel(clip.modifiedMs);
      if (out.at(-1)?.label !== label) out.push({ label, items: [] });
      out.at(-1)!.items.push({ clip, index });
    });
    return out;
  });
</script>

{#each groups as group (group.label)}
  <section in:fade|global>
    <h2>{group.label} <span><Slice text={String(group.items.length)} /></span></h2>
    <div class="grid">
      {#each group.items as { clip, index }, i (clip.path)}
        <div animate:flip={{ duration: flipDuration() }} in:pop|global={{ delay: Math.min(i, 12) * 25, y: 14 }} out:shrink>
        <ClipCard
          {clip}
          favorite={favorites.has(clip.path.toLowerCase())}
          onopen={() => onopen(index)}
          oncontext={(e) => oncontext(clip, e)}
          onfavorite={() => onfavorite(clip)}
        />
        </div>
      {/each}
    </div>
  </section>
{/each}

<style>
  section + section { margin-top: 36px; }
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
