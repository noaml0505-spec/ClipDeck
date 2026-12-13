// Multi-select helpers. Selections are sets of clip paths; each call returns a new set so a
// Svelte `$state` holding it updates by plain assignment.

/** `sel` with `path` added, or removed if it was already there. */
export function toggle(sel: Set<string>, path: string): Set<string> {
  const next = new Set(sel);
  if (!next.delete(path)) next.add(path);
  return next;
}

/** The paths that are in exactly one of `prev` and `next` (selected or deselected by the change). */
export function changedPaths(prev: Set<string>, next: Set<string>): string[] {
  const out: string[] = [];
  for (const p of next) if (!prev.has(p)) out.push(p);
  for (const p of prev) if (!next.has(p)) out.push(p);
  return out;
}

/** Every path from `anchor` to `to` in `order`, both ends included, in either direction. */
export function range(order: string[], anchor: string, to: string): Set<string> {
  const end = order.indexOf(to);
  if (end < 0) return new Set();
  let start = order.indexOf(anchor);
  if (start < 0) start = end;
  return new Set(order.slice(Math.min(start, end), Math.max(start, end) + 1));
}
