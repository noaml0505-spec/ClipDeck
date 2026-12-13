<script lang="ts">
  import type { EditSpec } from '$lib/api';
  import { formatTime } from '$lib/format';
  import { keptSegments, newCut, type Range } from '$lib/segments';
  import type { Stem } from '$lib/trackLayout';
  import Slice from './Slice.svelte';
  import Switch from './Switch.svelte';
  import { fade, pop, rise, shrink } from '$lib/motion';

  let { duration, time, stems, progress, error, onseek, onpreview, onsave, oncancel }: {
    duration: number;
    time: number;
    stems: Stem[];
    /** 0..1 while saving, else null. */
    progress: number | null;
    error: string;
    onseek: (t: number) => void;
    onpreview: (parts: Range[]) => void;
    onsave: (spec: EditSpec, replace: boolean) => void;
    oncancel: () => void;
  } = $props();

  type Grip = { kind: 'start' } | { kind: 'end' } | { kind: 'cut'; i: number; edge: 'start' | 'end' };

  let start = $state(0);
  // svelte-ignore state_referenced_locally
  let end = $state(duration);
  let cuts = $state<Range[]>([]);
  // svelte-ignore state_referenced_locally
  let keep = $state(stems.map(() => true));
  let bar: HTMLDivElement;
  // The grip being dragged (or just nudged with the keyboard): it glows and the kept range brightens.
  let dragging = $state<Grip | null>(null);
  let nudged = $state<Grip | null>(null);
  let nudgeTimer: ReturnType<typeof setTimeout> | undefined;
  const same = (a: Grip | null, b: Grip) =>
    !!a && a.kind === b.kind && (a.kind !== 'cut' || (b.kind === 'cut' && a.i === b.i && a.edge === b.edge));
  const active = (g: Grip) => same(dragging, g) || same(nudged, g);

  const MIN_LEN = 0.5;
  const pct = (t: number) => (duration ? (t / duration) * 100 : 0);
  let busy = $derived(progress !== null);
  let parts = $derived(keptSegments(start, end, cuts));
  let length = $derived(parts.reduce((sum, p) => sum + p.end - p.start, 0));
  let canAddCut = $derived(newCut(time, start, end, cuts) !== null && end - start > 1);

  function timeAt(e: PointerEvent) {
    const r = bar.getBoundingClientRect();
    return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)) * duration;
  }

  /** Move one grip to `t`, keeping every range at least MIN_LEN long. Returns where it landed. */
  function place(g: Grip, t: number): number {
    if (g.kind === 'start') return (start = Math.max(0, Math.min(t, end - MIN_LEN)));
    if (g.kind === 'end') return (end = Math.min(duration, Math.max(t, start + MIN_LEN)));
    const c = cuts[g.i];
    if (g.edge === 'start') return (c.start = Math.max(0, Math.min(t, c.end - MIN_LEN)));
    return (c.end = Math.min(duration, Math.max(t, c.start + MIN_LEN)));
  }

  function down(g: Grip, e: PointerEvent) {
    if (busy) return;
    dragging = g;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    e.stopPropagation();
  }
  function move(e: PointerEvent) {
    if (dragging) onseek(place(dragging, timeAt(e)));
  }
  function nudge(g: Grip, e: KeyboardEvent) {
    const step = e.shiftKey ? 1 : 1 / 30;
    const d = e.key === 'ArrowLeft' ? -step : e.key === 'ArrowRight' ? step : 0;
    if (!d) return;
    e.preventDefault();
    const now = g.kind === 'start' ? start : g.kind === 'end' ? end : cuts[g.i][g.edge];
    onseek(place(g, now + d));
    nudged = g;
    clearTimeout(nudgeTimer);
    nudgeTimer = setTimeout(() => (nudged = null), 400);
  }

  function addCut() {
    const c = newCut(time, start, end, cuts);
    if (c) cuts.push(c);
  }

  const spec = (): EditSpec => ({ segments: parts, keep: stems.length > 1 ? keep : [] });
</script>

