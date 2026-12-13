<script lang="ts">
  import { assetUrl, type ClipInfo } from '$lib/api';
  import { clockTime, formatTime } from '$lib/format';
  import { gameLabel, UNTAGGED } from '$lib/games';

  import Icon from './Icon.svelte';
  import Slice from './Slice.svelte';

  let { clip, favorite, selected = false, onopen, oncontext, onfavorite }: {
    clip: ClipInfo;
    favorite: boolean;
    /** Part of the multi-selection: drawn with an amber ring. */
    selected?: boolean;
    /** Gets the click, so Ctrl/Shift+click can select instead of opening. */
    onopen: (e: MouseEvent) => void;
    oncontext: (e: MouseEvent) => void;
    onfavorite: () => void;
  } = $props();

  // Replays the pop animation on every click.
  let pops = $state(0);
  let loaded = $state(false);
  let game = $derived(gameLabel(clip));
</script>

<div class="card" class:selected>
<button class="open" onclick={onopen} onmousedown={(e) => e.shiftKey && e.preventDefault()} oncontextmenu={(e) => { e.preventDefault(); oncontext(e); }} title={clip.name}>
  <div class="thumb">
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
    <span class="hover-play" aria-hidden="true">
      <svg viewBox="0 0 24 24" width="22" height="22"><path d="M8 5.5v13l10.5-6.5z" fill="currentColor" /></svg>
    </span>
    {#if game !== UNTAGGED}<span class="game" class:none={clip.game === null}>{game}</span>{/if}
    <span class="duration"><Slice text={formatTime(clip.duration)} /></span>
  </div>
  <div class="meta">
    <span class="name">{clip.name}</span>
    <span class="time"><Slice text={clockTime(clip.modifiedMs)} /></span>
  </div>
</button>
<button
  class="star"
  class:on={favorite}
  aria-pressed={favorite}
  aria-label={favorite ? 'Remove from favorites' : 'Add to favorites'}
  title={favorite ? 'Remove from favorites' : 'Add to favorites'}
  onclick={() => { pops++; onfavorite(); }}
>
  {#key pops}<span class="icon" class:pop={pops > 0}><Icon name={favorite ? 'star-filled' : 'star'} size={15} /></span>{/key}
</button>
</div>

<style>
  .card { position: relative; }
  .open {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
    cursor: pointer;
  }
  .thumb {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius-thumb);
    corner-shape: squircle;
    overflow: hidden;
    background: var(--glass-fill);
    box-shadow: var(--glass-rim), 0 8px 24px rgb(0 0 0 / 0.3);
    transition: box-shadow 120ms ease;
  }
  .card:hover .thumb { box-shadow: 0 0 0 2px var(--amber); }
  /* Selected: a steady, thicker ring with a soft glow, so it reads apart from the hover ring. */
  .card.selected .thumb { box-shadow: 0 0 0 3px var(--amber), 0 0 22px rgb(245 180 60 / 0.35); }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    opacity: 0;
    transform: scale(1.02);
    transition: opacity var(--dur-slow) var(--ease-out), transform var(--dur-slow) var(--ease-out);
  }
  img.loaded { opacity: 1; transform: none; }
  .card:hover img.loaded { transform: scale(1.045); }
  .open:active:not(:disabled) { scale: 0.985; }
  .name { transition: color var(--dur) var(--ease-out); }
  .card:hover .name { color: #fff; }
  .duration { transition: background-color var(--dur) var(--ease-out); }
  .card:hover .duration { background: rgb(10 12 16 / 0.92); }
  .audio-only svg rect { transform-origin: center; transform-box: fill-box; transition: transform var(--dur-slow) var(--ease-spring); }
  .card:hover .audio-only svg rect { transform: scaleY(1.25); }
  .thumb { transition: box-shadow var(--dur) var(--ease-out), translate var(--dur) var(--ease-out); }
  .card:hover .thumb, .card:hover .star { translate: 0 -2px; }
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
  /* Hidden above the thumbnail; drops in (with a small bounce) when the card is hovered. */
  .star {
    position: absolute;
    left: 8px;
    top: 8px;
    display: grid;
    padding: 5px;
    border: 0;
    border-radius: var(--r-md);
    corner-shape: squircle;
    color: var(--text);
    background: rgb(10 12 16 / 0.72);
    cursor: pointer;
    opacity: 0;
    transform: translateY(-16px) scale(0.85);
    transition: opacity 140ms ease, transform 320ms cubic-bezier(0.34, 1.7, 0.64, 1), color 160ms ease, background-color 160ms ease;
  }
  .card:hover .star, .star:focus-visible, .star.on { opacity: 1; transform: none; }
  .star:hover { color: var(--amber); background: rgb(10 12 16 / 0.9); }
  .star.on { color: var(--amber); }
  .star:focus-visible { outline: 2px solid var(--amber); outline-offset: 1px; }
  .icon { display: grid; }
  .star:hover .icon:not(.pop) { animation: mv-twirl 560ms var(--ease-spring); }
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
  .duration, .star, .hover-play, .game { z-index: 1; }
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
  .pop { animation: pop 360ms cubic-bezier(0.34, 1.7, 0.64, 1); }
  @keyframes pop { 0% { transform: scale(0.6) rotate(-20deg); } 60% { transform: scale(1.3) rotate(8deg); } 100% { transform: none; } }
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
