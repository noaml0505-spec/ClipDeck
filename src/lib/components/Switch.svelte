<script lang="ts">
  /** An on/off switch whose knob slides across, with the label beside it. */
  let { checked = $bindable(false), label, disabled = false, onchange }: {
    checked?: boolean;
    label: string;
    disabled?: boolean;
    onchange?: (checked: boolean) => void;
  } = $props();

  // Each flip replays the ring burst (not shown on first render).
  let flips = $state(0);

  function flip() {
    flips++;
    checked = !checked;
    onchange?.(checked);
  }
</script>

<button class="switch" class:on={checked} role="switch" aria-checked={checked} {disabled} onclick={flip}>
  <span class="track">
    {#key flips}{#if flips > 0}<span class="burst" class:off={!checked}></span>{/if}{/key}
    <span class="knob"></span>
  </span>
  <span class="label">{label}</span>
</button>

<style>
  .switch {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 4px 6px 4px 4px;
    border: 0;
    border-radius: 999px;
    background: none;
    color: var(--muted);
    font-size: 13px;
    cursor: pointer;
    transition: color 160ms ease;
  }
  .switch.on { color: var(--text); }
  .switch:disabled { opacity: 0.5; cursor: default; }
  .switch:focus-visible { outline: 2px solid var(--amber); outline-offset: 2px; }
  .track {
    position: relative;
    width: 34px;
    height: 20px;
    flex: none;
    border-radius: 999px;
    background: var(--line);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.06);
    transition: background-color 200ms ease;
  }
  .on .track { background: var(--amber); }
  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--text);
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.4);
    /* Slight overshoot so the knob snaps into place. */
    transition: transform 260ms cubic-bezier(0.34, 1.56, 0.64, 1), width 160ms ease, background-color 200ms ease;
  }
  .burst {
    position: absolute;
    inset: 0;
    border-radius: 999px;
    pointer-events: none;
    animation: burst 520ms var(--ease-out) forwards;
  }
  .burst.off { animation-name: burst-off; }
  @keyframes burst { from { box-shadow: 0 0 0 0 rgb(245 180 60 / 0.55); } to { box-shadow: 0 0 0 9px rgb(245 180 60 / 0); } }
  @keyframes burst-off { from { box-shadow: 0 0 0 0 rgb(140 146 163 / 0.4); } to { box-shadow: 0 0 0 7px rgb(140 146 163 / 0); } }
  .label { display: inline-block; transition: transform var(--dur) var(--ease-spring); }
  .switch:active:not(:disabled) .label { transform: translateX(1px); }
  .on .knob { transform: translateX(14px); background: #1a1406; }
  .switch:active:not(:disabled) .knob { width: 17px; }
  .on.switch:active:not(:disabled) .knob { transform: translateX(11px); }
  /* On hover the knob peeks toward where it would go and the whole track gives a little jelly wobble. */
  .switch:not(:disabled):hover .track { box-shadow: inset 0 0 0 1px var(--muted); animation: mv-rubber 520ms var(--ease-out); }
  .switch:not(:disabled):not(:active):hover .knob { transform: translateX(3px); }
  .on.switch:not(:disabled):not(:active):hover .knob { transform: translateX(11px); }
  .switch:not(:disabled):hover .label { transform: translateX(2px); }
  .on.switch:not(:disabled):hover .track { box-shadow: none; filter: brightness(1.08); }
</style>
