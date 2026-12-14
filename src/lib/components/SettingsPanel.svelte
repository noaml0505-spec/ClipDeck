<script lang="ts">
  import { getVersion } from '@tauri-apps/api/app';
  import { tick } from 'svelte';
  import { cubicIn, cubicOut, backOut } from 'svelte/easing';
  import type { TransitionConfig } from 'svelte/transition';
  import { checkUpdateVerbose, getSettings, missingFolders, pickFolder, setAutostart, setBackground, setFolders } from '$lib/api';
  import { result } from '$lib/feedback';
  import Slice from './Slice.svelte';
  import Switch from './Switch.svelte';
  import { fade, pop, sheet } from '$lib/motion';

  let { folders, onchange, onclose, onupdate }: {
    folders: string[];
    onchange: (folders: string[]) => void;
    onclose: () => void;
    onupdate: (u: { version: string }) => void;
  } = $props();

  const reduced = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

  let version = $state('');
  let checking = $state(false);
  let updateNote = $state('');
  // "Up to date" shows only when the check really reported no update.
  let upToDate = $state(false);
  let upToDateKey = $state(0);
  let upToDateTimer: ReturnType<typeof setTimeout> | undefined;
  getVersion().then((v) => (version = v), () => {});
  $effect(() => () => clearTimeout(upToDateTimer));

  async function checkNow() {
    if (checking) return;
    checking = true;
    updateNote = '';
    upToDate = false;
    clearTimeout(upToDateTimer);
    try {
      const u = await checkUpdateVerbose();
      if (u) { onupdate(u); updateNote = `ClipDeck ${u.version} is available.`; onclose(); }
      else {
        upToDate = true;
        upToDateKey++;
        upToDateTimer = setTimeout(() => (upToDate = false), 2400);
      }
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

  async function save(next: string[]): Promise<boolean> {
    try {
      const s = await setFolders(next);
      error = '';
      onchange(s.folders);
      return true;
    } catch (e) {
      error = `Couldn't save folders: ${e}`;
      return false;
    }
  }

  let list = $state<HTMLUListElement>();
  let addBtn = $state<HTMLButtonElement>();

  /** Remove a folder; once it is really gone, focus moves to the next row's Remove (or Add folder…). */
  async function remove(f: string) {
    const i = folders.indexOf(f);
    if (!(await save(folders.filter((x) => x !== f)))) return;
    await tick();
    // The removed row is still collapsing, so pick among the rows whose folder is still listed.
    const rest = list ? [...list.querySelectorAll<HTMLLIElement>('li[data-path]')].filter((li) => folders.includes(li.dataset.path!)) : [];
    (rest[Math.min(i, rest.length - 1)]?.querySelector<HTMLButtonElement>('.remove') ?? addBtn)?.focus();
  }

  // Add folder…: the plus turns a quarter on each press; the new row slides in once it is saved.
  let turned = $state(false);
  async function add() {
    turned = !turned;
    const f = await pickFolder();
    if (f) save([...folders, f]);
  }

  /** A new folder row slides down into place. */
  function rowIn(_node: Element): TransitionConfig {
    if (reduced()) return { duration: 180, css: (t) => `opacity: ${t};` };
    return {
      duration: 360,
      easing: backOut,
      css: (t, u) => `opacity: ${Math.min(1, t * 1.6)}; transform: translateY(${-8 * u}px) scale(${0.98 + 0.02 * t});`,
    };
  }

  /**
   * A removed folder row squashes and slides off, then its height collapses so the rows below close
   * the gap. This collapse is the one layout (height) animation in the app; under reduced motion
   * the row only fades.
   */
  function rowOut(node: Element): TransitionConfig {
    if (reduced()) return { duration: 180, css: (t) => `opacity: ${t};` };
    const cs = getComputedStyle(node);
    const h = (node as HTMLElement).offsetHeight;
    const pt = parseFloat(cs.paddingTop), pb = parseFloat(cs.paddingBottom), mb = parseFloat(cs.marginBottom);
    const SPLIT = 220 / 420; // 220ms slide-away, then 200ms collapse
    return {
      duration: 420,
      css: (_t, u) => {
        const a = cubicOut(Math.min(1, u / SPLIT));
        const b = cubicIn(Math.max(0, (u - SPLIT) / (1 - SPLIT)));
        return `transform-origin: top; transform: scaleY(${1 - 0.4 * a}) translateX(${-8 * a}px); opacity: ${1 - a};`
          + (b > 0 ? ` overflow: hidden; height: ${h * (1 - b)}px; padding-top: ${pt * (1 - b)}px; padding-bottom: ${pb * (1 - b)}px; margin-bottom: ${mb * (1 - b)}px;` : '');
      },
    };
  }

  let background = $state(false);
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

  // The sheet is modal: ✕ takes focus when it opens, Tab stays inside, Esc closes it, and focus
  // goes back to what opened it (the ⚙ button) when it closes.
  let sheetEl = $state<HTMLDivElement>();
  let closeBtn = $state<HTMLButtonElement>();
  const opener = typeof document !== 'undefined' ? (document.activeElement as HTMLElement | null) : null;
  $effect(() => { closeBtn?.focus(); });
  $effect(() => () => { if (opener?.isConnected) opener.focus(); });

  function onKey(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented) return;
    // A dialog or menu opened on top of the sheet handles its own Esc.
    const others = [...document.querySelectorAll('[aria-modal="true"], [role="menu"]')].filter((el) => el !== sheetEl);
    if (others.length) return;
    e.preventDefault();
    e.stopPropagation();
    onclose();
  }

  /** Keep Tab inside the sheet. */
  function trap(e: KeyboardEvent) {
    if (e.key !== 'Tab' || !sheetEl) return;
    const items = [...sheetEl.querySelectorAll<HTMLElement>('input:not(:disabled), button:not(:disabled), a[href], [tabindex]:not([tabindex="-1"])')];
    if (items.length === 0) return;
    const first = items[0], last = items[items.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="backdrop" onclick={onclose} role="presentation" transition:fade></div>
<div class="sheet" role="dialog" aria-modal="true" aria-label="Settings" tabindex="-1" bind:this={sheetEl} onkeydown={trap} transition:sheet>
  <header>
    <h2>Clip folders</h2>
    <button class="icon" bind:this={closeBtn} onclick={onclose} aria-label="Close settings">✕</button>
  </header>
  <p class="hint">ClipDeck shows every .mp4 directly inside these folders.</p>
  <ul bind:this={list}>
    {#each folders as f (f)}
      <li data-path={f} in:rowIn out:rowOut>
        <svg class="folder" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 17.5v-11a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v1.5" /><path d="M3.5 19.5 5.6 11h16l-2.1 8.5z" /></svg>
        <span title={f} class="path" class:gone={missing.includes(f)}>{f}</span>
        {#if missing.includes(f)}<em in:pop={{ y: 0, spring: true }} class="badge" title="This folder doesn't exist right now. Clips from it are hidden until it's back.">Not found</em>{/if}
        <button class="remove" aria-label={`Remove ${f}`} onclick={() => remove(f)}><span class="lbl">Remove</span></button>
      </li>
    {:else}
      <li class="empty" in:fade>No folders yet.</li>
    {/each}
  </ul>
  <button class="g b-add" class:turned bind:this={addBtn} onclick={add}>
    <svg class="plus" viewBox="0 0 24 24" width="16" height="16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><path d="M12 5v14M5 12h14" /></svg>
    <span class="lbl">Add folder…</span>
  </button>
  {#if error}<p class="error" role="alert" transition:fade>{error}</p>{/if}

  <section class="about">
    <h3>Background</h3>
    <p class="hint">In the background ClipDeck sits in the tray and notes which app each new clip was recorded in.</p>
    <div class="switches">
      <Switch label="Keep running in the background when closed" bind:checked={background} disabled={!loaded}
        onchange={(on) => applySwitch(() => setBackground(on))} />
      <Switch label="Start with Windows" bind:checked={autostart} disabled={!loaded}
        onchange={(on) => applySwitch(() => setAutostart(on))} />
    </div>
    {#if backgroundError}<p class="error" role="alert" transition:fade>{backgroundError}</p>{/if}
  </section>

  <section class="about">
    <h3>About</h3>
    <p class="hint">ClipDeck <Slice text={version} /></p>
    <div class="check-row">
      <!-- Check for updates: rubber on hover; the arrows spin while the check runs (it has no progress);
           a check and "Up to date" appear only when it really reports no update. -->
      <button class="g b-chk" class:is-busy={checking} aria-busy={checking} disabled={checking}
        use:result={{ kind: 'check', key: upToDateKey || null, ms: 1400 }} onclick={checkNow}>
        <span class="ico" aria-hidden="true">
          <svg class="ico-main" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M19.5 12a7.5 7.5 0 0 1-12.8 5.3M4.5 12a7.5 7.5 0 0 1 12.8-5.3" /><path d="M17.5 3.5v3.3h-3.3M6.5 20.5v-3.3h3.3" /></svg>
          <svg class="ico-check" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path class="ckp" pathLength="1" d="m5 12.5 4.5 4.5L19 7.5" /></svg>
        </span>
        <span class="lbl">{checking ? 'Checking…' : 'Check for updates'}</span>
      </button>
      <span class="uptodate" class:show={upToDate} role="status">
        <svg viewBox="0 0 24 24" width="14" height="14" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path class="ckp" pathLength="1" d="m5 12.5 4.5 4.5L19 7.5" /></svg>
        {upToDate ? 'Up to date' : ''}
      </span>
    </div>
    {#if updateNote}<p class="note" role="alert" transition:fade>{updateNote}</p>{/if}
  </section>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(8 9 12 / 0.5); z-index: 20; }
  /* The settings sheet floats at elevation 4. */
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
    box-shadow: var(--glass-rim), var(--elev-4);
  }
  header { display: flex; align-items: center; justify-content: space-between; }
  h2 { margin: 0; font: 600 18px var(--font-display); }
  .hint { color: var(--muted); margin: 6px 0 16px; }
  button { border: 0; cursor: pointer; border-radius: var(--r-sm); corner-shape: squircle; }

  .icon { background: none; padding: 4px 8px; color: var(--muted); }
  .icon { transition: color var(--dur), transform var(--dur-slow) var(--ease-spring), translate var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring), outline-offset var(--dur-fast) var(--ease-spring); }
  .icon:hover { color: var(--text); transform: rotate(90deg); }

  /* Folder rows: small glass tiles; a new one slides in, a removed one slides off and collapses. */
  ul { list-style: none; margin: 0 0 8px; padding: 0; }
  li {
    display: flex;
    gap: 10px;
    align-items: center;
    margin-bottom: 6px;
    padding: 6px 6px 6px 12px;
    border-radius: var(--r-lg);
    corner-shape: squircle;
    background: var(--surface);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: 13px;
    transition: background-color var(--dur) var(--ease-out);
  }
  li:not(.empty):hover { background: var(--surface-2); }
  li.empty { color: var(--muted); padding: 10px 12px; }
  .folder { flex: none; color: var(--muted); }
  .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; font: 12px Consolas, monospace; }
  .gone { color: var(--muted); text-decoration: line-through; }
  .badge { font-style: normal; font-size: 12px; color: #ff8a7a; white-space: nowrap; }

  /* Remove: a capsule that tints red and shakes its label on hover. */
  .remove {
    position: relative;
    padding: 5px 10px;
    border-radius: 999px;
    corner-shape: round;
    background: none;
    color: var(--muted);
    font-size: 12px;
    transition: color var(--dur), background-color var(--dur), translate var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring), box-shadow var(--dur) var(--ease-out), outline-offset var(--dur-fast) var(--ease-spring);
  }
  .remove:hover { color: #ff8a7a; background: rgb(229 83 75 / 0.12); }
  .remove:hover .lbl { animation: mv-shake 420ms var(--ease-out); }
  .lbl { position: relative; display: inline-block; }

  /* Glass capsule buttons (Add folder…, Check for updates). */
  .g {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 7px 14px;
    border-radius: 999px;
    corner-shape: round;
    font-size: 13px;
    background: var(--glass-fill);
    box-shadow: var(--glass-rim), 0 3px 10px rgb(0 0 0 / 0.28);
    transition: background-color var(--dur) var(--ease-out), box-shadow var(--dur) var(--ease-out), translate var(--dur) var(--ease-spring),
      scale var(--dur-fast) var(--ease-spring), opacity var(--dur), outline-offset var(--dur-fast) var(--ease-spring);
  }
  .g:hover:not(:disabled) { background-color: var(--surface-2); }
  .g:active:not(:disabled) { box-shadow: var(--glass-rim), var(--press-shadow); }
  .g:disabled { opacity: 0.6; cursor: default; }

  /* Add folder…: jelly on hover; the plus turns a quarter on each press. */
  .b-add:hover:not(:disabled) { animation: mv-jelly 520ms var(--ease-out); }
  .plus { transition: transform 360ms var(--ease-spring); }
  .turned .plus { transform: rotate(90deg); }

  .error { color: #ff8a7a; }
  .about { margin-top: 28px; padding-top: 18px; border-top: 1px solid var(--line); }
  h3 { margin: 0; font: 600 14px var(--font-display); }
  .about .hint { margin: 4px 0 10px; }
  .switches { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; }

  /* Check for updates: rubber on hover, arrows spin while busy, then a check. */
  .check-row { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .b-chk:hover:not(:disabled) { animation: mv-rubber 520ms var(--ease-out); }
  .b-chk.is-busy:disabled { opacity: 1; cursor: progress; }
  .ico { display: inline-grid; place-items: center; }
  .ico > svg { grid-area: 1 / 1; overflow: visible; transition: transform 260ms var(--ease-spring), opacity 160ms var(--ease-out); }
  .ico-check { opacity: 0; transform: scale(0.5) rotate(-30deg); }
  .is-busy .ico-main { animation: spin 520ms linear infinite; }
  .ckp { stroke-dasharray: 1; stroke-dashoffset: 1; transition: stroke-dashoffset 340ms var(--ease-out) 60ms; }
  .b-chk:global(.result-check) .ico-main { opacity: 0; transform: scale(0.5) rotate(30deg); }
  .b-chk:global(.result-check) .ico-check { opacity: 1; transform: none; }
  .b-chk:global(.result-check) .ckp { stroke-dashoffset: 0; }
  .uptodate {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--amber);
    opacity: 0;
    transform: translateX(-6px);
    transition: opacity 200ms var(--ease-out), transform 300ms var(--ease-spring);
  }
  .uptodate.show { opacity: 1; transform: none; }
  .uptodate.show .ckp { stroke-dashoffset: 0; }
  .note { margin: 10px 0 0; color: var(--muted); font-size: 13px; user-select: text; }

  @media (prefers-reduced-motion: reduce) {
    /* The arrows stay still while checking; the label already says "Checking…". */
    .is-busy .ico-main { opacity: 0.6; }
  }
</style>
