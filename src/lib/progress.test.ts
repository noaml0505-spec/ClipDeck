import { describe, expect, it } from 'vitest';
import type { ClipInfo } from './api';
import { isScanning, LibraryView, trackScan } from './progress';

const clip = (name: string): ClipInfo => ({
  path: `C:\\c\\${name}.mp4`, name, folder: 'C:\\c', size: 1, modifiedMs: 1, duration: 60, audioTracks: 1, hasVideo: true, thumb: null, game: null, gameSource: 'none', cloud: false,
});
const lib = (generation: number, ...names: string[]) => ({ generation, clips: names.map(clip) });

describe('LibraryView partials', () => {
  it('shows a partial while scanning', () => {
    const p = lib(1, 'a', 'b');
    expect(new LibraryView().partial(true, p)).toBe(p.clips);
  });
  it('ignores a partial when idle', () => {
    expect(new LibraryView().partial(false, lib(1, 'stale'))).toBeNull();
  });
  it('ignores an empty partial', () => {
    expect(new LibraryView().partial(true, lib(1))).toBeNull();
  });
  it('shows a growing scan step by step', () => {
    const v = new LibraryView();
    expect(v.partial(true, lib(1, 'a'))).not.toBeNull();
    expect(v.partial(true, lib(1, 'a', 'b'))).not.toBeNull();
  });
  it('ignores a partial that arrives after its own final list', () => {
    const v = new LibraryView();
    v.full(lib(1, 'a', 'b'));
    expect(v.partial(true, lib(1, 'a'))).toBeNull();
  });
  it('ignores partials of an older scan once a newer one is shown', () => {
    const v = new LibraryView();
    v.partial(true, lib(2, 'new'));
    expect(v.partial(true, lib(1, 'old'))).toBeNull();
  });
});

describe('LibraryView full lists', () => {
  it('shows the first list', () => {
    const l = lib(1, 'a');
    expect(new LibraryView().full(l)).toBe(l.clips);
  });
  it('drops a list older than the one shown', () => {
    const v = new LibraryView();
    v.full(lib(3, 'after rename'));
    expect(v.full(lib(2, 'before rename'))).toBeNull();
  });
  it('drops an older list even when only partials of the newer scan are shown', () => {
    const v = new LibraryView();
    v.partial(true, lib(3, 'new folders'));
    expect(v.full(lib(2, 'removed folder'))).toBeNull();
  });
  it('shows the final list of the scan whose partials are shown', () => {
    const v = new LibraryView();
    v.partial(true, lib(2, 'a'));
    const l = lib(2, 'a', 'b');
    expect(v.full(l)).toBe(l.clips);
  });
  it('does not re-apply the list already shown (keeps thumbs that arrived since)', () => {
    const v = new LibraryView();
    v.full(lib(2, 'a'));
    expect(v.full(lib(2, 'a'))).toBeNull();
  });
  it('ignores generation 0 (nothing published yet)', () => {
    expect(new LibraryView().full(lib(0))).toBeNull();
  });
});

describe('trackScan', () => {
  it('counts a scan as in flight until it settles, even when it fails', async () => {
    expect(isScanning()).toBe(false);
    let resolve!: (v: number) => void;
    const ok = trackScan(new Promise<number>((r) => (resolve = r)));
    let reject!: (e: Error) => void;
    const bad = trackScan(new Promise<number>((_, r) => (reject = r)));
    expect(isScanning()).toBe(true);
    resolve(1);
    expect(await ok).toBe(1);
    expect(isScanning()).toBe(true);
    reject(new Error('x'));
    await expect(bad).rejects.toThrow('x');
    expect(isScanning()).toBe(false);
  });
});
