import { describe, expect, it } from 'vitest';
import { confirmFlow, RESULT_MS } from './confirm';

/** A manual clock plus a log of what the dialog was told to do. */
function harness(danger: boolean, action: () => Promise<void> | void) {
  let now = 0;
  const pending: { at: number; fn: () => void }[] = [];
  const log: string[] = [];
  const run = () =>
    confirmFlow({
      action,
      danger,
      close: () => log.push(`close@${now}`),
      showDone: () => log.push(`done@${now}`),
      later: (fn, ms) => pending.push({ at: now + ms, fn }),
    });
  const advance = (ms: number) => {
    now += ms;
    const due = pending.filter((p) => p.at <= now);
    for (const t of due) pending.splice(pending.indexOf(t), 1);
    for (const t of due) t.fn();
  };
  return { run, advance, log, pending };
}

describe('confirmFlow', () => {
  it('closes a plain confirm right away once the action resolves', async () => {
    const h = harness(false, async () => {});
    expect(await h.run()).toBeNull();
    expect(h.log).toEqual(['close@0']);
    expect(h.pending).toHaveLength(0);
  });

  it('shows the check for a danger confirm and holds it for RESULT_MS before closing', async () => {
    const h = harness(true, async () => {});
    expect(await h.run()).toBeNull();
    expect(h.log).toEqual(['done@0']);
    h.advance(RESULT_MS - 1);
    expect(h.log).toEqual(['done@0']);
    h.advance(1);
    expect(h.log).toEqual(['done@0', `close@${RESULT_MS}`]);
  });

  it('keeps the dialog open with the error when the action throws', async () => {
    for (const danger of [false, true]) {
      const h = harness(danger, async () => { throw new Error('file in use'); });
      expect(await h.run()).toBe('Error: file in use');
      h.advance(RESULT_MS * 2);
      expect(h.log).toEqual([]);
    }
  });

  it('treats a synchronous throw the same way', async () => {
    const h = harness(false, () => { throw 'nope'; });
    expect(await h.run()).toBe('nope');
    expect(h.log).toEqual([]);
  });
});
