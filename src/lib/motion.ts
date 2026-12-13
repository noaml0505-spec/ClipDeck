// One motion language for the whole app: quick ease-out for things that appear, a slight
// overshoot for things you toggle, and everything shortened to zero when Windows asks for
// reduced motion.
import { backOut, cubicIn, cubicOut } from 'svelte/easing';
import type { TransitionConfig } from 'svelte/transition';

export const DUR = { fast: 120, base: 200, slow: 320 } as const;

const reduced = () =>
  typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;

type Opts = { duration?: number; delay?: number; base?: string };

/** Fade + lift + slight grow. `base` keeps an element's own transform (e.g. centring). */
export function pop(_node: Element, { duration = DUR.base, delay = 0, base = '', y = 8, from = 0.96, spring = false }: Opts & { y?: number; from?: number; spring?: boolean } = {}): TransitionConfig {
  return {
    duration: reduced() ? 0 : duration,
    delay: reduced() ? 0 : delay,
    easing: spring ? backOut : cubicOut,
    css: (t, u) => `opacity: ${Math.min(1, t * 1.6)}; transform: ${base} translateY(${u * y}px) scale(${from + (1 - from) * t});`,
  };
}

/**
 * Grow out of `from` (a rect on screen, e.g. the clicked card's thumbnail) into place: FLIP with
 * the one rect measured on the click and this element's own rect, then transform/opacity only.
 * Without a rect it is the usual pop.
 */
export function zoom(node: Element, { from = null, duration = 440 }: { from?: DOMRect | null; duration?: number } = {}): TransitionConfig {
  if (!from || reduced()) return pop(node, { duration: DUR.slow, from: 0.94, y: 18 });
  const to = node.getBoundingClientRect();
  if (!to.width || !to.height) return pop(node, { duration: DUR.slow, from: 0.94, y: 18 });
  const dx = from.left - to.left, dy = from.top - to.top;
  const sx = from.width / to.width, sy = from.height / to.height;
  return {
    duration,
    easing: cubicOut,
    css: (t, u) =>
      `transform-origin: 0 0; opacity: ${Math.min(1, t * 3)}; transform: translate(${u * dx}px, ${u * dy}px) scale(${sx + (1 - sx) * t}, ${sy + (1 - sy) * t});`,
  };
}

/** Plain fade, for backdrops. */
export function fade(_node: Element, { duration = DUR.base, delay = 0 }: Opts = {}): TransitionConfig {
  return { duration: reduced() ? 0 : duration, delay, easing: cubicOut, css: (t) => `opacity: ${t};` };
}

/** Slide in from the side (settings sheet). */
export function sheet(_node: Element, { duration = DUR.slow, x = 40 }: Opts & { x?: number } = {}): TransitionConfig {
  return {
    duration: reduced() ? 0 : duration,
    easing: cubicOut,
    css: (t, u) => `opacity: ${t}; transform: translateX(${u * x}px);`,
  };
}

/** Rise from below (toast, banners, rows that appear under the player). */
export function rise(_node: Element, { duration = DUR.base, delay = 0, base = '', y = 12 }: Opts & { y?: number } = {}): TransitionConfig {
  return {
    duration: reduced() ? 0 : duration,
    delay: reduced() ? 0 : delay,
    easing: cubicOut,
    css: (t, u) => `opacity: ${t}; transform: ${base} translateY(${u * y}px);`,
  };
}

/** Unfold down from the top edge (the player's edit and export strips); a plain fade under reduced motion. */
export function unfold(_node: Element, { duration = 340, delay = 0 }: Opts = {}): TransitionConfig {
  if (reduced()) return { duration: 180, css: (t) => `opacity: ${t};` };
  return {
    duration,
    delay,
    easing: cubicOut,
    css: (t) => `transform-origin: top; transform: scaleY(${0.6 + 0.4 * t}); opacity: ${Math.min(1, t * 1.5)};`,
  };
}

/** Collapse/expand height, for blocks that push content around. */
export function reveal(node: Element, { duration = DUR.base }: Opts = {}): TransitionConfig {
  const h = (node as HTMLElement).offsetHeight;
  return {
    duration: reduced() ? 0 : duration,
    easing: cubicOut,
    css: (t) => `overflow: hidden; opacity: ${t}; height: ${t * h}px;`,
  };
}

/** Shrink away (deleted cards). */
export function shrink(_node: Element, { duration = DUR.base }: Opts = {}): TransitionConfig {
  return {
    duration: reduced() ? 0 : duration,
    easing: cubicIn,
    css: (t) => `opacity: ${t}; transform: scale(${0.85 + 0.15 * t});`,
  };
}

/** For `animate:flip`: zero when reduced motion is on. */
export const flipDuration = () => (reduced() ? 0 : DUR.slow);
