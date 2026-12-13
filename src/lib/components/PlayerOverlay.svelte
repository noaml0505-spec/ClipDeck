<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { assetUrl, editClip, exportAudio, onEditProgress, type ClipInfo, type EditSpec } from '$lib/api';
  import { formatTime } from '$lib/format';
  import { MultiTrackPlayer } from '$lib/player/MultiTrackPlayer';
  import { audio } from '$lib/player/shared';
  import type { Stem } from '$lib/trackLayout';
  import EditPanel from './EditPanel.svelte';
  import Icon from './Icon.svelte';
  import Slice from './Slice.svelte';
  import Switch from './Switch.svelte';
  import { DUR, fade, pop, reveal, rise, zoom } from '$lib/motion';

  let { clips, index, favorite, from = null, onclose, onnavigate, onfavorite, oncopy, onrename, ondelete, onedited }: {
    clips: ClipInfo[];
    index: number;
    favorite: boolean;
    /** The card thumbnail it was opened from (zooms out of it), or null. */
    from?: DOMRect | null;
    onclose: () => void;
    onnavigate: (index: number) => void;
    onfavorite: () => void;
    oncopy: () => Promise<void>;
    onrename: () => void;
    ondelete: () => void;
    /** An edit produced `path` (a new clip, or the replaced original). */
    onedited: (path: string) => void;
  } = $props();

  let video: HTMLVideoElement;
  let player: MultiTrackPlayer | null = null;
  // While the closing animation plays the clip may already be gone; keep showing the last one.
  let lastClip: ClipInfo | undefined;
  let clip = $derived.by(() => {
    const c = clips[index];
    if (c) lastClip = c;
    return (c ?? lastClip)!;
  });

  let time = $state(0);
  let duration = $state(0);
  let paused = $state(false);
  let firstFrame = $state(false);
  // The screen takes the video's own shape, so there are no black side bars.
  let ratio = $state(16 / 9);
  let stems = $state<Stem[]>([]);
  let enabled = $state<boolean[]>([]);
  // Remembered across clips and app restarts.
  const VOLUME_KEY = 'clipdeck.volume';
  const savedVolume = Number(localStorage.getItem(VOLUME_KEY));
  let volume = $state(localStorage.getItem(VOLUME_KEY) !== null && savedVolume >= 0 && savedVolume <= 1 ? savedVolume : 1);
  let raf = 0;
  let loadedKey = '';

  let mode = $state<'play' | 'edit' | 'export'>('play');
  let progress = $state<number | null>(null);
  let actionError = $state('');
  let copied = $state(false);
  let exportKeep = $state<boolean[]>([]);
  let exportedTo = $state('');
  // Preview plays the kept parts back to back, jumping over the cut ones.
  let preview: { parts: { start: number; end: number }[]; i: number } | null = null;

  function load(c: ClipInfo) {
    const key = `${c.path}|${c.modifiedMs}`;
    if (!video || key === loadedKey) return;
    // Recreated after release() (delete/replace let go of the file).
    if (!player) {
      player = new MultiTrackPlayer(video, audio().ctx, audio().cache);
      player.setVolume(volume);
    }
    loadedKey = key;
    firstFrame = false;
    mode = 'play';
    actionError = '';
    exportedTo = '';
    player.load(c, assetUrl(c.path));
    stems = player.stems;
    enabled = stems.map(() => true);
    audio().cache.prefetch([clips[index - 1], clips[index + 1]].filter(Boolean));
  }

  /** Let go of the video file (Windows won't move or delete a file that is open). */
  export function release() {
    player?.destroy();
    player = null;
    loadedKey = '';
  }

  /** Re-open the current clip after a release() whose operation failed. */
  export function restore() {
    load(clip);
  }

  onMount(() => {
    load(clip);
    const unlisten = onEditProgress((p) => {
      if (p.path === clip.path && progress !== null) progress = p.ratio;
    });
    const loop = () => {
      if (player) {
        time = player.currentTime;
        duration = player.duration || clip.duration;
        paused = player.paused;
        if (preview && (paused || mode !== 'edit')) preview = null;
        else if (preview && time >= preview.parts[preview.i].end) {
          const next = preview.parts[++preview.i];
          if (next) player.seek(next.start);
          else {
            player.pause();
            preview = null;
          }
        }
      }
      raf = requestAnimationFrame(loop);
    };
    raf = requestAnimationFrame(loop);
    return () => unlisten.then((f) => f());
  });

  onDestroy(() => {
    cancelAnimationFrame(raf);
    player?.destroy();
    player = null;
  });

  $effect(() => load(clip));

  async function copy() {
    actionError = '';
    try {
      await oncopy();
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch (e) {
      actionError = String(e);
    }
  }

  async function save(spec: EditSpec, replace: boolean) {
    actionError = '';
    progress = 0;
    player?.pause();
    if (replace) release();
    try {
      const out = await editClip(clip.path, spec, replace);
      mode = 'play';
      onedited(out);
    } catch (e) {
      actionError = `Trim failed: ${e}`;
      if (replace) load(clip); // re-attach to the untouched original
    } finally {
      progress = null;
    }
  }

  let lastVolume = 1;
  function setVolume(v: number) {
    volume = v;
    player?.setVolume(v);
    localStorage.setItem(VOLUME_KEY, String(v));
  }
  function toggleMute() {
    if (volume > 0) {
      lastVolume = volume;
      setVolume(0);
    } else setVolume(lastVolume || 1);
  }

  function openExport() {
    mode = mode === 'export' ? 'play' : 'export';
    exportKeep = stems.map(() => true);
    exportedTo = '';
    actionError = '';
  }

  async function doExport() {
    const tracks = stems.filter((_, i) => exportKeep[i]).map((s) => s.track);
    actionError = '';
    progress = 0;
    try {
      exportedTo = await exportAudio(clip.path, tracks);
    } catch (e) {
      actionError = `Export failed: ${e}`;
    } finally {
      progress = null;
    }
  }

  function onKey(e: KeyboardEvent) {
    // A dialog or menu on top owns the keyboard.
    if (e.defaultPrevented || document.querySelector('[aria-modal="true"], [role="menu"]')) return;
    if (e.key === 'Escape') {
      if (progress !== null) return;
      if (mode !== 'play') mode = 'play';
      else onclose();
    } else if (e.key === ' ' && !(e.target instanceof HTMLInputElement) && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault();
      player?.toggle();
    }
  }

  const progressPct = $derived(duration ? (time / duration) * 100 : 0);
  const fileName = (p: string) => p.split(/[\\/]/).pop();
</script>

<svelte:window onkeydown={onKey} />

<div class="backdrop" onclick={() => progress === null && onclose()} role="presentation" transition:fade={{ duration: DUR.slow }}></div>

<div class="panel" role="dialog" aria-label={clip.name} in:zoom={{ from }} out:pop={{ duration: DUR.slow, from: 0.94, y: 18 }}>
  <header>
    {#key clip.path}<button class="title" onclick={onrename} title="Rename" in:rise={{ y: 6 }}><span class="tname">{clip.name}</span><span class="pencil"><Icon name="pencil" size={14} /></span></button>{/key}
    <div class="tools">
      <button class="tool fav" class:on={favorite} onclick={onfavorite} title={favorite ? 'Remove from favorites' : 'Add to favorites'}>
        {#key favorite}<span class="ico" in:pop={{ from: 0.5, y: 0, spring: true, duration: DUR.slow }}><Icon name={favorite ? 'star-filled' : 'star'} /></span>{/key}
      </button>
      <button class="tool copy" onclick={copy} title="Copy file (paste into Discord)">
        {#key copied}<span class="ico" in:pop={{ from: 0.5, y: 0, spring: true }}><Icon name={copied ? 'check' : 'copy'} /></span>{/key}{#if copied}<span transition:reveal={{ duration: DUR.fast }} class="copied">Copied</span>{/if}
      </button>
      <button class="tool trim" class:on={mode === 'edit'} onclick={() => (mode = mode === 'edit' ? 'play' : 'edit')} disabled={progress !== null} title="Trim and audio tracks">
        <span class="ico"><Icon name="trim" /></span>
      </button>
      <button class="tool exp" class:on={mode === 'export'} onclick={openExport} disabled={progress !== null} title="Export audio">
        <span class="ico"><Icon name="music" /></span>
      </button>
      <button class="tool danger" onclick={ondelete} disabled={progress !== null} title="Delete">
        <span class="ico"><Icon name="trash" /></span>
      </button>
      <span class="sep"></span>
      <button class="tool close" onclick={onclose} disabled={progress !== null} aria-label="Close player"><span class="x">✕</span></button>
    </div>
  </header>

  <div class="stage">
    <button class="nav prev" disabled={index === 0 || progress !== null} onclick={() => onnavigate(index - 1)} aria-label="Previous clip">‹</button>
    <div class="screen" style="--ratio: {ratio}">
      {#if !clip.hasVideo}
        <div class="poster audio-only">Audio only</div>
      {:else if clip.thumb && !firstFrame}
        {#key clip.path}<img class="poster" src={assetUrl(clip.thumb)} alt="" in:fade={{ duration: DUR.base }} out:fade={{ duration: DUR.slow }} />{/key}
      {/if}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video bind:this={video} class:ready={firstFrame} onloadedmetadata={() => { if (video?.videoWidth && video.videoHeight) ratio = video.videoWidth / video.videoHeight; }} onloadeddata={() => (firstFrame = true)} onclick={() => player?.toggle()} playsinline></video>
    </div>
    <button class="nav next" disabled={index === clips.length - 1 || progress !== null} onclick={() => onnavigate(index + 1)} aria-label="Next clip">›</button>
  </div>

  <div class="controls">
    <button class="play" onclick={() => player?.toggle()} aria-label={paused ? 'Play' : 'Pause'}>
      {#key paused}<span class="ico" in:pop={{ from: 0.4, y: 0, spring: true, duration: DUR.slow }}>{#if paused}
        <svg viewBox="0 0 24 24" width="18" height="18"><path d="M7 4.5v15l12.5-7.5z" fill="currentColor" /></svg>
      {:else}
        <svg viewBox="0 0 24 24" width="18" height="18"><path d="M6 4h4v16H6zM14 4h4v16h-4z" fill="currentColor" /></svg>
      {/if}</span>{/key}
    </button>
    <span class="clock"><Slice text={`${formatTime(time)} / ${formatTime(duration)}`} /></span>
    {#if mode !== 'edit'}
      <input class="seek" type="range" min="0" max={duration || 0} step="0.01" value={time} style="--p: {progressPct}%"
        oninput={(e) => player?.seek(+e.currentTarget.value)} aria-label="Seek" />
    {:else}
      <span class="seek"></span>
    {/if}
    <div class="volume">
      <button class="mute" onclick={toggleMute} aria-label={volume > 0 ? 'Mute' : 'Unmute'} title={volume > 0 ? 'Mute' : 'Unmute'}>
        <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <path d="M4 9.5v5h3.5L12 18V6L7.5 9.5z" />
          <path class="vol-part" class:on={volume > 0} d="M15 9.5a3.5 3.5 0 0 1 0 5" />
          <path class="vol-part" class:on={volume > 0.5} d="M17.5 7a7 7 0 0 1 0 10" />
          <path class="vol-part" class:on={volume === 0} d="M15.5 9.5l5 5M20.5 9.5l-5 5" />
        </svg>
      </button>
      <input type="range" min="0" max="1" step="0.01" bind:value={volume} style="--p: {volume * 100}%"
        oninput={() => setVolume(volume)} aria-label="Volume" />
    </div>
  </div>

  {#if mode === 'edit'}
    {#key clip.path}
      <div in:rise|global={{ y: 14 }}>
      <EditPanel
        {duration}
        {time}
        {stems}
        {progress}
        error={actionError}
        onseek={(t) => player?.seek(t)}
        onpreview={(parts) => { player?.seek(parts[0].start); player?.play(); preview = { parts, i: 0 }; }}
        onsave={save}
        oncancel={() => { mode = 'play'; actionError = ''; }}
      />
      </div>
    {/key}
  {:else}
    <div class="bottom" in:rise|global={{ y: 14 }}>
      {#if stems.length > 1}
        <div class="stems" role="group" aria-label="Audio tracks">
          {#each stems as stem, i (stem.track)}
            <Switch label={stem.label} bind:checked={enabled[i]} onchange={(on) => player?.setStemEnabled(i, on)} />
          {/each}
        </div>
      {/if}
      {#if mode === 'export'}
        <div class="export" transition:reveal>
          {#if stems.length > 1}
            {#each stems as stem, i (stem.track)}
              <Switch label={stem.label} bind:checked={exportKeep[i]} disabled={progress !== null} />
            {/each}
          {/if}
          {#if progress !== null}
            <span class="muted" in:fade>Exporting… {Math.round(progress * 100)}%</span>
          {:else}
            <button class="primary" onclick={doExport} disabled={stems.length === 0 || !exportKeep.some(Boolean)}>Export MP3</button>
          {/if}
          {#if exportedTo}<span class="muted" in:pop={{ y: 4 }}>Saved {fileName(exportedTo)} next to the clip</span>{/if}
        </div>
      {/if}
      {#if actionError}<p class="error" transition:reveal>{actionError}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 10; background: rgb(8 9 12 / 0.72); backdrop-filter: blur(6px); }
  .panel {
    position: fixed;
    z-index: 11;
    inset: 4vh 5vw;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 12px 18px 16px;
    background: var(--glass-fill), rgb(20 22 30 / 0.55);
    backdrop-filter: var(--glass-blur);
    border-radius: var(--r-2xl);
    corner-shape: squircle;
    box-shadow: var(--glass-rim), 0 30px 80px rgb(0 0 0 / 0.5);
  }
  header { display: flex; align-items: center; gap: 12px; }
  button { border: 0; background: none; cursor: pointer; }
  button:disabled { opacity: 0.35; cursor: default; }
  .title {
    flex: 1;
    min-width: 0;
    padding: 4px 8px;
    margin-left: -8px;
    border-radius: var(--r-sm);
    corner-shape: squircle;
    text-align: left;
    font: 600 16px var(--font-display);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .title:hover { background: var(--surface-2); }
  .tools { display: flex; align-items: center; gap: 2px; }
  .tool { display: flex; align-items: center; gap: 6px; color: var(--muted); padding: 6px 8px; border-radius: var(--r-md); corner-shape: squircle; font-size: 13px; }
  .tool:hover:not(:disabled) { color: var(--text); background: var(--surface-2); }
  .tool.on { color: var(--amber); background: rgb(245 180 60 / 0.12); }
  .title { display: flex; align-items: center; gap: 8px; }
  .tname { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pencil { display: grid; flex: none; color: var(--muted); opacity: 0; transform: translateX(-6px) rotate(-20deg); transition: opacity var(--dur) var(--ease-out), transform var(--dur-slow) var(--ease-spring); }
  .title:hover .pencil { opacity: 1; transform: none; }
  .x { display: inline-block; transition: transform var(--dur-slow) var(--ease-spring); }
  .close:hover:not(:disabled) .x { transform: rotate(90deg) scale(1.1); }
  .mute { display: grid; padding: 4px; border: 0; border-radius: var(--r-sm); corner-shape: squircle; background: none; color: var(--muted); cursor: pointer; }
  .mute:hover { color: var(--text); background: var(--surface-2); }
  .vol-part { opacity: 0; transform: scale(0.4); transform-box: fill-box; transform-origin: left center; transition: opacity var(--dur) var(--ease-out), transform var(--dur-slow) var(--ease-spring); }
  .vol-part.on { opacity: 1; transform: none; }
  .tool.danger:hover:not(:disabled) .ico { animation: wiggle 400ms var(--ease-out); }
  @keyframes wiggle { 25% { transform: rotate(-12deg); } 50% { transform: rotate(10deg); } 75% { transform: rotate(-6deg); } }
  .ico { display: grid; }
  .copied { overflow: hidden; white-space: nowrap; }
  /* Every tool moves its own way. */
  .fav:hover:not(:disabled) .ico { animation: mv-twirl 560ms var(--ease-spring); }
  .copy:hover:not(:disabled) .ico { animation: mv-hop-diag 480ms var(--ease-out); }
  .trim:hover:not(:disabled) .ico { animation: mv-snip 560ms var(--ease-out); }
  .exp:hover:not(:disabled) .ico { animation: mv-dance 560ms var(--ease-out); }
  .mute:hover svg { animation: mv-buzz 420ms var(--ease-out); }
  .title:hover .tname { translate: 3px 0; }
  .tname { transition: translate var(--dur) var(--ease-spring); }
  .ico { transition: transform var(--dur) var(--ease-spring); }
  video { opacity: 0; transition: opacity var(--dur-slow) var(--ease-out); }
  video.ready { opacity: 1; }
  .nav { transition: transform var(--dur) var(--ease-spring), color var(--dur) var(--ease-out), background-color var(--dur) var(--ease-out), opacity var(--dur); }
  .prev:hover:not(:disabled) { animation: mv-nudge-l 520ms var(--ease-out); }
  .next:hover:not(:disabled) { animation: mv-nudge-r 520ms var(--ease-out); }
  .play { transition: transform var(--dur) var(--ease-spring), box-shadow var(--dur) var(--ease-out), scale var(--dur-fast) var(--ease-spring); }
  .play:hover { box-shadow: 0 0 0 6px rgb(231 233 239 / 0.08); }
  /* Play moves forward, the direction the video goes. */
  .play:hover .ico { animation: mv-nudge-r 520ms var(--ease-out); }
  .title { transition: background-color var(--dur) var(--ease-out); }
  .primary { transition: filter var(--dur) var(--ease-out), transform var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring); }
  .primary:hover:not(:disabled) { filter: brightness(1.08); animation: mv-jelly 560ms var(--ease-out), mv-glow 700ms var(--ease-out); }
  input[type='range']::-webkit-slider-thumb { transition: transform var(--dur) var(--ease-spring); }
  input[type='range']:hover::-webkit-slider-thumb { transform: scale(1.35); }
  input[type='range']:active::-webkit-slider-thumb { transform: scale(1.6); }
  .tool.danger:hover:not(:disabled) { color: #ff8a7a; }
  .sep { width: 1px; height: 20px; margin: 0 6px; background: var(--line); }

  .stage { flex: 1; min-height: 0; display: flex; align-items: center; justify-content: space-between; gap: 8px; container-type: size; }
  /* As large as fits between the arrows, in the video's own aspect ratio. */
  .screen {
    position: relative;
    flex: none;
    width: min(calc(100cqw - 96px), calc(100cqh * var(--ratio)));
    aspect-ratio: var(--ratio);
    background: #000;
    border-radius: var(--r-lg);
    corner-shape: squircle;
    overflow: hidden;
    box-shadow: 0 0 0 1px rgb(255 255 255 / 0.1), 0 12px 40px rgb(0 0 0 / 0.45);
  }
  video, .poster { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .poster { z-index: 1; }
  .audio-only { display: grid; place-items: center; color: var(--muted); pointer-events: none; }
  .nav { width: 40px; height: 64px; border-radius: var(--r-md); corner-shape: squircle; font-size: 30px; line-height: 1; color: var(--muted); }
  .nav:hover:not(:disabled) { color: var(--text); background: var(--surface-2); }
  .nav:disabled { opacity: 0.25; }

  .controls { display: flex; align-items: center; gap: 14px; padding: 0 48px; }
  .play { display: grid; place-items: center; width: 38px; height: 38px; border-radius: 50%; background: var(--text); color: var(--bg); }
  .clock { font-variant-numeric: tabular-nums; color: var(--muted); font-size: 13px; min-width: 84px; }
  .volume { display: flex; align-items: center; gap: 6px; color: var(--muted); }
  .volume input { width: 90px; }
  input[type='range'] { -webkit-appearance: none; appearance: none; height: 18px; background: transparent; cursor: pointer; }
  .seek { flex: 1; }
  input[type='range']::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: var(--r-xs);
    corner-shape: squircle;
    background: linear-gradient(to right, var(--amber) var(--p), var(--line) var(--p));
  }
  input[type='range']::-webkit-slider-thumb { -webkit-appearance: none; width: 12px; height: 12px; margin-top: -4px; border-radius: 50%; background: var(--amber); }

  .bottom { display: flex; flex-direction: column; gap: 10px; padding: 0 48px; min-height: 34px; }
  .stems, .export { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .stems { gap: 14px; }
  .export { gap: 14px; }
  .primary { background: var(--amber); color: #1a1406; font-weight: 600; border-radius: var(--r-md); corner-shape: squircle; padding: 7px 13px; }
  .muted { color: var(--muted); font-size: 13px; }
  .error { margin: 0; color: #ff8a7a; }
</style>
