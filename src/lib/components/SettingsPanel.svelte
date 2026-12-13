<script lang="ts">
  import { getVersion } from '@tauri-apps/api/app';
  import { checkUpdateVerbose, getSettings, missingFolders, pickFolder, setAutostart, setBackground, setFolders } from '$lib/api';
  import { flip } from 'svelte/animate';
  import Slice from './Slice.svelte';
  import Switch from './Switch.svelte';
  import { fade, flipDuration, pop, reveal, sheet } from '$lib/motion';

  let { folders, onchange, onclose, onupdate }: {
    folders: string[];
    onchange: (folders: string[]) => void;
    onclose: () => void;
    onupdate: (u: { version: string }) => void;
  } = $props();

  let version = $state('');
  let checking = $state(false);
  let updateNote = $state('');
  getVersion().then((v) => (version = v), () => {});

  async function checkNow() {
    checking = true;
    updateNote = '';
    try {
      const u = await checkUpdateVerbose();
      if (u) { onupdate(u); updateNote = `ClipDeck ${u.version} is available.`; onclose(); }
      else updateNote = "You're up to date.";
    } catch (e) {
      updateNote = `Couldn't check for updates: ${e}`;
    } finally {
      checking = false;
    }
  }

  let error = $state('');
  let missing = $state<string[]>([]);
  $effect(() => {
    void folders;
    missingFolders().then((m) => (missing = m));
  });

  async function save(next: string[]) {
    try {
      const s = await setFolders(next);
      error = '';
      onchange(s.folders);
    } catch (e) {
      error = `Couldn't save folders: ${e}`;
    }
  }

  async function add() {
    const f = await pickFolder();
    if (f) save([...folders, f]);
  }

  let background = $state(true);
  let autostart = $state(false);
  let loaded = $state(false);
  let backgroundError = $state('');
  getSettings().then((s) => {
    background = s.keepRunningInBackground;
    autostart = s.startWithWindows;
    loaded = true;
  }, () => {});

  /** Apply a switch; on failure put it back to what ClipDeck actually has. */
  async function applySwitch(apply: () => Promise<{ keepRunningInBackground: boolean; startWithWindows: boolean }>) {
    try {
      const s = await apply();
      backgroundError = '';
      background = s.keepRunningInBackground;
      autostart = s.startWithWindows;
    } catch (e) {
      backgroundError = `${e}`;
      const s = await getSettings().catch(() => null);
      if (s) { background = s.keepRunningInBackground; autostart = s.startWithWindows; }
    }
  }
</script>

<div class="backdrop" onclick={onclose} role="presentation" transition:fade></div>
<div class="sheet" role="dialog" aria-label="Settings" transition:sheet>
  <header>
    <h2>Clip folders</h2>
    <button class="icon" onclick={onclose} aria-label="Close settings">✕</button>
  </header>
  <p class="hint">ClipDeck shows every .mp4 directly inside these folders.</p>
  <ul>
    {#each folders as f (f)}
      <li animate:flip={{ duration: flipDuration() }} transition:reveal>
        <span title={f} class:gone={missing.includes(f)}>{f}</span>
        {#if missing.includes(f)}<em in:pop={{ y: 0, spring: true }} class="badge" title="This folder doesn't exist right now. Clips from it are hidden until it's back.">Not found</em>{/if}
        <button class="remove" onclick={() => save(folders.filter((x) => x !== f))}>Remove</button>
      </li>
    {:else}
      <li class="empty">No folders yet.</li>
    {/each}
  </ul>
  <button class="add plus" onclick={add}>Add folder…</button>
  {#if error}<p class="error" transition:reveal>{error}</p>{/if}

  <section class="about">
    <h3>Background</h3>
    <p class="hint">In the background ClipDeck sits in the tray and notes which game each new clip is from.</p>
    <div class="switches">
      <Switch label="Keep running in the background when closed" bind:checked={background} disabled={!loaded}
        onchange={(on) => applySwitch(() => setBackground(on))} />
      <Switch label="Start with Windows" bind:checked={autostart} disabled={!loaded}
        onchange={(on) => applySwitch(() => setAutostart(on))} />
    </div>
    {#if backgroundError}<p class="error" transition:reveal>{backgroundError}</p>{/if}
  </section>

  <section class="about">
    <h3>About</h3>
    <p class="hint">ClipDeck <Slice text={version} /></p>
    <button class="add rubber" onclick={checkNow} disabled={checking}>{checking ? 'Checking…' : 'Check for updates'}</button>
    {#if updateNote}<p class="note" transition:reveal>{updateNote}</p>{/if}
  </section>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(8 9 12 / 0.5); z-index: 20; }
  .sheet {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(460px, 92vw);
    z-index: 21;
    padding: 20px 22px;
    overflow-y: auto;
    background: var(--glass-fill), rgb(20 22 30 / 0.6);
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim);
  }
  .add { transition: box-shadow var(--dur) var(--ease-out), transform var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring); }
  .plus:hover:not(:disabled) { animation: mv-jelly 560ms var(--ease-out); }
  /* "Check for updates": a scanning light passes over the button. */
  .rubber:hover:not(:disabled) {
    background-image: linear-gradient(110deg, transparent 35%, rgb(255 255 255 / 0.25) 50%, transparent 65%);
    background-size: 220% 100%;
    animation: mv-sheen 700ms var(--ease-out);
  }
  .icon { transition: color var(--dur), transform var(--dur-slow) var(--ease-spring); }
  .icon:hover { transform: rotate(90deg); }
  header { display: flex; align-items: center; justify-content: space-between; }
  h2 { margin: 0; font: 600 18px var(--font-display); }
  .hint { color: var(--muted); margin: 6px 0 16px; }
  ul { list-style: none; margin: 0 0 14px; padding: 0; }
  li {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }
  li span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; }
  li.empty { color: var(--muted); }
  .gone { color: var(--muted); text-decoration: line-through; }
  .badge { font-style: normal; font-size: 12px; color: #ff8a7a; white-space: nowrap; }
  button { border: 0; cursor: pointer; border-radius: var(--r-sm); corner-shape: squircle; }
  .icon { background: none; padding: 4px 8px; color: var(--muted); }
  .icon:hover { color: var(--text); }
  .remove { background: none; color: var(--muted); padding: 4px 8px; }
  .remove:hover { color: #ff8a7a; background: rgb(229 83 75 / 0.12); }
  li { transition: background-color var(--dur) var(--ease-out), padding var(--dur) var(--ease-spring); border-radius: var(--r-sm); corner-shape: squircle; }
  li:not(.empty):hover { background: var(--surface-2); padding-left: 8px; padding-right: 4px; }
  .remove { transition: color var(--dur), background-color var(--dur), transform var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring); }
  .remove:hover { animation: mv-shake 420ms var(--ease-out); }
  .add { background: var(--surface-2); padding: 8px 14px; box-shadow: 0 0 0 1px var(--line); }
  .add:hover { box-shadow: 0 0 0 1px var(--amber); }
  .error { color: #ff8a7a; }
  .about { margin-top: 28px; padding-top: 18px; border-top: 1px solid var(--line); }
  h3 { margin: 0; font: 600 14px var(--font-display); }
  .about .hint { margin: 4px 0 10px; }
  .switches { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }
  .add:disabled { opacity: 0.6; cursor: default; }
  .note { margin: 10px 0 0; color: var(--muted); font-size: 13px; user-select: text; }
</style>
