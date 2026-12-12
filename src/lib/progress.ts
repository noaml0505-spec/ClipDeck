import type { ClipInfo } from './api';

/** Library scans started by this window that have not settled yet. */
let inFlight = 0;

/** Mark `p` as a library scan for as long as it is pending. */
export async function trackScan<T>(p: Promise<T>): Promise<T> {
  inFlight++;
  try {
    return await p;
  } finally {
    inFlight--;
  }
}

export const isScanning = () => inFlight > 0;

/** A clip list and the generation of the scan that made it (mirrors the Rust `Library`). */
export type Library = { generation: number; clips: ClipInfo[] };

/**
 * Decides which library list to show. Scans can overlap and replies and events can arrive out
 * of order, so a list from an older scan than the one shown is dropped, and so is a partial
 * once its scan's final list is shown. Each method returns the list to show, or null to keep
 * the current one.
 */
export class LibraryView {
  private shown = 0;
  private final = false;

  private stale(generation: number): boolean {
    return generation < this.shown || (generation === this.shown && this.final);
  }

  /** A finished scan's list (`list_clips` or `library-changed`). Generation 0 means none yet. */
  full(lib: Library): ClipInfo[] | null {
    if (lib.generation === 0 || this.stale(lib.generation)) return null;
    this.shown = lib.generation;
    this.final = true;
    return lib.clips;
  }

  /**
   * A `library-progress` partial: shown only while this window waits for a scan, and an empty
   * partial never blanks a grid that is already shown.
   */
  partial(scanning: boolean, lib: Library): ClipInfo[] | null {
    if (!scanning || lib.clips.length === 0 || this.stale(lib.generation)) return null;
    this.shown = lib.generation;
    this.final = false;
    return lib.clips;
  }
}
