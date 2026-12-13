import type { ClipInfo } from './api';
import { gameLabel, normalizeGame } from './games';

/**
 * Name search (case-insensitive substring), an optional favorites-only filter and an optional
 * game (a `gameLabel`, compared case- and whitespace-insensitively; null = every game). Keeps order.
 */
export function filterClips(
  clips: ClipInfo[], query: string, favoritesOnly: boolean, favorites: Set<string>, game: string | null = null,
): ClipInfo[] {
  const q = query.trim().toLocaleLowerCase();
  const g = game === null ? null : normalizeGame(game);
  if (!q && !favoritesOnly && g === null) return clips;
  return clips.filter(
    (c) =>
      (!q || c.name.toLocaleLowerCase().includes(q)) &&
      (!favoritesOnly || favorites.has(c.path.toLowerCase())) &&
      (g === null || normalizeGame(gameLabel(c)) === g),
  );
}
