import { describe, expect, it } from 'vitest';
import type { ClipInfo, GameSource } from './api';
import { commonGame, gameCounts, gameLabel, groupByGame, NOT_A_GAME, UNTAGGED } from './games';

let t = 1000;
const clip = (name: string, game: string | null, gameSource: GameSource = game ? 'detected' : 'none'): ClipInfo => ({
  path: `C:\\c\\${name}.mp4`, name, folder: 'C:\\c', size: 1, modifiedMs: t--, duration: 60, audioTracks: 1, hasVideo: true, thumb: null, game, gameSource, cloud: false,
});

describe('gameLabel', () => {
  it('names the game, Not a game, or Untagged', () => {
    expect(gameLabel(clip('a', 'Fortnite'))).toBe('Fortnite');
    expect(gameLabel(clip('b', null, 'manual'))).toBe(NOT_A_GAME);
    expect(gameLabel(clip('c', null, 'detected'))).toBe(NOT_A_GAME);
    expect(gameLabel(clip('d', null, 'none'))).toBe(UNTAGGED);
  });
});

describe('gameCounts', () => {
  it('games_merge_by_normalized_name', () => {
    const clips = [clip('a', 'Fortnite'), clip('b', 'fortnite'), clip('c', 'Fort Nite', 'folder'), clip('d', 'Valorant')];
    expect(gameCounts(clips)).toEqual([
      { label: 'Fortnite', count: 3 },
      { label: 'Valorant', count: 1 },
    ]);
  });
  it('counts_order_games_then_not_a_game_then_untagged', () => {
    const clips = [
      clip('u1', null), clip('n1', null, 'manual'), clip('z1', 'Zelda'), clip('a1', 'Apex'),
      clip('u2', null), clip('z2', 'Zelda'), clip('n2', null, 'detected'), clip('u3', null), clip('b1', 'Brawl'),
    ];
    expect(gameCounts(clips)).toEqual([
      { label: 'Zelda', count: 2 },
      { label: 'Apex', count: 1 },
      { label: 'Brawl', count: 1 },
      { label: NOT_A_GAME, count: 2 },
      { label: UNTAGGED, count: 3 },
    ]);
  });
  it('leaves out empty Not a game / Untagged', () => {
    expect(gameCounts([clip('a', 'Apex')])).toEqual([{ label: 'Apex', count: 1 }]);
    expect(gameCounts([])).toEqual([]);
  });
});

describe('groupByGame', () => {
  it('group_by_game_keeps_newest_first', () => {
    const clips = [clip('u1', null), clip('a1', 'Apex'), clip('z1', 'Zelda'), clip('a2', 'apex'), clip('z2', 'Zelda'), clip('z3', 'Zelda')];
    expect(groupByGame(clips).map((g) => [g.label, g.items.map((c) => c.name)])).toEqual([
      ['Zelda', ['z1', 'z2', 'z3']],
      ['Apex', ['a1', 'a2']],
      [UNTAGGED, ['u1']],
    ]);
  });
  it('keeps keys unique when a game is named like a bucket', () => {
    const keys = groupByGame([clip('g', 'Untagged'), clip('u', null), clip('h', 'No app'), clip('n', null, 'manual')]).map((g) => g.key);
    expect(new Set(keys).size).toBe(4);
  });
});

describe('commonGame', () => {
  it('common_game_only_when_all_targets_share_it', () => {
    expect(commonGame([clip('a', 'Fortnite'), clip('b', 'fort nite', 'manual')])).toEqual({ game: 'Fortnite' });
    expect(commonGame([clip('a', null, 'manual'), clip('b', null, 'detected')])).toEqual({ game: null });
    expect(commonGame([clip('a', 'Fortnite'), clip('b', 'Valorant')])).toBeNull();
    expect(commonGame([clip('a', 'Fortnite'), clip('b', null, 'manual')])).toBeNull();
    expect(commonGame([clip('a', null)])).toBeNull(); // Untagged: nothing to tick
    expect(commonGame([])).toBeNull();
  });
});
