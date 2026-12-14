import { describe, expect, it, vi } from 'vitest';
import type { ClipInfo } from '$lib/api';
import { AudioCache } from './audioCache';

const clip = (path: string): ClipInfo => ({
  path, name: path, folder: 'C:\\c', size: 1, modifiedMs: 1, duration: 60, audioTracks: 4, hasVideo: true, thumb: null, game: null, gameSource: 'none', cloud: false,
});
const fakeBuffers = (path: string) => [{ path } as unknown as AudioBuffer];

describe('AudioCache', () => {
  it('concurrent gets for one clip call the loader once', async () => {
    const loader = vi.fn(async (c: ClipInfo) => fakeBuffers(c.path));
    const cache = new AudioCache(loader, 3);
    const [a, b] = await Promise.all([cache.get(clip('a')), cache.get(clip('a'))]);
    expect(loader).toHaveBeenCalledTimes(1);
    expect(a).toBe(b);
  });

  it('keeps at most `max` clips, evicting the least recently used', async () => {
    const loader = vi.fn(async (c: ClipInfo) => fakeBuffers(c.path));
    const cache = new AudioCache(loader, 3);
    for (const p of ['a', 'b', 'c']) await cache.get(clip(p));
    await cache.get(clip('a')); // a is now most recent
    await cache.get(clip('d')); // evicts b
    expect(cache.has(clip('a'))).toBe(true);
    expect(cache.has(clip('b'))).toBe(false);
    expect(cache.has(clip('c'))).toBe(true);
    expect(cache.has(clip('d'))).toBe(true);
  });

  it('a failed load is not cached', async () => {
    let fail = true;
    const loader = vi.fn(async (c: ClipInfo) => { if (fail) throw new Error('busy'); return fakeBuffers(c.path); });
    const cache = new AudioCache(loader, 3);
    await expect(cache.get(clip('a'))).rejects.toThrow('busy');
    fail = false;
    await expect(cache.get(clip('a'))).resolves.toHaveLength(1);
  });

  it('prefetch loads without throwing on failure', async () => {
    const loader = vi.fn(async () => { throw new Error('x'); });
    const cache = new AudioCache(loader, 3);
    cache.prefetch([clip('a'), clip('b')]);
    await new Promise((r) => setTimeout(r, 0));
    expect(loader).toHaveBeenCalledTimes(2);
  });
});
