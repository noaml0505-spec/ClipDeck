import { describe, expect, it } from 'vitest';
import { layoutFor } from './trackLayout';

const s = (track: number, label: string) => ({ track, label });

describe('layoutFor', () => {
  it('4 tracks → Game / Discord / Mic stems (track 1 = full mix is skipped)', () => {
    expect(layoutFor(4)).toEqual([s(2, 'Game'), s(3, 'Discord'), s(4, 'Mic')]);
  });
  it('3 tracks (older clips) → Game + Discord / Mic', () => {
    expect(layoutFor(3)).toEqual([s(2, 'Game + Discord'), s(3, 'Mic')]);
  });
  it('1 or 2 tracks (edited clips) → track 1 only', () => {
    expect(layoutFor(2)).toEqual([s(1, 'All')]);
    expect(layoutFor(1)).toEqual([s(1, 'All')]);
  });
  it('no audio → no stems', () => {
    expect(layoutFor(0)).toEqual([]);
  });
  it('extra tracks beyond 4 are ignored', () => {
    expect(layoutFor(5)).toEqual(layoutFor(4));
  });
});