<div class="panel">
  <div
    class="bar"
    class:dragging={dragging !== null || nudged !== null}
    bind:this={bar}
    role="presentation"
    onpointermove={move}
    onpointerup={() => (dragging = null)}
    onpointercancel={() => (dragging = null)}
    onpointerdown={(e) => !busy && onseek(timeAt(e))}
  >
    <div class="outside" style="left: 0; width: {pct(start)}%"></div>
    <div class="outside" style="left: {pct(end)}%; right: 0"></div>
    <div class="range" style="left: {pct(start)}%; width: {pct(end) - pct(start)}%"></div>
    {#each cuts as cut, i (i)}
      <div class="cut" in:pop={{ y: 0, from: 0.6, spring: true }} out:shrink style="left: {pct(cut.start)}%; width: {pct(cut.end) - pct(cut.start)}%">
        <button class="remove-cut" aria-label="Keep this part" title="Keep this part"
          onpointerdown={(e) => e.stopPropagation()} onclick={() => cuts.splice(i, 1)} disabled={busy}>✕</button>
      </div>
      <button data-no-ripple class="handle cut-handle" class:drag={active({ kind: 'cut', i, edge: 'start' })} in:fade style="left: {pct(cut.start)}%" aria-label="Cut start"
        onpointerdown={(e) => down({ kind: 'cut', i, edge: 'start' }, e)} onkeydown={(e) => nudge({ kind: 'cut', i, edge: 'start' }, e)}><span class="hs"></span></button>
      <button data-no-ripple class="handle cut-handle" class:drag={active({ kind: 'cut', i, edge: 'end' })} in:fade style="left: {pct(cut.end)}%" aria-label="Cut end"
        onpointerdown={(e) => down({ kind: 'cut', i, edge: 'end' }, e)} onkeydown={(e) => nudge({ kind: 'cut', i, edge: 'end' }, e)}><span class="hs"></span></button>
    {/each}
    <div class="playhead" style="left: {pct(time)}%"></div>
    <button data-no-ripple class="handle" class:drag={active({ kind: 'start' })} style="left: {pct(start)}%" aria-label="Trim start" onpointerdown={(e) => down({ kind: 'start' }, e)} onkeydown={(e) => nudge({ kind: 'start' }, e)}><span class="hs"></span></button>
    <button data-no-ripple class="handle" class:drag={active({ kind: 'end' })} style="left: {pct(end)}%" aria-label="Trim end" onpointerdown={(e) => down({ kind: 'end' }, e)} onkeydown={(e) => nudge({ kind: 'end' }, e)}><span class="hs"></span></button>
  </div>

  <div class="row">
    <span class="times">
      <Slice text={`${formatTime(start)} – ${formatTime(end)}`} />
      <span class="len"><Slice text={`(${length.toFixed(1)} s${parts.length > 1 ? `, ${parts.length} parts` : ''})`} /></span>
    </span>
    <button class="ghost chop" onclick={addCut} disabled={busy || !canAddCut} title="Remove the part around the playhead">Cut out a part</button>
    <button class="ghost skew" onclick={() => onpreview(parts)} disabled={busy || parts.length === 0}>Preview</button>
    {#if stems.length > 1}
      <div class="keep" role="group" aria-label="Audio tracks to keep">
        {#each stems as stem, i (stem.track)}
          <Switch label={stem.label} bind:checked={keep[i]} disabled={busy} />
        {/each}
      </div>
    {/if}
    <span class="spacer"></span>
    {#if busy}
      <div class="progress" in:fade><div style:--p={progress ?? 0}></div></div>
      <span class="times">Saving… {Math.round((progress ?? 0) * 100)}%</span>
    {:else}
      <span class="actions" in:fade>
      <button class="ghost retreat" onclick={oncancel}>Cancel</button>
      <button class="ghost flip" onclick={() => onsave(spec(), true)} disabled={parts.length === 0}>Replace original</button>
      <button class="primary" onclick={() => onsave(spec(), false)} disabled={parts.length === 0}>Save as new clip</button>
      </span>
    {/if}
  </div>
  {#if error}<p class="error" transition:rise={{ y: 4 }}>{error}</p>{/if}
</div>

<style>
  .panel { display: flex; flex-direction: column; gap: 12px; padding: 0 48px; }
  .bar { position: relative; height: 40px; border-radius: var(--r-md); corner-shape: squircle; background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--line); cursor: pointer; touch-action: none; }
  .outside { position: absolute; top: 0; bottom: 0; background: rgb(8 9 12 / 0.55); border-radius: var(--r-md); corner-shape: squircle; }
  /* The kept range; it brightens while a handle is dragged (an overlay fading in, so only opacity moves). */
  .range { position: absolute; top: 0; bottom: 0; background: rgb(245 180 60 / 0.18); box-shadow: inset 0 0 0 2px rgb(245 180 60 / 0.6); border-radius: var(--r-md); corner-shape: squircle; }
  .range::before { content: ''; position: absolute; inset: 0; border-radius: inherit; corner-shape: inherit; background: rgb(245 180 60 / 0.16); opacity: 0; transition: opacity 200ms var(--ease-out); }
  .dragging .range::before { opacity: 1; }
  .cut {
    position: absolute;
    top: 0;
    bottom: 0;
    display: grid;
    place-items: center;
    background: repeating-linear-gradient(135deg, rgb(229 83 75 / 0.45) 0 6px, rgb(229 83 75 / 0.25) 6px 12px);
  }
  .remove-cut {
    width: 18px;
    height: 18px;
    padding: 0;
    border-radius: 50%;
    corner-shape: round;
    background: rgb(10 12 16 / 0.8);
    color: var(--text);
    font-size: 12px;
    line-height: 18px;
    transition: transform var(--dur) var(--ease-spring), translate var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring), background-color var(--dur);
  }
  .remove-cut:hover:not(:disabled) { transform: scale(1.2) rotate(90deg); background: #e5534b; }
  .playhead { position: absolute; top: -3px; bottom: -3px; width: 2px; margin-left: -1px; background: var(--text); pointer-events: none; }
  .range, .outside, .cut { transition: opacity var(--dur) var(--ease-out); }

  /* Trim handles (demo section F): drag targets, so no base lift or press; the inner shape grows on
     hover and glows while dragged. */
  .handle {
    position: absolute;
    top: -6px;
    bottom: -6px;
    z-index: 2;
    width: 14px;
    margin-left: -7px;
    padding: 0;
    border: 0;
    border-radius: var(--r-md);
    corner-shape: squircle;
    background: none;
    cursor: ew-resize;
    touch-action: none;
  }
  .handle:hover:not(:disabled), .handle:active:not(:disabled) { translate: none; scale: 1; box-shadow: none; }
  .hs {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    corner-shape: inherit;
    background: var(--amber);
    box-shadow: 0 2px 6px rgb(0 0 0 / 0.4);
    transition: transform 220ms var(--ease-spring), box-shadow 220ms var(--ease-out);
  }
  .handle:hover .hs { transform: scale(1.18, 1.06); box-shadow: 0 2px 6px rgb(0 0 0 / 0.4), 0 0 0 3px rgb(245 180 60 / 0.25); }
  .handle.drag .hs { transform: scale(1.22, 1.08); box-shadow: 0 0 0 4px rgb(245 180 60 / 0.35), 0 0 18px rgb(245 180 60 / 0.7); }
  .cut-handle { width: 8px; margin-left: -4px; top: 0; bottom: 0; }
  .cut-handle .hs { background: #e5534b; }
  .cut-handle:hover .hs { box-shadow: 0 2px 6px rgb(0 0 0 / 0.4), 0 0 0 3px rgb(229 83 75 / 0.25); }
  .cut-handle.drag .hs { box-shadow: 0 0 0 4px rgb(229 83 75 / 0.35), 0 0 18px rgb(229 83 75 / 0.7); }

  .row { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .times { color: var(--muted); font-variant-numeric: tabular-nums; font-size: 13px; }
  .len { opacity: 0.8; }
  .keep { display: flex; gap: 14px; margin-left: 6px; }
  .spacer { flex: 1; }
  .actions { display: flex; gap: 12px; }
  button { border: 0; border-radius: var(--r-md); corner-shape: squircle; padding: 7px 13px; cursor: pointer; }
  button:disabled { opacity: 0.5; cursor: default; }

  /* Edit buttons: each moves its own way on hover (chop, nudge forward, retreat, sheen). */
  .ghost { background: var(--glass-fill); backdrop-filter: blur(12px) saturate(160%); box-shadow: var(--glass-rim), 0 3px 10px rgb(0 0 0 / 0.28); border-radius: 999px; corner-shape: round; padding: 7px 16px; }
  .ghost:hover:not(:disabled) { background-color: var(--surface-2); box-shadow: var(--glass-rim), 0 0 0 1px rgb(255 255 255 / 0.28), 0 3px 10px rgb(0 0 0 / 0.28); }
  .ghost:active:not(:disabled) { box-shadow: var(--glass-rim), var(--press-shadow); }
  .chop:hover:not(:disabled) { animation: mv-chop 520ms var(--ease-out); }
  /* Preview = play forward. */
  .skew:hover:not(:disabled) { animation: mv-nudge-r 420ms var(--ease-out); }
  .retreat:hover:not(:disabled) { animation: mv-retreat 460ms var(--ease-out); }
  .flip:hover:not(:disabled) {
    background-image: linear-gradient(110deg, transparent 35%, rgb(255 255 255 / 0.28) 50%, transparent 65%), var(--glass-fill);
    background-size: 220% 100%, 100% 100%;
    animation: mv-sheen 700ms var(--ease-out);
  }
  /* Save as new clip: the light sweep from app.css (.primary) crosses it on hover. */
  .primary {
    background: linear-gradient(180deg, #ffcb5f, var(--amber));
    color: #1a1406;
    font-weight: 600;
    border-radius: 999px;
    corner-shape: round;
    padding: 7px 16px;
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.55), 0 4px 16px rgb(245 180 60 / 0.28);
    transition: translate var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring), filter var(--dur) var(--ease-out), box-shadow var(--dur) var(--ease-out), opacity var(--dur) var(--ease-out);
  }
  .primary:hover:not(:disabled) { filter: brightness(1.08); }
  .primary:active:not(:disabled) { box-shadow: 0 1px 3px rgb(0 0 0 / 0.4), inset 0 1px 0 rgb(255 255 255 / 0.3); }

  /* Saving fills from the real edit progress. */
  .progress { width: 180px; height: 6px; border-radius: var(--r-xs); corner-shape: squircle; background: var(--line); overflow: hidden; }
  .progress div { height: 100%; background: var(--amber); transform: scaleX(var(--p, 0)); transform-origin: left; transition: transform 120ms linear; }
  .error { margin: 0; color: #ff8a7a; }
</style>
