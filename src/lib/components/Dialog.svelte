<script lang="ts">
  import { nameError } from '$lib/names';
  import { fade, pop, reveal } from '$lib/motion';

  /** A confirm dialog, or (with `initialValue`) a single-field text dialog, checked by `validate` (file-name rules by default). */
  let { title, message = '', confirmLabel, danger = false, initialValue, validate = nameError, onconfirm, oncancel }: {
    title: string;
    message?: string;
    confirmLabel: string;
    danger?: boolean;
    initialValue?: string;
    /** The problem with the typed text, or null when it is fine. */
    validate?: (value: string) => string | null;
    onconfirm: (value: string) => Promise<void> | void;
    oncancel: () => void;
  } = $props();

  let value = $state(initialValue ?? '');
  let busy = $state(false);
  let error = $state('');
  let input = $state<HTMLInputElement>();
  let confirmBtn = $state<HTMLButtonElement>();
  const isInput = initialValue !== undefined;
  let invalid = $derived(isInput ? validate(value) : null);

  $effect(() => {
    if (input) { input.focus(); input.select(); } else confirmBtn?.focus();
  });

  async function confirm() {
    if (invalid || busy) return;
    busy = true;
    error = '';
    try {
      await onconfirm(value.trim());
    } catch (e) {
      error = String(e);
      busy = false;
    }
  }
</script>

<div class="backdrop" role="presentation" onclick={() => !busy && oncancel()} transition:fade></div>
<div class="dialog" role="dialog" aria-modal="true" aria-label={title} transition:pop={{ base: 'translate(-50%, -50%)', from: 0.94, y: 10, spring: true }}>
  <h2>{title}</h2>
  {#if message}<p>{message}</p>{/if}
  {#if isInput}
    <input
      bind:this={input}
      bind:value
      spellcheck="false"
      onkeydown={(e) => { if (e.key === 'Enter') confirm(); if (e.key === 'Escape') { e.stopPropagation(); oncancel(); } }}
    />
    {#if invalid && value.trim()}<p class="error" transition:reveal>{invalid}</p>{/if}
  {/if}
  {#if error}<p class="error" transition:reveal>{error}</p>{/if}
  <div class="buttons">
    <button class="cancel" onclick={oncancel} disabled={busy}>Cancel</button>
    <button bind:this={confirmBtn} class="confirm" class:danger onclick={confirm} disabled={busy || !!invalid}>{confirmLabel}</button>
  </div>
</div>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && !busy) { e.stopPropagation(); oncancel(); } }} />

<style>
  .backdrop { position: fixed; inset: 0; z-index: 40; background: rgb(8 9 12 / 0.55); }
  .dialog {
    position: fixed;
    z-index: 41;
    top: 50%;
    left: 50%;
    width: min(440px, 90vw);
    transform: translate(-50%, -50%);
    padding: 20px 22px 18px;
    border-radius: var(--r-2xl);
    corner-shape: squircle;
    background: var(--glass-fill), rgb(20 22 30 / 0.6);
    backdrop-filter: var(--glass-blur);
    box-shadow: var(--glass-rim), 0 24px 60px rgb(0 0 0 / 0.5);
  }
  h2 { margin: 0 0 8px; font: 600 17px var(--font-display); overflow-wrap: anywhere; }
  p { margin: 0 0 12px; color: var(--muted); overflow-wrap: anywhere; }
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
  }
  input:focus { outline: none; box-shadow: 0 0 0 2px var(--amber); }
  .error { color: #ff8a7a; margin-top: -4px; }
  .buttons { display: flex; justify-content: flex-end; gap: 8px; margin-top: 6px; }
  button { border: 0; border-radius: var(--r-md); corner-shape: squircle; padding: 8px 14px; background: var(--surface-2); cursor: pointer; box-shadow: 0 0 0 1px var(--line); }
  button:disabled { opacity: 0.5; cursor: default; }
  button { transition: filter var(--dur) var(--ease-out), box-shadow var(--dur) var(--ease-out), transform var(--dur) var(--ease-spring), scale var(--dur-fast) var(--ease-spring), opacity var(--dur); }
  button:hover:not(:disabled) { box-shadow: 0 0 0 1px var(--muted); }
  .cancel:hover:not(:disabled) { animation: mv-retreat 460ms var(--ease-out); }
  .confirm:hover:not(:disabled) { filter: brightness(1.08); box-shadow: none; animation: mv-float 520ms var(--ease-out), mv-glow 700ms var(--ease-out); }
  .confirm.danger:hover:not(:disabled) { animation: mv-shake 420ms var(--ease-out), mv-glow-red 700ms var(--ease-out); }
  input { transition: box-shadow var(--dur) var(--ease-out); }
  .confirm { background: var(--amber); color: #1a1406; font-weight: 600; box-shadow: none; }
  .confirm.danger { background: #e5534b; color: #fff; }
</style>
