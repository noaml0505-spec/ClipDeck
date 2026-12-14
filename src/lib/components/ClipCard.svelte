<script lang="ts">
  import { assetUrl, type ClipInfo } from '$lib/api';
  import { result } from '$lib/feedback';
  import { clockTime, formatTime } from '$lib/format';
  import { gameLabel, UNTAGGED } from '$lib/games';

  import Icon from './Icon.svelte';
  import Slice from './Slice.svelte';

  let { clip, favorite, selected = false, download = null, onopen, oncontext, onfavorite }: {
    clip: ClipInfo;
    /** Download progress (0..1) while this cloud clip downloads to play; null otherwise. */
    download?: number | null;
    favorite: boolean;
    /** Part of the multi-selection: a ring draws in around it and a check pops in the corner. */
    selected?: boolean;
    /** Gets the click, so Ctrl/Shift+click can select instead of opening. `from` measures the
     *  thumbnail (once, only when asked), so the player can zoom out of it. */
    onopen: (e: MouseEvent, from: () => DOMRect) => void;
    oncontext: (e: MouseEvent) => void;
    /** Resolves true once the favorite was really saved. */
    onfavorite: () => Promise<boolean>;
  } = $props();

  let loaded = $state(false);
  let game = $derived(gameLabel(clip));
  let thumb: HTMLDivElement;

  // Bumped only when a favorite was really added, so the burst never plays on a failure.
  let burst = $state(0);
  async function star() {
    const adding = !favorite;
    if ((await onfavorite()) && adding) burst++;
  }
</script>

