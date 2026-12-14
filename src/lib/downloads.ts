import type { ClipInfo } from './api';

/** Download progress 0..1; 0 while the size is unknown. */
export function ratio(done: number, total: number): number {
  return total > 0 ? Math.min(1, done / total) : 0;
}

/** `clips` with the clip at `updated.path` replaced; the same array when it isn't there. */
export function patchClip(clips: ClipInfo[], updated: ClipInfo): ClipInfo[] {
  const i = clips.findIndex((c) => c.path === updated.path);
  if (i < 0) return clips;
  const out = clips.slice();
  out[i] = updated;
  return out;
}
