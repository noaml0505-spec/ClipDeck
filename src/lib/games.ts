import type { ClipInfo } from './api';

export const NOT_A_GAME = 'Not a game';
export const UNTAGGED = 'Untagged';

/** Same rule as the Rust side: case- and whitespace-insensitive. */
export const normalizeGame = (name: string) => name.replace(/\s+/g, '').toLowerCase();

/** What a clip is filed under: its game, `Not a game` (tagged as such) or `Untagged`. */
export function gameLabel(c: ClipInfo): string {
  if (c.game !== null) return c.game;
  return c.gameSource === 'none' ? UNTAGGED : NOT_A_GAME;
}

export type GameGroup = { key: string; label: string; items: ClipInfo[] };

/**
 * Clips split by game: games with the most clips first (ties by name), then Not a game, then
 * Untagged; empty groups are left out. Spellings that normalize alike share one group, labelled
 * with the first one seen. Items keep the input order (newest first). `key` is unique even when
 * a game is literally named "Untagged" or "Not a game".
 */
export function groupByGame(clips: ClipInfo[]): GameGroup[] {
  const byKey = new Map<string, GameGroup>();
  let notAGame: GameGroup | undefined;
  let untagged: GameGroup | undefined;
  for (const c of clips) {
    if (c.game === null) {
      if (c.gameSource === 'none') (untagged ??= { key: 'bucket:untagged', label: UNTAGGED, items: [] }).items.push(c);
      else (notAGame ??= { key: 'bucket:not-a-game', label: NOT_A_GAME, items: [] }).items.push(c);
      continue;
    }
    const key = normalizeGame(c.game);
    let group = byKey.get(key);
    if (!group) byKey.set(key, (group = { key: `game:${key}`, label: c.game, items: [] }));
    group.items.push(c);
  }
  const games = [...byKey.values()].sort(
    (a, b) => b.items.length - a.items.length || a.label.localeCompare(b.label, undefined, { sensitivity: 'base' }),
  );
  if (notAGame) games.push(notAGame);
  if (untagged) games.push(untagged);
  return games;
}

/** Chip list for the library: same order and merging as `groupByGame`. */
export function gameCounts(clips: ClipInfo[]): { label: string; count: number }[] {
  return groupByGame(clips).map((g) => ({ label: g.label, count: g.items.length }));
}

/**
 * The tag every clip in `clips` shares, for the ✓ in the Game ▸ menu: `{ game: name }` (as the
 * first clip spells it), `{ game: null }` when all are Not a game, otherwise (mixed, Untagged or
 * empty) `null`.
 */
export function commonGame(clips: ClipInfo[]): { game: string | null } | null {
  if (clips.length === 0) return null;
  const key = (c: ClipInfo) => (c.game !== null ? `game:${normalizeGame(c.game)}` : c.gameSource === 'none' ? null : 'not-a-game');
  const first = key(clips[0]);
  if (first === null || clips.some((c) => key(c) !== first)) return null;
  return { game: clips[0].game };
}
