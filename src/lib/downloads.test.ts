import { describe, expect, it } from 'vitest';
import type { ClipInfo } from './api';
import { patchClip, ratio } from './downloads';

const clip = (name: string, cloud = false): ClipInfo => ({
  path: `C:\\c\\${name}.mp4`, name, folder: 'C:\\c', size: 1, modifiedMs: 1, duration: 0, audioTracks: 0, hasVideo: true, thumb: null,
  game: null, gameSource: 'none', cloud,
});

describe('downloads', () => {
  it('ratio is done/total, 0 when the size is unknown', () => {
    expect(ratio(5, 10)).toBe(0.5);
    expect(ratio(0, 0)).toBe(0);
    expect(ratio(12, 10)).toBe(1);
  });

  it('patchClip replaces the clip with the same path and keeps the rest as they are', () => {
    const a = clip('a'), b = clip('b', true), c = clip('c');
    const b2 = { ...b, cloud: false, audioTracks: 4, duration: 30 };
    const out = patchClip([a, b, c], b2);
    expect(out).toEqual([a, b2, c]);
    expect(out[0]).toBe(a);
    expect(out[2]).toBe(c);
  });

  it('patchClip keeps a thumbnail that arrived before the downloaded clip', () => {
    const b = { ...clip('b', true), thumb: 'C:\\t\\b.webp' };
    const out = patchClip([b], { ...clip('b'), duration: 30 });
    expect(out[0].thumb).toBe('C:\\t\\b.webp');
    expect(out[0].duration).toBe(30);
  });

  it('patchClip leaves the list alone when the clip is not in it', () => {
    const list = [clip('a')];
    expect(patchClip(list, clip('z'))).toBe(list);
  });
});
