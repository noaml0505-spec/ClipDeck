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

/**
 * The list to show after a `library-progress` partial arrives: the partial while a scan is in
 * flight, otherwise the current list (a late partial must not replace the final one). An empty
 * partial never blanks a grid that is already shown.
 */
export function applyProgress(scanning: boolean, current: ClipInfo[], partial: ClipInfo[]): ClipInfo[] {
  return scanning && partial.length > 0 ? partial : current;
}
