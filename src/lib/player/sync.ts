// Pure timing math for keeping Web Audio stems in sync with a muted <video>.
// The video is the clock; audio is (re)started so what reaches the speakers matches it.

/** Buffer offset to start at, so audio scheduled `scheduleAhead` s from now is heard in sync. */
export function audioStartOffset(videoTime: number, scheduleAhead: number, outputLatency: number): number {
  return videoTime + scheduleAhead + outputLatency;
}

/** Media time currently reaching the speakers. */
export function heardTime(offset: number, ctxNow: number, ctxStart: number, outputLatency: number): number {
  return offset + (ctxNow - ctxStart) - outputLatency;
}

export const RESYNC_THRESHOLD_S = 0.03;
export const RESYNC_MIN_INTERVAL_MS = 400;

export function needsResync(drift: number, msSinceLast: number): boolean {
  return Math.abs(drift) > RESYNC_THRESHOLD_S && msSinceLast > RESYNC_MIN_INTERVAL_MS;
}
