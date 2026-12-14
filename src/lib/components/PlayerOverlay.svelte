<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { assetUrl, editClip, exportAudio, onEditProgress, type ClipInfo, type EditSpec } from '$lib/api';
  import { result } from '$lib/feedback';
  import { formatTime } from '$lib/format';
  import { nameError } from '$lib/names';
  import { MultiTrackPlayer } from '$lib/player/MultiTrackPlayer';
  import { audio } from '$lib/player/shared';
  import type { Stem } from '$lib/trackLayout';
  import EditPanel from './EditPanel.svelte';
  import Icon from './Icon.svelte';
  import Slice from './Slice.svelte';
  import Switch from './Switch.svelte';
  import { DUR, fade, pop, rise, unfold, zoom } from '$lib/motion';

  let { clips, index, favorite, from = null, download = null, onclose, onnavigate, onfavorite, oncopy, onrename, ondelete, onedited }: {
    clips: ClipInfo[];
    index: number;
    /** Download progress (0..1) while the shown cloud clip downloads; null otherwise. */
    download?: number | null;
    favorite: boolean;
    /** The card thumbnail it was opened from (zooms out of it, and back into it on close), or null. */
    from?: DOMRect | null;
    onclose: () => void;
    onnavigate: (index: number) => void;
    /** Resolves true once the change was saved. */
    onfavorite: () => Promise<boolean>;
    oncopy: () => Promise<void>;
    /** Rename the shown clip to `name`; rejects with the reason when it fails. */
    onrename: (name: string) => Promise<void>;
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
  let exportKeep = $state<boolean[]>([]);
  let exportedTo = $state('');
  // Preview plays the kept parts back to back, jumping over the cut ones.
  let preview: { parts: { start: number; end: number }[]; i: number } | null = null;

  function load(c: ClipInfo) {
    // A cloud clip plays once the page has downloaded it (the clip then arrives with cloud off);
    // until then nothing may read the file, so the previous clip is let go and the poster shows.
    if (c.cloud) {
      if (loadedKey) release();
      firstFrame = false;
      stems = [];
      return;
    }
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
    // Never a cloud neighbour: reading its audio would download it.
    audio().cache.prefetch([clips[index - 1], clips[index + 1]].filter((n) => n && !n.cloud));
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

  const reducedMotion = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
  const EASE_OUT = 'cubic-bezier(0.22, 1, 0.36, 1)';

  // ---- Press moves and results (approved demo, section E). Results play only on real outcomes. ----

  // The close shrinks back into the card it opened from, while that clip is still the one shown.
  // svelte-ignore state_referenced_locally
  const home = { path: clip.path, rect: from };
  function away(node: Element) {
    return home.rect && clip.path === home.path ? zoom(node, { from: home.rect, duration: 380 }) : fade(node, { duration: DUR.slow });
  }

  /** Set `on` for `ms`; pressing again restarts it. */
  function pulse(set: (on: boolean) => void, ms: number) {
    let id: ReturnType<typeof setTimeout> | undefined;
    return () => {
      clearTimeout(id);
      set(true);
      id = setTimeout(() => set(false), ms);
    };
  }

  // Title: click turns it into a field (Enter or leaving it saves, Esc cancels).
  let renaming = $state(false);
  let renameBusy = $state(false);
  let titleSaved = $state(false);
  let titleBtn = $state<HTMLButtonElement>();
  let titleInput = $state<HTMLInputElement>();
  // While a save, export or rename runs the player stays on this clip (no close, no Prev/Next).
  const locked = $derived(progress !== null || renameBusy);
  const flashSaved = pulse((on) => (titleSaved = on), 900);
  async function startRename() {
    actionError = '';
    renaming = true;
    await tick();
    titleInput?.focus();
    titleInput?.select();
  }
  async function endRename(focusTitle: boolean) {
    renaming = false;
    if (!focusTitle) return;
    await tick();
    titleBtn?.focus();
  }
  async function finishRename(save: boolean, fromBlur = false) {
    if (!renaming || renameBusy || !titleInput) return;
    const name = titleInput.value.trim();
    if (!save || name === clip.name) return endRename(!fromBlur);
    const bad = nameError(name);
    if (bad) {
      actionError = bad;
      if (fromBlur) renaming = false;
      return;
    }
    renameBusy = true;
    actionError = '';
    try {
      await onrename(name);
      await endRename(!fromBlur);
      flashSaved();
    } catch (e) {
      actionError = String(e);
      renameBusy = false;
      // Keep the field open and ready: Enter retries, Esc cancels.
      await tick();
      titleInput?.focus();
      titleInput?.select();
    } finally {
      renameBusy = false;
    }
  }
  function titleKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      finishRename(true);
    } else if (e.key === 'Escape') {
      // The player's own Esc (close) must not run.
      e.preventDefault();
      e.stopPropagation();
      actionError = '';
      finishRename(false);
    }
  }

  // Favorite: sparks burst once the change is saved (and only when it turned on).
  let favPops = $state(0);
  async function toggleFavorite() {
    const turningOn = !favorite;
    if (await onfavorite() && turningOn) favPops++;
  }

  // Copy: a ghost of the icon flies up on press; the "Copied" pill plays once the copy succeeded.
  let copyKey = $state(0);
  function flyGhost(btn: HTMLElement) {
    const icon = btn.querySelector('.ico-main svg');
    if (!icon || reducedMotion()) return;
    const r = icon.getBoundingClientRect();
    const ghost = icon.cloneNode(true) as SVGElement;
    Object.assign(ghost.style, { position: 'fixed', left: `${r.left}px`, top: `${r.top}px`, zIndex: '300', pointerEvents: 'none', color: 'var(--amber)' });
    document.body.append(ghost);
    ghost.animate(
      [{ transform: 'translateY(0) scale(1)', opacity: 0.9 }, { transform: 'translateY(-34px) scale(0.8)', opacity: 0 }],
      { duration: 520, easing: EASE_OUT },
    ).onfinish = () => ghost.remove();
  }
  async function copy(e: MouseEvent) {
    flyGhost(e.currentTarget as HTMLElement);
    actionError = '';
    try {
      await oncopy();
      copyKey++;
    } catch (err) {
      actionError = String(err);
    }
  }

  // Trim: the scissors close, then the edit strip unfolds.
  let snipping = $state(false);
  const snip = pulse((on) => (snipping = on), 200);
  function toggleTrim() {
    snip();
    mode = mode === 'edit' ? 'play' : 'edit';
  }

  // Export audio: sound bars, then the export strip unfolds.
  let waving = $state(false);
  const wave = pulse((on) => (waving = on), 700);

  // Delete: the trash lid lifts on press (the confirm dialog is the page's).
  let lidOpen = $state(false);
  const lift = pulse((on) => (lidOpen = on), 750);
  function remove() {
    lift();
    ondelete();
  }

  // Prev / Next: the frame slides in from that side. Navigation never waits; a repeat restarts it.
  let slide: HTMLDivElement;
  let slideAnim: Animation | null = null;
  function go(dir: -1 | 1) {
    onnavigate(index + dir);
    slideAnim?.cancel();
    slideAnim = reducedMotion()
      ? slide.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 200 })
      : slide.animate([{ transform: `translateX(${dir * 100}%)` }, { transform: 'none' }], { duration: 380, easing: EASE_OUT });
  }

  // Play / Pause: the triangle morphs into two bars (`d` transition).
  const PLAY = ['M8 5 L12.5 7.6 L12.5 16.4 L8 19 Z', 'M12.5 7.6 L19 12 L19 12 L12.5 16.4 Z'];
  const PAUSE = ['M7 5 L10.5 5 L10.5 19 L7 19 Z', 'M13.5 5 L17 5 L17 19 L13.5 19 Z'];
  const ppPaths = $derived(paused ? PLAY : PAUSE);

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
    if (mode !== 'export' && !reducedMotion()) wave();
    mode = mode === 'export' ? 'play' : 'export';
    exportKeep = stems.map(() => true);
    exportedTo = '';
    actionError = '';
  }

  // Export MP3 fills from the real `edit-progress` ratio, then shows a check once it succeeded.
  let exportKey = $state(0);
  async function doExport() {
    const tracks = stems.filter((_, i) => exportKeep[i]).map((s) => s.track);
    actionError = '';
    progress = 0;
    try {
      exportedTo = await exportAudio(clip.path, tracks);
      exportKey++;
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
      if (locked) return;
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

<div class="backdrop" onclick={() => !locked && onclose()} role="presentation" transition:fade={{ duration: DUR.slow }}></div>

<div class="panel" role="dialog" aria-label={clip.name} in:zoom={{ from }} out:away>
  <header>
    {#if renaming}
      <input class="title-in" bind:this={titleInput} value={clip.name} aria-label="Clip name" spellcheck="false" readonly={renameBusy} aria-busy={renameBusy}
        onkeydown={titleKey} onblur={() => finishRename(true, true)} />
    {:else}
      {#key clip.path}<button class="title" class:saved={titleSaved} bind:this={titleBtn} onclick={startRename} title="Rename" in:rise={{ y: 6 }}><span class="tname">{clip.name}</span><span class="pencil"><Icon name="pencil" size={15} /></span></button>{/key}
    {/if}
    <div class="tools">
      <button class="tool fav" class:on={favorite} onclick={toggleFavorite} title={favorite ? 'Remove from favorites' : 'Add to favorites'}
        use:result={{ kind: 'burst', key: favPops || null }}>
        {#key favorite}<span class="ico" in:pop={{ from: 0.6, y: 0, spring: true, duration: DUR.slow }}><Icon name={favorite ? 'star-filled' : 'star'} /></span>{/key}
        <span class="sparks" aria-hidden="true">{#each Array(8) as _, i}<i style:--a="{i * 45}deg"></i>{/each}</span>
      </button>
      <button class="tool copy" onclick={copy} title="Copy file (paste into Discord)" use:result={{ kind: 'pill', key: copyKey || null, ms: 1400 }}>
        <span class="ico"><span class="ico-main"><Icon name="copy" /></span><span class="ico-check"><Icon name="check" /></span></span>
        <span class="pill" aria-hidden="true"><Icon name="check" size={13} />Copied</span>
      </button>
      <button class="tool trim" class:on={mode === 'edit'} class:snipping onclick={toggleTrim} disabled={progress !== null || clip.cloud} title="Trim and audio tracks">
        <span class="ico"><Icon name="trim" /></span>
      </button>
      <button class="tool exp" class:on={mode === 'export'} class:waving onclick={openExport} disabled={progress !== null || clip.cloud} title="Export audio">
        <span class="ico"><span class="ico-main"><Icon name="music" /></span><span class="bars" aria-hidden="true"><span></span><span></span><span></span><span></span></span></span>
      </button>
      <button class="tool danger" class:lid-open={lidOpen} onclick={remove} disabled={progress !== null} title="Delete">
        <span class="ico"><Icon name="trash" /></span>
      </button>
      <span class="sep"></span>
      <button class="tool close" onclick={onclose} disabled={locked} aria-label="Close player">
        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M6.5 6.5l11 11M17.5 6.5l-11 11" /></svg>
      </button>
    </div>
  </header>

  <div class="stage">
    <button class="nav prev" disabled={index === 0 || locked} onclick={() => go(-1)} aria-label="Previous clip"><span class="glyph">‹</span></button>
    <div class="screen" style="--ratio: {ratio}">
      <div class="slide" bind:this={slide}>
        {#if !clip.hasVideo}
          <div class="poster audio-only">Audio only</div>
        {:else if clip.thumb && !firstFrame}
          {#key clip.path}<img class="poster" src={assetUrl(clip.thumb)} alt="" in:fade={{ duration: DUR.base }} out:fade={{ duration: DUR.slow }} />{/key}
        {/if}
        {#if clip.cloud}
          <span class="dl" role="progressbar" aria-label="Downloading" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round((download ?? 0) * 100)} in:fade={{ duration: DUR.base }}>
            <svg viewBox="0 0 36 36" width="64" height="64" aria-hidden="true">
              <circle class="dl-track" cx="18" cy="18" r="15" />
              <circle class="dl-fill" cx="18" cy="18" r="15" pathLength="1" style:stroke-dashoffset={1 - (download ?? 0)} />
            </svg>
            <span class="dl-text">Downloading from the cloud…</span>
          </span>
        {/if}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video bind:this={video} class:ready={firstFrame} onloadedmetadata={() => { if (video?.videoWidth && video.videoHeight) ratio = video.videoWidth / video.videoHeight; }} onloadeddata={() => (firstFrame = true)} onclick={() => player?.toggle()} playsinline></video>
      </div>
    </div>
    <button class="nav next" disabled={index === clips.length - 1 || locked} onclick={() => go(1)} aria-label="Next clip"><span class="glyph">›</span></button>
  </div>

  <div class="controls">
    <button class="play" onclick={() => player?.toggle()} aria-label={paused ? 'Play' : 'Pause'}>
      <svg class="pp" viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="currentColor">
        <path d={ppPaths[0]} style:d={`path("${ppPaths[0]}")`} />
        <path d={ppPaths[1]} style:d={`path("${ppPaths[1]}")`} />
      </svg>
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
        <svg class="vol" viewBox="0 0 24 24" width="18" height="18" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <path d="M4 9.5v5h3.5L12 18V6L7.5 9.5z" />
          <path class="w1" class:off={volume === 0} d="M15 9.5a3.5 3.5 0 0 1 0 5" />
          <path class="w2" class:off={volume <= 0.5} d="M17.5 7a7 7 0 0 1 0 10" />
          <path class="mx" class:on={volume === 0} pathLength="1" d="M15.5 9.5l5 5M20.5 9.5l-5 5" />
        </svg>
      </button>
      <input type="range" min="0" max="1" step="0.01" bind:value={volume} style="--p: {volume * 100}%"
        oninput={() => setVolume(volume)} aria-label="Volume" />
    </div>
  </div>

  {#if mode === 'edit'}
    {#key clip.path}
      <div in:unfold|global={{ delay: 140 }}>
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
        <div class="export" in:unfold={{ delay: waving ? 200 : 0 }} out:fade={{ duration: DUR.fast }}>
          {#if stems.length > 1}
            {#each stems as stem, i (stem.track)}
              <Switch label={stem.label} bind:checked={exportKeep[i]} disabled={progress !== null} />
            {/each}
          {/if}
          <button class="primary b-mp3" class:is-busy={progress !== null} aria-busy={progress !== null} data-no-ripple
            style:--p={progress ?? 0} use:result={{ kind: 'check', key: exportKey || null }}
            onclick={doExport} disabled={progress !== null || stems.length === 0 || !exportKeep.some(Boolean)}>
            <span class="fill" aria-hidden="true"></span>
            <span class="ico" aria-hidden="true">
              <svg class="ico-main" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4.5v10M7.5 10.5 12 15l4.5-4.5M5 19.5h14" /></svg>
              <svg class="ico-check" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path class="ckp" pathLength="1" d="m5 12.5 4.5 4.5L19 7.5" /></svg>
            </span>
            <span class="lbl">{progress !== null ? `Exporting… ${Math.round(progress * 100)}%` : 'Export MP3'}</span>
          </button>
          {#if exportedTo}<span class="muted" in:pop={{ y: 4 }}>Saved {fileName(exportedTo)} next to the clip</span>{/if}
        </div>
      {/if}
      {#if actionError}<p class="error" transition:rise={{ y: 4 }}>{actionError}</p>{/if}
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
    box-shadow: var(--glass-rim), var(--elev-4);
  }
  header { display: flex; align-items: center; gap: 12px; }
  button { border: 0; background: none; cursor: pointer; }
  button:disabled { opacity: 0.35; cursor: default; }
  .tools { display: flex; align-items: center; gap: 2px; }
  .tool { position: relative; display: flex; align-items: center; gap: 6px; color: var(--muted); padding: 6px 8px; border-radius: var(--r-md); corner-shape: squircle; font-size: 13px; }
  .tool:hover:not(:disabled) { color: var(--text); background: var(--surface-2); }
  .tool.on { color: var(--amber); background: rgb(245 180 60 / 0.12); }
  .ico { position: relative; display: grid; place-items: center; }
  .ico > * { grid-area: 1 / 1; display: grid; transition: transform 260ms var(--ease-spring), opacity 160ms var(--ease-out); }
  .ico-check { opacity: 0; transform: scale(0.5) rotate(-30deg); }
  .sep { width: 1px; height: 20px; margin: 0 6px; background: var(--line); }

  /* Title: an underline grows and a pencil peeks out on hover; a click turns it into a field. */
  .title {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 1;
    min-width: 0;
    padding: 4px 8px;
    margin-left: -8px;
    border-radius: var(--r-sm);
    corner-shape: squircle;
    text-align: left;
    font: 600 16px var(--font-display);
  }
  .tname { position: relative; min-width: 0; padding-bottom: 3px; margin-bottom: -3px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; transition: color var(--dur) var(--ease-out); }
  .tname::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 2px;
    border-radius: 999px;
    background: var(--amber);
    transform: scaleX(0);
    transform-origin: left;
    transition: transform 320ms var(--ease-out);
  }
  .title:hover .tname::after { transform: scaleX(1); }
  .pencil { display: grid; flex: none; color: var(--amber); opacity: 0; transform: translateX(-4px) rotate(-20deg); transition: opacity var(--dur) var(--ease-out), transform 300ms var(--ease-spring); }
  .title:hover .pencil { opacity: 1; transform: none; }
  .title.saved .tname { color: var(--amber); }
  .title-in {
    flex: 1;
    min-width: 0;
    max-width: 520px;
    margin-left: -8px;
    padding: 4px 8px;
    border: 0;
    border-radius: var(--r-sm);
    corner-shape: squircle;
    background: var(--surface-2);
    color: var(--text);
    font: 600 16px var(--font-display);
    outline: 2px solid var(--amber);
    outline-offset: 0;
    user-select: text;
    animation: pop-in 260ms var(--ease-spring);
  }

  /* Favorite: a small twirl on hover; sparks burst once the star is saved. */
  .fav:hover:not(:disabled) .ico { animation: mv-twirl 560ms var(--ease-spring); }
  .sparks { position: absolute; left: 50%; top: 50%; width: 0; height: 0; pointer-events: none; }
  .sparks i { position: absolute; left: -2.5px; top: -2.5px; width: 5px; height: 5px; border-radius: 50%; background: var(--amber); opacity: 0; }
  .fav:global(.result-burst) .sparks i { animation: spark 520ms var(--ease-out); }
  .fav:global(.result-burst.result-fade) .ico { filter: drop-shadow(0 0 4px rgb(245 180 60 / 0.8)); }
  @keyframes spark {
    from { opacity: 1; transform: rotate(var(--a)) translateX(0) scale(1); }
    to { opacity: 0; transform: rotate(var(--a)) translateX(18px) scale(0.3); }
  }

  /* Copy: a diagonal hop on hover; the "Copied" pill (and a check) once the copy succeeded. */
  .copy:hover:not(:disabled) .ico-main { animation: mv-hop-diag 420ms var(--ease-out); }
  .copy:global(.result-pill) .ico-main { opacity: 0; transform: scale(0.5) rotate(30deg); }
  .copy:global(.result-pill) .ico-check { opacity: 1; transform: none; }
  .pill {
    position: absolute;
    left: 50%;
    top: calc(100% + 8px);
    z-index: 5;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    border-radius: 999px;
    white-space: nowrap;
    font-size: 12px;
    color: #1a1406;
    background: var(--amber);
    box-shadow: var(--elev-3);
    opacity: 0;
    transform: translate(-50%, -4px) scale(0.8);
    transition: opacity 180ms var(--ease-out), transform 300ms var(--ease-spring);
    pointer-events: none;
  }
  .copy:global(.result-pill) .pill { opacity: 1; transform: translate(-50%, 0) scale(1); }

  /* Trim: a snip on hover; the blades close on press. */
  .trim:hover:not(:disabled) .ico { animation: mv-snip 560ms var(--ease-out); }
  .trim :global(:is(.bladeA, .bladeB)) { transform-box: view-box; transform-origin: 14.2px 12.4px; transition: transform 180ms var(--ease-out); }
  .trim.snipping :global(.bladeA) { transform: rotate(14deg); }
  .trim.snipping :global(.bladeB) { transform: rotate(-14deg); }

  /* Export audio: the note dances on hover; sound bars play on press. */
  .exp:hover:not(:disabled) .ico-main { animation: mv-dance 560ms var(--ease-out); }
  .bars { display: flex; align-items: center; gap: 2px; height: 16px; opacity: 0; }
  .bars span { width: 3px; height: 16px; border-radius: 999px; background: var(--amber); transform: scaleY(0.35); }
  .waving .ico-main { opacity: 0; }
  .waving .bars { opacity: 1; }
  .waving .bars span { animation: bar 420ms var(--ease-out) infinite; }
  .waving .bars span:nth-child(2) { animation-delay: 90ms; }
  .waving .bars span:nth-child(3) { animation-delay: 180ms; }
  .waving .bars span:nth-child(4) { animation-delay: 60ms; }

  /* Delete: a shake on hover; the lid lifts on press. */
  .tool.danger:hover:not(:disabled) { color: #ff8a7a; }
  .tool.danger:hover:not(:disabled) .ico { animation: mv-shake 420ms var(--ease-out); }
  .danger :global(.lid) { transform-box: view-box; transform-origin: 4.5px 7px; transition: transform 260ms var(--ease-spring); }
  .danger.lid-open :global(.lid) { transform: rotate(-28deg) translateY(-1px); }

  /* Close: a quarter turn on hover; the player shrinks back into its card (see `away`). */
  .close svg { display: block; }
  .close:hover:not(:disabled) svg { animation: mv-quarter 300ms var(--ease-out) forwards; }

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
  /* What Prev/Next slide in. */
  .slide { position: absolute; inset: 0; }
  video, .poster { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; }
  video { opacity: 0; transition: opacity var(--dur-slow) var(--ease-out); }
  video.ready { opacity: 1; }
  .poster { z-index: 1; }
  /* Download ring over the poster while a cloud clip downloads. */
  .dl {
    position: absolute;
    inset: 0;
    z-index: 2;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: 10px;
    background: rgb(8 9 12 / 0.45);
    color: var(--muted);
    font-size: 13px;
  }
  .dl svg { transform: rotate(-90deg); filter: drop-shadow(0 2px 8px rgb(0 0 0 / 0.5)); }
  .dl circle { fill: none; stroke-width: 3; }
  .dl-track { stroke: rgb(255 255 255 / 0.18); }
  .dl-fill { stroke: var(--accent); stroke-linecap: round; stroke-dasharray: 1; transition: stroke-dashoffset 120ms linear; }
  @media (prefers-reduced-motion: reduce) { .dl-fill { transition: none; } }
  .audio-only { display: grid; place-items: center; color: var(--muted); pointer-events: none; }
  .nav {
    width: 40px;
    height: 64px;
    border-radius: var(--r-md);
    corner-shape: squircle;
    font-size: 30px;
    line-height: 1;
    color: var(--muted);
    transition: translate var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring), color var(--dur) var(--ease-out), background-color var(--dur) var(--ease-out), box-shadow var(--dur) var(--ease-out), opacity var(--dur);
  }
  .nav:hover:not(:disabled) { color: var(--text); background: var(--surface-2); }
  .nav:disabled { opacity: 0.25; }
  .glyph { display: inline-block; }
  .prev:hover:not(:disabled) .glyph { animation: mv-nudge-l 420ms var(--ease-out); }
  .next:hover:not(:disabled) .glyph { animation: mv-nudge-r 420ms var(--ease-out); }

  .controls { display: flex; align-items: center; gap: 14px; padding: 0 48px; }
  .play {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: 50%;
    background: var(--text);
    color: var(--bg);
    transition: translate var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring), box-shadow var(--dur) var(--ease-out);
  }
  .play:hover { box-shadow: 0 0 0 6px rgb(231 233 239 / 0.08); }
  .play:active { box-shadow: var(--press-shadow); }
  /* Play moves forward, the direction the video goes; the icon morphs between play and pause. */
  .play:hover .pp { animation: mv-nudge-r 420ms var(--ease-out); }
  .pp path { transition: d 240ms var(--ease-out); }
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
  input[type='range']::-webkit-slider-thumb { -webkit-appearance: none; width: 12px; height: 12px; margin-top: -4px; border-radius: 50%; background: var(--amber); transition: transform var(--dur) var(--ease-spring); }
  input[type='range']:hover::-webkit-slider-thumb { transform: scale(1.35); }
  input[type='range']:active::-webkit-slider-thumb { transform: scale(1.6); }

  /* Mute: a buzz on hover; the waves collapse and a cross draws in (and back). */
  .mute { display: grid; padding: 4px; border: 0; border-radius: var(--r-sm); corner-shape: squircle; background: none; color: var(--muted); cursor: pointer; }
  .mute:hover { color: var(--text); background: var(--surface-2); }
  .mute:hover svg { animation: mv-buzz 420ms var(--ease-out); }
  .vol .w1, .vol .w2 { transform-box: view-box; transform-origin: 12px 12px; transition: transform 280ms var(--ease-spring), opacity 200ms var(--ease-out); }
  .vol .w2 { transition-delay: 50ms; }
  .vol .off { transform: scale(0.3); opacity: 0; }
  .vol .w1.off { transition-delay: 60ms; }
  .vol .w2.off { transition-delay: 0ms; }
  .vol .mx { stroke-dasharray: 1; stroke-dashoffset: 1; transition: stroke-dashoffset 260ms var(--ease-out) 120ms; }
  .vol .mx.on { stroke-dashoffset: 0; }

  .bottom { display: flex; flex-direction: column; gap: 10px; padding: 0 48px; min-height: 34px; }
  .stems, .export { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .stems { gap: 14px; }
  .export { gap: 14px; }

  /* Export MP3: jelly + glow on hover; fills from the real export progress, then a check. */
  .primary {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 8px 16px;
    border-radius: 999px;
    background: var(--amber);
    color: #1a1406;
    font-weight: 600;
    font-size: 13px;
    box-shadow: 0 4px 14px rgb(245 180 60 / 0.25), inset 0 1px 0 rgb(255 255 255 / 0.45);
    transition: translate var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring), filter var(--dur) var(--ease-out), box-shadow var(--dur) var(--ease-out), opacity var(--dur) var(--ease-out);
  }
  .primary:hover:not(:disabled) { filter: brightness(1.08); animation: mv-jelly 520ms var(--ease-out), mv-glow 900ms var(--ease-out); }
  .primary:active:not(:disabled) { box-shadow: 0 1px 3px rgb(0 0 0 / 0.4), inset 0 1px 0 rgb(255 255 255 / 0.3); }
  .primary.is-busy:disabled { opacity: 1; cursor: progress; }
  .fill {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    corner-shape: inherit;
    background: rgb(255 255 255 / 0.32);
    transform: scaleX(var(--p, 0));
    transform-origin: left;
    pointer-events: none;
  }
  .is-busy .fill { transition: transform 120ms linear; }
  .ckp { stroke-dasharray: 1; stroke-dashoffset: 1; transition: stroke-dashoffset 340ms var(--ease-out) 60ms; }
  .b-mp3:global(.result-check) .ico-main { opacity: 0; transform: scale(0.5) rotate(30deg); }
  .b-mp3:global(.result-check) .ico-check { opacity: 1; transform: none; }
  .b-mp3:global(.result-check) .ckp { stroke-dashoffset: 0; }
  .lbl { position: relative; }
  .muted { color: var(--muted); font-size: 13px; }
  .error { margin: 0; color: #ff8a7a; }

  @media (prefers-reduced-motion: reduce) {
    .fill { transform: none; opacity: 0; }
    .is-busy .fill { opacity: 0.5; }
    /* The blades and the lid stay put; nothing turns. */
    .trim.snipping :global(:is(.bladeA, .bladeB)), .danger.lid-open :global(.lid) { transform: none; }
  }
</style>