<div class="card" class:selected>
<button class="open" data-no-ripple onclick={(e) => onopen(e, () => thumb.getBoundingClientRect())} onmousedown={(e) => e.shiftKey && e.preventDefault()} oncontextmenu={(e) => { e.preventDefault(); oncontext(e); }} title={clip.name}>
  <div class="frame">
    <div class="thumb" bind:this={thumb}>
      {#if clip.thumb}
        <img src={assetUrl(clip.thumb)} alt="" loading="lazy" decoding="async" draggable="false" class:loaded onload={() => (loaded = true)} />
      {:else if !clip.hasVideo}
        <div class="audio-only">
          <svg viewBox="0 0 48 24" width="56" height="28" aria-hidden="true">
            {#each [6, 14, 20, 10, 17, 8, 22, 12, 16, 6] as h, i}
              <rect x={i * 5 + 0.5} y={12 - h / 2} width="2.5" height={h} rx="1.2" fill="currentColor" />
            {/each}
          </svg>
          <span>Audio only</span>
        </div>
      {:else}
        <div class="placeholder"></div>
      {/if}
      {#if download !== null}
        <span class="dl" role="progressbar" aria-label="Downloading" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(download * 100)}>
          <svg viewBox="0 0 36 36" width="40" height="40" aria-hidden="true">
            <circle class="dl-track" cx="18" cy="18" r="15" />
            <circle class="dl-fill" cx="18" cy="18" r="15" pathLength="1" style:stroke-dashoffset={1 - download} />
          </svg>
        </span>
      {/if}
      <span class="hover-play" class:hidden={download !== null} aria-hidden="true">
        <svg viewBox="0 0 24 24" width="22" height="22"><path d="M8 5.5v13l10.5-6.5z" fill="currentColor" /></svg>
      </span>
      {#if game !== UNTAGGED}<span class="game" class:none={clip.game === null}>{game}</span>{/if}
      <span class="duration" class:cloud={clip.cloud}>
        {#if clip.cloud}<svg class="cloud-ico" viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><title>In the cloud: downloads when you play it</title><path d="M7 18.5h10.5a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.6 9.6 4.5 4.5 0 0 0 7 18.5z" /></svg>{/if}
        {#if clip.duration > 0}<Slice text={formatTime(clip.duration)} />{/if}
      </span>
    </div>
    <span class="sel-ring" aria-hidden="true"></span>
    <span class="sel-check" aria-hidden="true">
      <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path pathLength="1" d="m5 12.5 4.5 4.5L19 7.5" /></svg>
    </span>
  </div>
  <div class="meta">
    <span class="name">{clip.name}</span>
    <span class="time"><Slice text={clockTime(clip.modifiedMs)} /></span>
  </div>
</button>
<button
  class="star"
  class:on={favorite}
  data-no-ripple
  aria-pressed={favorite}
  aria-label={favorite ? 'Remove from favorites' : 'Add to favorites'}
  title={favorite ? 'Remove from favorites' : 'Add to favorites'}
  use:result={{ kind: 'burst', key: burst || null }}
  onclick={star}
>
  <span class="icon"><Icon name={favorite ? 'star-filled' : 'star'} size={15} /></span>
  {#if burst}{#key burst}<span class="sparks" aria-hidden="true">{#each Array(8) as _, i}<i style:--a="{i * 45}deg"></i>{/each}</span>{/key}{/if}
</button>
</div>

<style>
  /* Hover: the card lifts 3px, its shadow deepens and the picture zooms in a little. CSS only, so
     thousands of cards cost nothing until one is hovered. */
  .card { position: relative; transition: translate 300ms var(--ease-out); }
  .card:hover { translate: 0 -3px; }
  .open {
    position: relative;
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius-thumb);
    corner-shape: squircle;
    background: none;
    text-align: left;
    cursor: pointer;
  }
  /* The card's own lift and shadow are the effect, not the base button's; press dips to 0.97. */
  .open:hover:not(:disabled) { translate: none; }
  .open:active:not(:disabled) { translate: none; scale: 0.97; box-shadow: none; }
  .frame { position: relative; }
  .thumb {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius-thumb);
    corner-shape: squircle;
    overflow: hidden;
    background: var(--glass-fill);
    box-shadow: var(--glass-rim), var(--elev-1);
    transition: box-shadow 300ms var(--ease-out);
  }
  .card:hover .thumb { box-shadow: var(--glass-rim), 0 14px 30px rgb(0 0 0 / 0.45); }
  .open:active .thumb { box-shadow: var(--glass-rim), var(--press-shadow); }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    opacity: 0;
    transform: scale(1.02);
    transition: opacity var(--dur-slow) var(--ease-out), transform 420ms var(--ease-out);
  }
  img.loaded { opacity: 1; transform: none; }
  .card:hover img.loaded { transform: scale(1.03); }
  .name { transition: color var(--dur) var(--ease-out); }
  .card:hover .name { color: #fff; }
  .duration { transition: background-color var(--dur) var(--ease-out); }
  .card:hover .duration { background: rgb(10 12 16 / 0.92); }
  .audio-only svg rect { transform-origin: center; transform-box: fill-box; transition: transform var(--dur-slow) var(--ease-spring); }
  .card:hover .audio-only svg rect { transform: scaleY(1.25); }
  .audio-only {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: 12px;
  }
  .placeholder {
    position: absolute;
    inset: 0;
    background: linear-gradient(100deg, var(--surface) 40%, var(--surface-2) 50%, var(--surface) 60%) 0 0 / 300% 100%;
    animation: shimmer 1.4s linear infinite;
  }
  @keyframes shimmer { to { background-position: -150% 0; } }

  /* Selection: a ring draws in around the thumbnail (a sweep revealing it, starting top-left) and
     a check pops into the corner. Only cards whose state changed transition; Library turns the
     transitions off (.sel-instant) when one change selects more than 300 cards at once. The ring
     sits 4px outside the thumbnail, so its radius is the thumbnail's + 4px (concentric). */
  .sel-ring {
    position: absolute;
    inset: -12px;
    z-index: 2;
    pointer-events: none;
    opacity: 0;
    /* Hidden (not painted) once fully undrawn, so idle cards don't rasterise a masked glow. */
    visibility: hidden;
    --sweep: 0deg;
    mask: conic-gradient(from -60deg, #000 var(--sweep), transparent 0);
    transition: opacity 160ms var(--ease-out), --sweep 420ms var(--ease-out), visibility 0s 420ms;
  }
  .sel-ring::before {
    content: '';
    position: absolute;
    inset: 8px;
    border: 3px solid var(--amber);
    border-radius: calc(var(--r-xl) - 4px);
    corner-shape: squircle;
    box-shadow: 0 0 8px rgb(245 180 60 / 0.5);
  }
  .card.selected .sel-ring { opacity: 1; visibility: visible; --sweep: 360deg; transition-delay: 0s; }
  .sel-check {
    position: absolute;
    top: -8px;
    left: -8px;
    z-index: 3;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--amber);
    color: #1a1406;
    box-shadow: var(--elev-2);
    pointer-events: none;
    opacity: 0;
    transform: scale(0.3);
    transition: opacity 160ms var(--ease-out), transform 300ms var(--ease-spring);
  }
  .sel-check path { stroke-dasharray: 1; stroke-dashoffset: 1; transition: stroke-dashoffset 340ms var(--ease-out) 60ms; }
  .card.selected .sel-check { opacity: 1; transform: none; }
  .card.selected .sel-check path { stroke-dashoffset: 0; }
  :global(.sel-instant) .sel-ring,
  :global(.sel-instant) .sel-check,
  :global(.sel-instant) .sel-check path { transition: none; }

  /* Star, top-right: hidden above the thumbnail, drops in when the card is hovered; twirls on
     hover; fills and throws sparks once the favorite has really been saved. */
  .star {
    position: absolute;
    right: 6px;
    top: 6px;
    z-index: 3;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: #fff;
    background: rgb(10 12 16 / 0.55);
    backdrop-filter: blur(10px);
    cursor: pointer;
    opacity: 0;
    transform: translateY(-16px) scale(0.85);
    transition:
      opacity 140ms ease,
      transform 320ms cubic-bezier(0.34, 1.7, 0.64, 1),
      scale var(--dur-fast) var(--ease-spring),
      translate var(--dur) var(--ease-spring),
      box-shadow var(--dur) var(--ease-out),
      color 160ms ease,
      background-color 160ms ease;
  }
  .card:hover .star, .star:focus-visible, .star.on { opacity: 1; transform: none; }
  .star:hover { color: var(--amber); background: rgb(10 12 16 / 0.8); }
  .star:active:not(:disabled) { scale: 0.88; box-shadow: var(--press-shadow); }
  .star.on { color: var(--amber); }
  .icon { display: grid; }
  .star:hover .icon { animation: mv-twirl 560ms var(--ease-spring); }
  .star:global(.result-burst) .icon { animation: star-pop 380ms var(--ease-spring); }
  .star:global(.result-burst.result-fade) .icon { animation: none; filter: drop-shadow(0 0 4px rgb(245 180 60 / 0.8)); }
  @keyframes star-pop { from { transform: scale(0.6); } 60% { transform: scale(1.25); } to { transform: scale(1); } }
  .sparks { position: absolute; left: 50%; top: 50%; width: 0; height: 0; pointer-events: none; }
  .sparks i {
    position: absolute;
    left: -2.5px;
    top: -2.5px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--amber);
    opacity: 0;
    animation: spark 520ms var(--ease-out);
  }
  @keyframes spark {
    from { opacity: 1; transform: rotate(var(--a)) translateX(0) scale(1); }
    to { opacity: 0; transform: rotate(var(--a)) translateX(18px) scale(0.3); }
  }

  /* A play button that grows out of the middle of the thumbnail on hover. */
  .hover-play {
    position: absolute;
    left: 50%;
    top: 50%;
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    margin: -26px 0 0 -26px;
    padding-left: 3px;
    border-radius: 50%;
    color: #1a1406;
    background: rgb(245 180 60 / 0.92);
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.45);
    opacity: 0;
    transform: scale(0.5);
    transition: opacity var(--dur) var(--ease-out), transform var(--dur-slow) var(--ease-spring);
    pointer-events: none;
  }
  .card:hover .hover-play { opacity: 1; transform: none; }
  .card:active .hover-play { transform: scale(0.9); }
  .thumb::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(to top, rgb(0 0 0 / 0.45), transparent 45%);
    opacity: 0;
    transition: opacity var(--dur) var(--ease-out);
    pointer-events: none;
  }
  .card:hover .thumb::after { opacity: 1; }
  .duration, .hover-play, .game, .dl { z-index: 1; }
  .duration.cloud { display: inline-flex; align-items: center; gap: 4px; }
  .cloud-ico { color: var(--muted); flex: none; }
  .hover-play.hidden { visibility: hidden; }
  /* Download ring: the accent arc fills as the clip downloads. */
  .dl {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgb(8 9 12 / 0.35);
  }
  .dl svg { transform: rotate(-90deg); filter: drop-shadow(0 2px 6px rgb(0 0 0 / 0.5)); }
  .dl circle { fill: none; stroke-width: 3; }
  .dl-track { stroke: rgb(255 255 255 / 0.18); }
  .dl-fill { stroke: var(--accent); stroke-linecap: round; stroke-dasharray: 1; transition: stroke-dashoffset 120ms linear; }
  @media (prefers-reduced-motion: reduce) { .dl-fill { transition: none; } }
  /* Game pill, bottom-left; leaves room for the duration on the right. */
  .game {
    position: absolute;
    left: 8px;
    bottom: 8px;
    max-width: calc(100% - 80px);
    padding: 1px 8px;
    border-radius: 999px;
    background: rgb(10 12 16 / 0.78);
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: background-color var(--dur) var(--ease-out), color var(--dur) var(--ease-out);
  }
  .game.none { color: var(--muted); }
  .card:hover .game { background: rgb(10 12 16 / 0.92); }
  .duration {
    position: absolute;
    right: 8px;
    bottom: 8px;
    padding: 1px 6px;
    border-radius: var(--r-sm);
    corner-shape: squircle;
    background: rgb(10 12 16 / 0.78);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .meta {
    display: flex;
    gap: 8px;
    align-items: baseline;
    padding: 8px 2px 0;
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 13.5px;
  }
  .time { color: var(--muted); font-size: 12px; font-variant-numeric: tabular-nums; }
</style>
