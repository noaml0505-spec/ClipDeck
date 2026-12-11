<script lang="ts">
  /** Numbers (or any short text) that get cut in half when the pointer is over them: the top
   *  and bottom halves of every character slide past each other, one after the other, with a
   *  thin amber flash along the cut. */
  let { text }: { text: string } = $props();
  const chars = $derived([...text]);
</script>

<span class="slice" role="img" aria-label={text}>
  {#each chars as c, i (i)}
    <span class="ch" aria-hidden="true" style="--i: {i}; --d: {i % 2 ? 1 : -1}">
      <span class="t">{c}</span><span class="b">{c}</span>
    </span>
  {/each}
</span>

<style>
  .slice { display: inline-block; white-space: pre; cursor: default; }
  .ch { position: relative; display: inline-grid; }
  .t, .b { grid-area: 1 / 1; }
  /* The halves overlap by half a pixel so no hairline shows between them at rest. */
  .t { clip-path: inset(0 0 calc(50% - 0.5px) 0); }
  .b { clip-path: inset(50% 0 0 0); }
  .ch::after {
    content: '';
    position: absolute;
    left: -2px;
    right: -2px;
    top: 50%;
    height: 1px;
    background: var(--amber);
    opacity: 0;
    pointer-events: none;
  }
  .slice:hover .t { animation: slice-t 560ms var(--ease-out) calc(var(--i) * 24ms); }
  .slice:hover .b { animation: slice-b 560ms var(--ease-out) calc(var(--i) * 24ms); }
  .slice:hover .ch::after { animation: slice-line 560ms ease-out calc(var(--i) * 24ms); }
  @keyframes slice-t {
    0% { transform: translateX(0); }
    22% { transform: translateX(calc(var(--d) * -5px)); }
    58% { transform: translateX(calc(var(--d) * 2px)); }
    100% { transform: translateX(0); }
  }
  @keyframes slice-b {
    0% { transform: translateX(0); }
    22% { transform: translateX(calc(var(--d) * 5px)); }
    58% { transform: translateX(calc(var(--d) * -2px)); }
    100% { transform: translateX(0); }
  }
  @keyframes slice-line {
    0% { opacity: 0; transform: scaleX(0); }
    18% { opacity: 1; transform: scaleX(1); }
    100% { opacity: 0; transform: scaleX(1); }
  }
</style>
