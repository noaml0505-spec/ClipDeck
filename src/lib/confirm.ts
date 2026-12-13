/** How long a danger confirm's check stays before the dialog closes (actions never wait longer). */
export const RESULT_MS = 400;

/**
 * The confirm contract of Dialog: run the action; when it throws, nothing closes and the error
 * text comes back (the dialog stays open with it). When it succeeds, a plain confirm closes at
 * once, and a danger confirm first shows its check (`showDone`) and closes `RESULT_MS` later.
 * Returns null on success.
 */
export async function confirmFlow(opts: {
  action: () => Promise<void> | void;
  danger: boolean;
  close: () => void;
  showDone: () => void;
  later: (fn: () => void, ms: number) => unknown;
}): Promise<string | null> {
  try {
    await opts.action();
  } catch (e) {
    return String(e);
  }
  if (!opts.danger) {
    opts.close();
    return null;
  }
  opts.showDone();
  opts.later(opts.close, RESULT_MS);
  return null;
}
