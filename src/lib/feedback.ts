// The result layer: a short confirmation (check, burst, pill, shake) that plays on a control only
// once the real outcome has arrived. The look of each result lives in CSS (`.result-<kind>`); this
// module only adds and removes the classes, so a failure path simply never calls it.

export type ResultKind = 'check' | 'burst' | 'pill' | 'shake';

/** The slice of an element this module touches, so tests can pass a plain object. */
export interface ResultTarget {
  classList: { add(...t: string[]): void; remove(...t: string[]): void; contains(t: string): boolean };
  dataset: Record<string, string | undefined>;
  getBoundingClientRect?(): DOMRect;
}

type Clock = { setTimeout: (fn: () => void, ms: number) => unknown; clearTimeout: (id: unknown) => void };

let clock: Clock = {
  setTimeout: (fn, ms) => setTimeout(fn, ms),
  clearTimeout: (id) => clearTimeout(id as ReturnType<typeof setTimeout>),
};

/** Swap the timer source (tests use a manual clock). */
export function setClock(c: Clock): void {
  clock = c;
}

const reduced = () =>
  typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

const FADE = 'result-fade';
const ALL = ['result-check', 'result-burst', 'result-pill', 'result-shake', FADE];
const pending = new WeakMap<ResultTarget, unknown>();

function clear(el: ResultTarget): void {
  const id = pending.get(el);
  if (id !== undefined) clock.clearTimeout(id);
  pending.delete(el);
  el.classList.remove(...ALL);
  delete el.dataset.resultText;
}

/**
 * Play a result on `el` for `ms` (default 900). Playing again restarts it: the old classes and
 * timer are dropped, layout is read once so the CSS animation starts over, then the new one runs.
 * Under reduced motion `result-fade` is added too, so CSS can show the result without movement.
 */
export function playResult(el: ResultTarget, kind: ResultKind, opts: { text?: string; ms?: number } = {}): void {
  const { text, ms = 900 } = opts;
  clear(el);
  el.getBoundingClientRect?.();
  if (text !== undefined) el.dataset.resultText = text;
  el.classList.add(`result-${kind}`, ...(reduced() ? [FADE] : []));
  pending.set(
    el,
    clock.setTimeout(() => {
      pending.delete(el);
      el.classList.remove(...ALL);
      delete el.dataset.resultText;
    }, ms),
  );
}

/** The honest "working…" state for commands with no progress signal. */
export function busy(el: ResultTarget, on: boolean): void {
  if (on) el.classList.add('is-busy');
  else el.classList.remove('is-busy');
}

type Trigger = { kind: ResultKind; key: unknown; text?: string; ms?: number } | null;

/**
 * `use:result={{ kind, key, text?, ms? }}` plays `kind` whenever `key` changes to a new non-null value
 * (bump the key when the real command succeeds). Mounting never plays.
 */
export function result(node: ResultTarget, trigger: Trigger) {
  let last = trigger?.key ?? null;
  return {
    update(next: Trigger) {
      const key = next?.key ?? null;
      if (next && key !== null && key !== last) playResult(node, next.kind, { text: next.text, ms: next.ms });
      last = key;
    },
    destroy() {
      clear(node);
    },
  };
}
