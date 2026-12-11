export type Stem = { track: number; label: string };

/**
 * Which audio tracks to play (1-based) and their toggle labels, by number of audio tracks.
 * OBS track 1 is the full mix; when separate stems exist we play those instead
 * (playing both would double the sound).
 */
export function layoutFor(audioTracks: number): Stem[] {
  if (audioTracks >= 4) {
    return [
      { track: 2, label: 'Game' },
      { track: 3, label: 'Discord' },
      { track: 4, label: 'Mic' },
    ];
  }
  if (audioTracks === 3) {
    return [
      { track: 2, label: 'Game + Discord' },
      { track: 3, label: 'Mic' },
    ];
  }
  if (audioTracks >= 1) return [{ track: 1, label: 'All' }];
  return [];
}
