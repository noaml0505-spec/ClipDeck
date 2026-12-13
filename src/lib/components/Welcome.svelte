<script lang="ts">
  import { pickFolder, setFolders } from '$lib/api';
  import { fade, rise } from '$lib/motion';

  let { problem, onchosen }: { problem: string | null; onchosen: (folders: string[]) => void } = $props();
  let busy = $state(false);
  let error = $state('');

  async function choose() {
    if (busy) return;
    busy = true;
    error = '';
    try {
      const folder = await pickFolder();
      if (!folder) return;
      const s = await setFolders([folder]);
      onchosen(s.folders);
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
    <button class="primary" onclick={choose} disabled={busy}>{busy ? 'Opening…' : 'Choose folder…'}</button>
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
  .card {
    width: min(520px, 100%);
    padding: 36px 40px 32px;
    text-align: center;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--r-xl);
    corner-shape: squircle;
  }
  h2 { margin: 0 0 8px; font: 700 26px var(--font-display); letter-spacing: -0.02em; }
  .lead { margin: 0 0 22px; color: var(--muted); }
  .step { margin: 0 0 18px; line-height: 1.5; }
  .primary {
    border: 0;
    border-radius: var(--r-lg);
    corner-shape: squircle;
    padding: 12px 26px;
    background: var(--amber);
    color: #1a1406;
    font: 600 15px var(--font);
    cursor: pointer;
    transition: transform var(--dur) var(--ease-spring), filter var(--dur);
  }
  .primary:hover:not(:disabled) { filter: brightness(1.08); animation: mv-float 640ms var(--ease-out), mv-glow 800ms var(--ease-out); }
  .primary:disabled { opacity: 0.7; cursor: default; }
  .hint { margin: 18px 0 0; color: var(--muted); font-size: 13px; line-height: 1.5; }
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
</style>
