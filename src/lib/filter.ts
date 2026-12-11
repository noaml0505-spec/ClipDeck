import type { ClipInfo } from './api';

/** Name search (case-insensitive substring) plus an optional favorites-only filter. Keeps order. */
export function filterClips(clips: ClipInfo[], query: string, favoritesOnly: boolean, favorites: Set<string>): ClipInfo[] {
  const q = query.trim().toLocaleLowerCase();
  if (!q && !favoritesOnly) return clips;
  return clips.filter(
    (c) =>
      (!q || c.name.toLocaleLowerCase().includes(q)) &&
      (!favoritesOnly || favorites.has(c.path.toLowerCase())),
  );
}
