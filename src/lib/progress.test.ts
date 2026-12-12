import { describe, expect, it } from 'vitest';
import type { ClipInfo } from './api';
import { applyProgress, isScanning, trackScan } from './progress';

const clip = (name: string): ClipInfo => ({
  path: `C:\\c\\${name}.mp4`, name, folder: 'C:\\c', size: 1, modifiedMs: 1, duration: 60, audioTracks: 1, hasVideo: true, thumb: null,
});

describe('applyProgress', () => {
  it('applyProgress_used_while_scanning', () => {
    const current = [clip('old')];
    const partial = [clip('a'), clip('b')];
    expect(applyProgress(true, current, partial)).toBe(partial);
  });
  it('applyProgress_ignored_when_idle', () => {
    const current = [clip('final')];
    expect(applyProgress(false, current, [clip('stale')])).toBe(current);
  });
  it('applyProgress_ignores_empty_partial', () => {
    const current = [clip('shown')];
    expect(applyProgress(true, current, [])).toBe(current);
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
