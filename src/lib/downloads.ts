import type { ClipInfo } from './api';

/** Download progress 0..1; 0 while the size is unknown. */
export function ratio(done: number, total: number): number {
  return total > 0 ? Math.min(1, done / total) : 0;
}

/** `clips` with the clip at `updated.path` replaced; the same array when it isn't there. A thumbnail
 *  the list already has is kept when `updated` has none yet (it may have arrived first). */
export function patchClip(clips: ClipInfo[], updated: ClipInfo): ClipInfo[] {
  const i = clips.findIndex((c) => c.path === updated.path);
  if (i < 0) return clips;
  const out = clips.slice();
  out[i] = updated.thumb || !clips[i].thumb ? updated : { ...updated, thumb: clips[i].thumb };
  return out;
}
