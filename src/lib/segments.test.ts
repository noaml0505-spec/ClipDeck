import { describe, expect, it } from 'vitest';
import { keptSegments, newCut } from './segments';

describe('keptSegments', () => {
  it('no cuts keeps the trim range', () => {
    expect(keptSegments(1, 9, [])).toEqual([{ start: 1, end: 9 }]);
  });
  it('a middle cut splits it in two', () => {
    expect(keptSegments(0, 60, [{ start: 20, end: 40 }])).toEqual([{ start: 0, end: 20 }, { start: 40, end: 60 }]);
  });
  it('unsorted and overlapping cuts are merged', () => {
    expect(keptSegments(0, 10, [{ start: 6, end: 8 }, { start: 2, end: 4 }, { start: 3, end: 5 }])).toEqual([
      { start: 0, end: 2 }, { start: 5, end: 6 }, { start: 8, end: 10 },
    ]);
  });
  it('cuts outside or at the edges are clipped and slivers dropped', () => {
    expect(keptSegments(2, 8, [{ start: 0, end: 3 }, { start: 7.95, end: 12 }])).toEqual([{ start: 3, end: 7.95 }]);
    expect(keptSegments(0, 10, [{ start: 0, end: 10 }])).toEqual([]);
  });
});

describe('newCut', () => {
  it('centres a 4s cut on the playhead inside the range', () => {
    expect(newCut(30, 0, 60, [])).toEqual({ start: 28, end: 32 });
  });
  it('clamps to the range', () => {
    expect(newCut(0.5, 0, 60, [])).toEqual({ start: 0, end: 4 });
  });
  it('returns null when the playhead is already in a cut', () => {
    expect(newCut(30, 0, 60, [{ start: 25, end: 35 }])).toBeNull();
  });
});
