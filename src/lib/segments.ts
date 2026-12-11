export type Range = { start: number; end: number };

/** Parts shorter than this are dropped rather than saved as a blink-length piece. */
const MIN_PART = 0.1;
const CUT_WIDTH = 4;

/** The parts of [start, end] that remain after removing every cut, in order. */
export function keptSegments(start: number, end: number, cuts: Range[]): Range[] {
  const sorted = [...cuts].sort((a, b) => a.start - b.start);
  const out: Range[] = [];
  let pos = start;
  for (const c of sorted) {
    if (c.end <= pos) continue;
    if (c.start >= end) break;
    if (c.start - pos >= MIN_PART) out.push({ start: pos, end: Math.min(c.start, end) });
    pos = Math.max(pos, c.end);
  }
  if (end - pos >= MIN_PART) out.push({ start: pos, end });
  return out;
}

/** A new cut around the playhead, kept inside [start, end]; null if the playhead is already in a cut. */
export function newCut(at: number, start: number, end: number, cuts: Range[]): Range | null {
  if (cuts.some((c) => at >= c.start && at <= c.end)) return null;
  const s = Math.max(start, Math.min(at - CUT_WIDTH / 2, end - CUT_WIDTH));
  return { start: s, end: Math.min(end, s + CUT_WIDTH) };
}
