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

<button class="switch" class:on={checked} role="switch" aria-checked={checked} {disabled} data-no-ripple onclick={flip}>
  <span class="track">
    {#key flips}{#if flips > 0}<span class="burst" class:off={!checked}></span>{/if}{/key}
    <span class="knob"></span>
  </span>
  <span class="label">{label}</span>
</button>

<style>
  .switch {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 4px 8px 4px 4px;
    border: 0;
    border-radius: 999px;
    corner-shape: round;
    background: none;
    color: var(--muted);
    font-size: 13px;
    cursor: pointer;
    transition: color 160ms ease, scale var(--dur-fast) var(--ease-spring), translate var(--dur) var(--ease-spring), box-shadow var(--dur) var(--ease-out), outline-offset var(--dur-fast) var(--ease-spring);
  }
  .switch.on { color: var(--text); }
  .switch:disabled { opacity: 0.5; cursor: default; }
  .track {
    position: relative;
    width: 34px;
    height: 20px;
    flex: none;
    border-radius: 999px;
    background: var(--line);
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.06);
    transition: background-color 200ms ease, box-shadow var(--dur) var(--ease-out);
  }
  .on .track { background: var(--amber); }
  /* Liquid knob: pressing stretches it (scaleX, from the side it rests on) and releasing springs
     it across; hovering lets it peek 2px toward where it would go. Transform only. */
  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--text);
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.4);
    transform-origin: left center;
    transition: transform 300ms var(--ease-spring), background-color 200ms ease;
  }
  .on .knob { transform: translateX(14px); background: #1a1406; transform-origin: right center; }
  .switch:active:not(:disabled) .knob { transform: scaleX(1.3); }
  .on.switch:active:not(:disabled) .knob { transform: translateX(14px) scaleX(1.3); }
  .switch:not(:disabled):not(:active):hover .knob { transform: translateX(2px); }
  .on.switch:not(:disabled):not(:active):hover .knob { transform: translateX(12px); }
  .switch:not(:disabled):hover .track { box-shadow: inset 0 0 0 1px var(--muted); }
  .on.switch:not(:disabled):hover .track { box-shadow: none; filter: brightness(1.08); }
  /* The ring that bursts out of the track on each flip (keyframes in app.css). */
  .burst {
    position: absolute;
    inset: 0;
    border-radius: 999px;
    pointer-events: none;
    animation: burst 520ms var(--ease-out) forwards;
  }
  .burst.off { animation-name: burst-off; }
  .label { display: inline-block; transition: transform var(--dur) var(--ease-spring); }
  .switch:not(:disabled):hover .label { transform: translateX(2px); }
</style>
