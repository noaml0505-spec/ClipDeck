<script lang="ts">
  import type { EditSpec } from '$lib/api';
  import { formatTime } from '$lib/format';
  import { keptSegments, newCut, type Range } from '$lib/segments';
  import type { Stem } from '$lib/trackLayout';
  import Slice from './Slice.svelte';
  import Switch from './Switch.svelte';
  import { fade, pop, reveal, shrink } from '$lib/motion';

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
  let dragging: Grip | null = null;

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
    bind:this={bar}
    role="presentation"
    onpointermove={move}
    onpointerup={() => (dragging = null)}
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
      <button data-no-ripple class="handle cut-handle" in:fade style="left: {pct(cut.start)}%" aria-label="Cut start"
        onpointerdown={(e) => down({ kind: 'cut', i, edge: 'start' }, e)} onkeydown={(e) => nudge({ kind: 'cut', i, edge: 'start' }, e)}></button>
      <button data-no-ripple class="handle cut-handle" in:fade style="left: {pct(cut.end)}%" aria-label="Cut end"
        onpointerdown={(e) => down({ kind: 'cut', i, edge: 'end' }, e)} onkeydown={(e) => nudge({ kind: 'cut', i, edge: 'end' }, e)}></button>
    {/each}
    <div class="playhead" style="left: {pct(time)}%"></div>
    <button data-no-ripple class="handle" style="left: {pct(start)}%" aria-label="Trim start" onpointerdown={(e) => down({ kind: 'start' }, e)} onkeydown={(e) => nudge({ kind: 'start' }, e)}></button>
    <button data-no-ripple class="handle" style="left: {pct(end)}%" aria-label="Trim end" onpointerdown={(e) => down({ kind: 'end' }, e)} onkeydown={(e) => nudge({ kind: 'end' }, e)}></button>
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
      <div class="progress" in:fade><div style="width: {(progress ?? 0) * 100}%"></div></div>
      <span class="times">Saving… {Math.round((progress ?? 0) * 100)}%</span>
    {:else}
      <span class="actions" in:fade>
      <button class="ghost retreat" onclick={oncancel}>Cancel</button>
      <button class="ghost flip" onclick={() => onsave(spec(), true)} disabled={parts.length === 0}>Replace original</button>
      <button class="primary" onclick={() => onsave(spec(), false)} disabled={parts.length === 0}>Save as new clip</button>
      </span>
    {/if}
  </div>
  {#if error}<p class="error" transition:reveal>{error}</p>{/if}
</div>

<style>
  .panel { display: flex; flex-direction: column; gap: 12px; padding: 0 48px; }
  .bar { position: relative; height: 34px; border-radius: var(--r-sm); corner-shape: squircle; background: var(--surface-2); cursor: pointer; touch-action: none; }
  .outside { position: absolute; top: 0; bottom: 0; background: rgb(8 9 12 / 0.55); border-radius: var(--r-sm); corner-shape: squircle; }
  .range { position: absolute; top: 0; bottom: 0; box-shadow: inset 0 0 0 2px var(--amber); border-radius: var(--r-sm); corner-shape: squircle; }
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
  }
  .playhead { position: absolute; top: -3px; bottom: -3px; width: 2px; margin-left: -1px; background: var(--text); pointer-events: none; }
  .actions { display: flex; gap: 12px; }
  .handle {
    transition: transform var(--dur) var(--ease-spring), box-shadow var(--dur) var(--ease-out), scale var(--dur-fast) var(--ease-spring);
    position: absolute;
    top: -4px;
    bottom: -4px;
    width: 12px;
    margin-left: -6px;
    padding: 0;
    border: 0;
    border-radius: var(--r-sm);
    corner-shape: squircle;
    background: var(--amber);
    cursor: ew-resize;
  }
  .cut-handle { width: 8px; margin-left: -4px; top: 0; bottom: 0; background: #e5534b; }
  .handle:hover:not(:disabled) { transform: scaleY(1.15); box-shadow: 0 0 0 4px rgb(245 180 60 / 0.18); }
  .cut-handle:hover:not(:disabled) { box-shadow: 0 0 0 4px rgb(229 83 75 / 0.22); }
  .remove-cut { transition: transform var(--dur) var(--ease-spring), background-color var(--dur); }
  .remove-cut:hover:not(:disabled) { transform: scale(1.2) rotate(90deg); background: #e5534b; }
  .range, .outside, .cut { transition: opacity var(--dur) var(--ease-out); }
  .primary { transition: filter var(--dur) var(--ease-out), transform var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring); }
  .primary:hover:not(:disabled) { filter: brightness(1.08); animation: mv-float 520ms var(--ease-out), mv-glow 700ms var(--ease-out); }
  .chop:hover:not(:disabled) { animation: mv-chop 480ms var(--ease-out); }
  /* Preview = play forward. */
  .skew:hover:not(:disabled) { animation: mv-nudge-r 520ms var(--ease-out); }
  .retreat:hover:not(:disabled) { animation: mv-retreat 460ms var(--ease-out); }
  .flip:hover:not(:disabled) {
    background-image: linear-gradient(110deg, transparent 35%, rgb(255 255 255 / 0.28) 50%, transparent 65%), var(--glass-fill);
    background-size: 220% 100%, 100% 100%;
    animation: mv-sheen 700ms var(--ease-out);
  }
  .handle:focus-visible { outline: 2px solid var(--text); outline-offset: 1px; }
  .row { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
  .times { color: var(--muted); font-variant-numeric: tabular-nums; font-size: 13px; }
  .len { opacity: 0.8; }
  .keep { display: flex; gap: 14px; margin-left: 6px; }
  .spacer { flex: 1; }
  button { border: 0; border-radius: var(--r-md); corner-shape: squircle; padding: 7px 13px; cursor: pointer; }
  button:disabled { opacity: 0.5; cursor: default; }
  .ghost { background: var(--glass-fill); backdrop-filter: blur(12px) saturate(160%); box-shadow: var(--glass-rim); border-radius: 999px; corner-shape: round; padding: 7px 16px; }
  .ghost:hover:not(:disabled) { box-shadow: var(--glass-rim), 0 0 0 1px rgb(255 255 255 / 0.28); }
  .primary { background: linear-gradient(180deg, #ffcb5f, var(--amber)); color: #1a1406; font-weight: 600; border-radius: 999px; corner-shape: round; padding: 7px 16px; box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.55), 0 4px 16px rgb(245 180 60 / 0.28); }
  .progress { width: 180px; height: 6px; border-radius: var(--r-xs); corner-shape: squircle; background: var(--line); overflow: hidden; }
  .progress div { height: 100%; background: var(--amber); transition: width 120ms linear; }
  .error { margin: 0; color: #ff8a7a; }
</style>
