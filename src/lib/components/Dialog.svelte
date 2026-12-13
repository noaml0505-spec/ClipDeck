<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { confirmFlow } from '$lib/confirm';
  import { nameError } from '$lib/names';
  import { fade, pop } from '$lib/motion';
  import { result } from '$lib/feedback';

  /**
   * A confirm dialog, or (with `initialValue`) a single-field text dialog, checked by `validate`
   * (file-name rules by default). The dialog closes itself through `onclose`: right away on
   * Cancel / Esc / backdrop, and once `onconfirm` resolves (a danger confirm first shows its check
   * for a moment). When `onconfirm` throws, the dialog stays open with the error.
   */
  let { title, message = '', confirmLabel, danger = false, initialValue, validate = nameError, onconfirm, onclose }: {
    title: string;
    message?: string;
    confirmLabel: string;
    danger?: boolean;
    initialValue?: string;
    /** The problem with the typed text, or null when it is fine. */
    validate?: (value: string) => string | null;
    onconfirm: (value: string) => Promise<void> | void;
    onclose: () => void;
  } = $props();

  // The field starts from the value given when the dialog opened; later prop changes don't reset typing.
  const start = untrack(() => initialValue);
  const isInput = start !== undefined;
  let value = $state(start ?? '');
  let busy = $state(false);
  let done = $state(false);
  let doneKey = $state(0);
  let error = $state('');
  let input = $state<HTMLInputElement>();
  let confirmBtn = $state<HTMLButtonElement>();
  let box = $state<HTMLDivElement>();
  let invalid = $derived(isInput ? validate(value) : null);
  let closeTimer: ReturnType<typeof setTimeout> | undefined;

  // Focus goes back where it came from when the dialog closes (if that control still exists).
  const opener = typeof document !== 'undefined' ? (document.activeElement as HTMLElement | null) : null;

  $effect(() => {
    if (input) { input.focus(); input.select(); } else confirmBtn?.focus();
  });
  $effect(() => () => {
    clearTimeout(closeTimer);
    if (opener?.isConnected) opener.focus();
  });

  function close() {
    if (busy) return;
    clearTimeout(closeTimer);
    onclose();
  }

  async function confirm() {
    if (invalid || busy || done) return;
    busy = true;
    error = '';
    const failed = await confirmFlow({
      action: () => onconfirm(value.trim()),
      danger,
      close: () => { busy = false; onclose(); },
      showDone: () => { busy = false; done = true; doneKey++; },
      later: (fn, ms) => (closeTimer = setTimeout(fn, ms)),
    });
    if (failed === null) return;
    error = failed;
    busy = false;
    // The confirm button was disabled while busy, so focus fell to <body>: put it back.
    await tick();
    (input ?? confirmBtn)?.focus();
  }

  /** Keep Tab inside the dialog. */
  function trap(e: KeyboardEvent) {
    if (e.key !== 'Tab' || !box) return;
    const items = [...box.querySelectorAll<HTMLElement>('input, button:not(:disabled)')];
    if (items.length === 0) return;
    const first = items[0], last = items[items.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  }
</script>

<div class="backdrop" role="presentation" onclick={close} transition:fade={{ duration: 260 }}></div>
<!-- Rises in with a spring; drops away when it closes. -->
<div class="dialog" role={danger ? 'alertdialog' : 'dialog'} aria-modal="true" aria-label={title} bind:this={box} onkeydown={trap}
  in:pop={{ base: 'translate(-50%, -50%)', from: 0.96, y: 18, spring: true, duration: 420 }}
  out:pop={{ base: 'translate(-50%, -50%)', from: 0.96, y: 30, duration: 260 }}>
  <h2>{title}</h2>
  {#if message}<p>{message}</p>{/if}
  {#if isInput}
    <input
      bind:this={input}
      bind:value
      spellcheck="false"
      onkeydown={(e) => { if (e.key === 'Enter') confirm(); if (e.key === 'Escape') { e.stopPropagation(); close(); } }}
    />
    {#if invalid && value.trim()}<p class="error" transition:fade>{invalid}</p>{/if}
  {/if}
  {#if error}<p class="error" role="alert" transition:fade>{error}</p>{/if}
  <div class="buttons">
    <button class="cancel" onclick={close} disabled={busy}><span class="lbl">Cancel</span></button>
    <button bind:this={confirmBtn} class="confirm" class:danger class:is-busy={busy} class:done aria-busy={busy}
      data-no-ripple={danger ? '' : undefined} use:result={{ kind: 'check', key: doneKey || null, ms: 900 }}
      onclick={confirm} disabled={busy || !!invalid}>
      {#if danger}
        <span class="fill" aria-hidden="true"></span>
        <span class="ico" aria-hidden="true">
          <svg class="ico-main" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 7h15M9.5 7V4.5h5V7" /><path d="M6.5 7l1 12.5h9l1-12.5M10 11v5M14 11v5" /></svg>
          <svg class="ico-check" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path class="ckp" pathLength="1" d="m5 12.5 4.5 4.5L19 7.5" /></svg>
        </span>
      {/if}
      <span class="lbl">{confirmLabel}</span>
    </button>
  </div>
</div>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && !busy) { e.stopPropagation(); close(); } }} />

<style>
  /* The backdrop dims (and softly blurs) what is behind; the dialog floats at elevation 4. */
  .backdrop { position: fixed; inset: 0; z-index: 40; background: rgb(6 8 12 / 0.62); backdrop-filter: blur(3px); }
  .dialog {
    position: fixed;
    z-index: 41;
    top: 50%;
    left: 50%;
    width: min(440px, 90vw);
    transform: translate(-50%, -50%);
    padding: 22px;
    border-radius: var(--r-2xl);
    corner-shape: squircle;
    background: linear-gradient(150deg, rgb(46 50 62 / 0.86), rgb(24 26 34 / 0.92));
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim), var(--elev-4);
  }
  h2 { margin: 0 0 6px; font: 600 18px var(--font-display); overflow-wrap: anywhere; }
  p { margin: 0 0 14px; color: var(--muted); font-size: 13px; overflow-wrap: anywhere; }
  input {
    width: 100%;
    margin-bottom: 10px;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--r-md);
    corner-shape: squircle;
    background: rgb(0 0 0 / 0.28);
    color: var(--text);
    font: inherit;
    box-shadow: 0 0 0 1px var(--line);
    user-select: text;
    transition: box-shadow var(--dur) var(--ease-out);
  }
  input:focus { outline: none; box-shadow: 0 0 0 2px var(--amber); }
  .error { color: #ff8a7a; margin-top: -4px; }
  .buttons { display: flex; justify-content: flex-end; gap: 10px; margin-top: 4px; }

  /* Capsule buttons (the dialog's own squircle is the only rectangle here). */
  button {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    border: 0;
    border-radius: 999px;
    corner-shape: round;
    padding: 8px 16px;
    font-size: 13px;
    cursor: pointer;
    transition: filter var(--dur) var(--ease-out), box-shadow var(--dur) var(--ease-out), background-color var(--dur) var(--ease-out),
      translate var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring), opacity var(--dur), outline-offset var(--dur-fast) var(--ease-spring);
  }
  button:disabled { opacity: 0.5; cursor: default; }
  .lbl { position: relative; display: inline-block; }

  /* Cancel: a glass button that retreats on hover; it closes at once. */
  .cancel { background: var(--glass-fill); box-shadow: var(--glass-rim), 0 3px 10px rgb(0 0 0 / 0.28); color: var(--text); }
  .cancel:hover:not(:disabled) { background-color: var(--surface-2); }
  .cancel:hover:not(:disabled) .lbl { animation: mv-retreat 460ms var(--ease-out); }
  .cancel:active:not(:disabled) { box-shadow: var(--glass-rim), var(--press-shadow); }

  /* Confirm: amber, floats with a glow on hover. */
  .confirm { background: var(--amber); color: #1a1406; font-weight: 600; box-shadow: 0 4px 14px rgb(245 180 60 / 0.25), inset 0 1px 0 rgb(255 255 255 / 0.45); }
  .confirm:hover:not(:disabled):not(.done) { filter: brightness(1.08); animation: mv-float 520ms var(--ease-out), mv-glow 700ms var(--ease-out); }
  .confirm:active:not(:disabled) { box-shadow: var(--press-shadow), inset 0 1px 0 rgb(255 255 255 / 0.3); }

  /* Danger confirm: shakes with a red glow on hover; while the command runs an indeterminate sweep
     fills it (there is no progress signal); on success the trash turns into a check, the dialog
     holds it for a moment and closes. A failure shows the error and no check. */
  .confirm.danger { background: #e5534b; color: #fff; box-shadow: 0 4px 14px rgb(229 83 75 / 0.25), inset 0 1px 0 rgb(255 255 255 / 0.3); }
  .confirm.danger:hover:not(:disabled):not(.done) { animation: mv-shake 420ms var(--ease-out), mv-glow-red 900ms var(--ease-out); }
  .confirm.danger:active:not(:disabled) { box-shadow: 0 1px 3px rgb(0 0 0 / 0.4), inset 0 1px 0 rgb(255 255 255 / 0.3); }
  .confirm.is-busy:disabled { opacity: 1; cursor: progress; }
  .confirm.done { cursor: default; }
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
  .ico { position: relative; display: inline-grid; place-items: center; }
  .ico > svg { grid-area: 1 / 1; overflow: visible; transition: transform 260ms var(--ease-spring), opacity 160ms var(--ease-out); }
  .ico-check { opacity: 0; transform: scale(0.5) rotate(-30deg); }
  .ckp { stroke-dasharray: 1; stroke-dashoffset: 1; transition: stroke-dashoffset 340ms var(--ease-out) 60ms; }
  .confirm:global(.result-check) .ico-main { opacity: 0; transform: scale(0.5) rotate(30deg); }
  .confirm:global(.result-check) .ico-check { opacity: 1; transform: none; }
  .confirm:global(.result-check) .ckp { stroke-dashoffset: 0; }

  @media (prefers-reduced-motion: reduce) {
    /* No sweep: a still, half-bright fill says "working"; the check still appears (by opacity). */
    .is-busy .fill { transform: none; opacity: 0.5; background: rgb(255 255 255 / 0.32); }
  }
</style>
