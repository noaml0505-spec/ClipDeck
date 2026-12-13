import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { busy, playResult, result, setClock, type ResultTarget } from './feedback';

/** A stand-in element: a class set, a dataset and a layout-read counter. */
function target() {
  const classes = new Set<string>();
  const el = {
    classes,
    reads: 0,
    classList: {
      add: (...t: string[]) => t.forEach((c) => classes.add(c)),
      remove: (...t: string[]) => t.forEach((c) => classes.delete(c)),
      contains: (t: string) => classes.has(t),
    },
    dataset: {} as Record<string, string | undefined>,
    getBoundingClientRect() {
      el.reads++;
      return {} as DOMRect;
    },
  };
  return el satisfies ResultTarget;
}

/** A manual clock: timers run only when the test advances time. */
function fakeClock() {
  let now = 0;
  let next = 1;
  const pending = new Map<number, { at: number; fn: () => void }>();
  return {
    pending,
    setTimeout: (fn: () => void, ms: number) => {
      const id = next++;
      pending.set(id, { at: now + ms, fn });
      return id;
    },
    clearTimeout: (id: unknown) => {
      pending.delete(id as number);
    },
    advance(ms: number) {
      now += ms;
      for (const [id, t] of [...pending]) {
        if (t.at <= now) {
          pending.delete(id);
          t.fn();
        }
      }
    },
  };
}

const reducedMotion = (on: boolean) =>
  vi.stubGlobal('matchMedia', (q: string) => ({ matches: on && q.includes('prefers-reduced-motion: reduce') }));

let clock: ReturnType<typeof fakeClock>;
beforeEach(() => {
  clock = fakeClock();
  setClock(clock);
  reducedMotion(false);
});
afterEach(() => vi.unstubAllGlobals());

describe('playResult', () => {
  it('adds result class and removes it after ms', () => {
    const el = target();
    playResult(el, 'check', { ms: 400 });
    expect(el.classes.has('result-check')).toBe(true);
    clock.advance(399);
    expect(el.classes.has('result-check')).toBe(true);
    clock.advance(1);
    expect(el.classes.size).toBe(0);
  });

  it('defaults to 900ms and carries pill text until it ends', () => {
    const el = target();
    playResult(el, 'pill', { text: 'Copied' });
    expect(el.dataset.resultText).toBe('Copied');
    clock.advance(899);
    expect(el.classes.has('result-pill')).toBe(true);
    clock.advance(1);
    expect(el.classes.size).toBe(0);
    expect(el.dataset.resultText).toBeUndefined();
  });

  it('replay restarts: one class, one pending timer', () => {
    const el = target();
    playResult(el, 'burst', { ms: 500 });
    clock.advance(300);
    playResult(el, 'burst', { ms: 500 });
    expect([...el.classes]).toEqual(['result-burst']);
    expect(clock.pending.size).toBe(1);
    expect(el.reads).toBeGreaterThan(0); // reflow between remove and add restarts the CSS animation
    clock.advance(300);
    expect(el.classes.has('result-burst')).toBe(true); // the first timer no longer ends it
    clock.advance(200);
    expect(el.classes.size).toBe(0);
  });

  it('a different kind replaces the playing one', () => {
    const el = target();
    playResult(el, 'check');
    playResult(el, 'shake');
    expect([...el.classes]).toEqual(['result-shake']);
    expect(clock.pending.size).toBe(1);
  });

  it('reduced motion uses the fade variant', () => {
    reducedMotion(true);
    const el = target();
    playResult(el, 'check', { ms: 300 });
    expect(el.classes.has('result-check')).toBe(true);
    expect(el.classes.has('result-fade')).toBe(true);
    clock.advance(300);
    expect(el.classes.size).toBe(0);
  });

  it('works without matchMedia (node, tests)', () => {
    vi.stubGlobal('matchMedia', undefined);
    const el = target();
    playResult(el, 'check');
    expect([...el.classes]).toEqual(['result-check']);
  });
});

describe('busy', () => {
  it('busy toggles is-busy', () => {
    const el = target();
    busy(el, true);
    expect(el.classes.has('is-busy')).toBe(true);
    busy(el, true);
    expect([...el.classes]).toEqual(['is-busy']);
    busy(el, false);
    expect(el.classes.has('is-busy')).toBe(false);
  });
});

describe('result action', () => {
  it('action plays only when key changes to a new non-null value', () => {
    const el = target();
    const action = result(el, { kind: 'check', key: 0 });
    expect(el.classes.size).toBe(0); // mounting is not an outcome

    action.update({ kind: 'check', key: 0 });
    expect(el.classes.size).toBe(0); // same key

    action.update({ kind: 'check', key: 1 });
    expect(el.classes.has('result-check')).toBe(true);
    clock.advance(900);

    action.update(null);
    action.update({ kind: 'check', key: null });
    expect(el.classes.size).toBe(0); // null never plays

    action.update({ kind: 'burst', key: 2 });
    expect(el.classes.has('result-burst')).toBe(true);
  });

  it('action passes text and ms through', () => {
    const el = target();
    const action = result(el, null);
    action.update({ kind: 'pill', key: 1, text: 'Copied', ms: 400 });
    expect(el.dataset.resultText).toBe('Copied');
    clock.advance(399);
    expect(el.classes.has('result-pill')).toBe(true);
    clock.advance(1);
    expect(el.classes.size).toBe(0);
  });

  it('destroy cancels a pending result', () => {
    const el = target();
    const action = result(el, null);
    action.update({ kind: 'check', key: 1 });
    expect(clock.pending.size).toBe(1);
    action.destroy();
    expect(clock.pending.size).toBe(0);
  });
});
