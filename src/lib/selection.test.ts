import { describe, expect, it } from 'vitest';
import { changedPaths, range, toggle } from './selection';

describe('selection', () => {
  it('toggle_adds_and_removes', () => {
    const empty = new Set<string>();
    const one = toggle(empty, 'a');
    expect([...one]).toEqual(['a']);
    expect(empty.size).toBe(0); // returns a new set
    const two = toggle(one, 'b');
    expect([...two].sort()).toEqual(['a', 'b']);
    const back = toggle(two, 'a');
    expect([...back]).toEqual(['b']);
    expect(two.has('a')).toBe(true);
  });

  it('range_is_inclusive_both_directions', () => {
    const order = ['a', 'b', 'c', 'd', 'e'];
    expect([...range(order, 'b', 'd')]).toEqual(['b', 'c', 'd']);
    expect([...range(order, 'd', 'b')]).toEqual(['b', 'c', 'd']);
    expect([...range(order, 'c', 'c')]).toEqual(['c']);
  });

  it('range_falls_back_to_the_target_when_the_anchor_is_gone', () => {
    expect([...range(['a', 'b', 'c'], 'zz', 'b')]).toEqual(['b']);
  });

  it('changed_paths_lists_only_the_paths_whose_state_flipped', () => {
    const prev = new Set(['a', 'b', 'c']);
    const next = new Set(['b', 'c', 'd']);
    expect(changedPaths(prev, next).sort()).toEqual(['a', 'd']);
    expect(changedPaths(prev, new Set(prev))).toEqual([]);
    expect(changedPaths(new Set(), next).sort()).toEqual(['b', 'c', 'd']);
    expect(changedPaths(prev, new Set()).sort()).toEqual(['a', 'b', 'c']);
  });
});
