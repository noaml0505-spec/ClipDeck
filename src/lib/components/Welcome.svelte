<script lang="ts">
  import { pickFolder, setFolders } from '$lib/api';
  import { result } from '$lib/feedback';
  import { fade, rise } from '$lib/motion';

  let { problem, onchosen }: { problem: string | null; onchosen: (folders: string[]) => void } = $props();
  let busy = $state(false);
  let error = $state('');
  // The folder that was really added; it shows with a check for a moment before the library opens.
  let chosen = $state<string | null>(null);
  let doneKey = $state(0);
  /** How long the check stays before moving on (actions never wait longer than 400ms). */
  const RESULT_MS = 400;

  async function choose() {
    if (busy || chosen) return;
    busy = true;
    error = '';
    try {
      const folder = await pickFolder();
      if (!folder) return;
      const s = await setFolders([folder]);
      chosen = folder;
      doneKey++;
      setTimeout(() => onchosen(s.folders), RESULT_MS);
    } catch (e) {
      error = `Couldn't use that folder: ${e}`;
    } finally {
      busy = false;
    }
  }
</script>

<section class="welcome" in:fade>
  <div class="card" in:rise={{ y: 14 }}>
    <h2>Welcome to ClipDeck</h2>
    <p class="lead">A fast, lightweight library and player for your OBS replay clips.</p>
    <p class="step">Choose the folder where OBS saves your replays. ClipDeck watches it, so new clips show up on their own.</p>
    <button class="primary b-choose" class:is-busy={busy} class:opened={busy} aria-busy={busy} disabled={busy} data-no-ripple
      use:result={{ kind: 'check', key: doneKey || null, ms: 900 }} onclick={choose}>
      <span class="fill" aria-hidden="true"></span>
      <span class="ico" aria-hidden="true">
        <svg class="ico-main" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 17.5v-11a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v1.5" /><path class="flap" d="M3.5 19.5 5.6 11h16l-2.1 8.5z" /></svg>
        <svg class="ico-check" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path class="ckp" pathLength="1" d="m5 12.5 4.5 4.5L19 7.5" /></svg>
      </span>
      <span class="lbl">{chosen ? 'Folder chosen' : busy ? 'Opening…' : 'Choose folder…'}</span>
    </button>
    <span class="chosen" class:show={chosen}>{chosen ?? ''}</span>
    <p class="hint">You can add more folders later in Settings. ClipDeck never changes your files unless you rename, trim or delete a clip.</p>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if problem}
      <div class="tools" role="alert">
        <strong>One more thing</strong>
        <span>{problem}</span>
      </div>
    {/if}
  </div>
</section>

<style>
  .welcome { display: grid; place-items: center; margin-top: 10vh; }
  /* A floating glass card (elevation 2). */
  .card {
    width: min(520px, 100%);
    padding: 36px 40px 32px;
    text-align: center;
    background: var(--glass-fill);
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim), var(--elev-2);
    border-radius: var(--r-2xl);
    corner-shape: squircle;
  }
  h2 { margin: 0 0 8px; font: 700 26px var(--font-display); letter-spacing: -0.02em; }
  .lead { margin: 0 0 22px; color: var(--muted); }
  .step { margin: 0 0 18px; line-height: 1.5; }
  /* Choose folder…: floats with a glow on hover; while the picker is open the folder flap opens
     and an indeterminate sweep runs (there is no progress); once the folder is really added the
     icon turns into a check and the path appears. */
  .b-choose {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    border: 0;
    border-radius: 999px;
    padding: 12px 26px;
    background: var(--amber);
    color: #1a1406;
    font: 600 15px var(--font);
    cursor: pointer;
    box-shadow: 0 4px 14px rgb(245 180 60 / 0.25), inset 0 1px 0 rgb(255 255 255 / 0.45);
  }
  .b-choose:active:not(:disabled) { box-shadow: 0 1px 3px rgb(0 0 0 / 0.4), inset 0 1px 0 rgb(255 255 255 / 0.3); }
  .b-choose:hover:not(:disabled) { animation: mv-float 520ms var(--ease-out), mv-glow 900ms var(--ease-out); }
  .b-choose:disabled { cursor: default; }
  .fill {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: linear-gradient(90deg, transparent, rgb(255 255 255 / 0.4), transparent);
    opacity: 0;
    transform: translateX(-100%);
    pointer-events: none;
  }
  .is-busy .fill { opacity: 1; animation: sweep 1.1s linear infinite; }
  @keyframes sweep { to { transform: translateX(100%); } }
  .ico { display: inline-grid; place-items: center; }
  .ico > svg { grid-area: 1 / 1; overflow: visible; transition: transform 260ms var(--ease-spring), opacity 160ms var(--ease-out); }
  .ico-check { opacity: 0; transform: scale(0.5) rotate(-30deg); }
  .flap { transform-box: fill-box; transform-origin: 50% 100%; transition: transform 300ms var(--ease-spring); }
  .opened .flap { transform: skewX(-14deg) scaleY(0.72); }
  .ckp { stroke-dasharray: 1; stroke-dashoffset: 1; transition: stroke-dashoffset 340ms var(--ease-out) 60ms; }
  .b-choose:global(.result-check) .ico-main { opacity: 0; transform: scale(0.5) rotate(30deg); }
  .b-choose:global(.result-check) .ico-check { opacity: 1; transform: none; }
  .b-choose:global(.result-check) .ckp { stroke-dashoffset: 0; }
  .lbl { position: relative; display: inline-block; }
  .chosen {
    display: block;
    min-height: 18px;
    margin-top: 10px;
    font: 12px Consolas, monospace;
    color: var(--amber);
    opacity: 0;
    transition: opacity 240ms var(--ease-out);
    user-select: text;
  }
  .chosen.show { opacity: 1; }
  .hint { margin: 12px 0 0; color: var(--muted); font-size: 13px; line-height: 1.5; }
  .error { margin: 14px 0 0; color: #ffb3a8; font-size: 13px; }
  .tools {
    display: grid;
    gap: 4px;
    margin-top: 22px;
    padding: 12px 14px;
    text-align: left;
    font-size: 13px;
    background: rgb(229 83 75 / 0.14);
    border: 1px solid rgb(229 83 75 / 0.4);
    border-radius: var(--r-lg);
    corner-shape: squircle;
    color: #ffb3a8;
    user-select: text;
  }
  @media (prefers-reduced-motion: reduce) {
    .is-busy .fill { transform: none; opacity: 0.5; background: rgb(255 255 255 / 0.32); }
  }
</style>
