import { readAudioTrack, type ClipInfo } from '$lib/api';
import { layoutFor } from '$lib/trackLayout';

export type StemLoader = (clip: ClipInfo) => Promise<AudioBuffer[]>;

/** Loads and decodes every stem `layoutFor` picks, in the same order. */
export const decodeStems = (ctx: BaseAudioContext): StemLoader => (clip) =>
  Promise.all(
    layoutFor(clip.audioTracks).map(async (s) => ctx.decodeAudioData(await readAudioTrack(clip.path, s.track))),
  );

/** LRU of decoded stems (current clip and its neighbours). Keyed by path + mtime. */
export class AudioCache {
  private entries = new Map<string, Promise<AudioBuffer[]>>();

  constructor(private loader: StemLoader, private max = 3) {}

  private key(c: ClipInfo) {
    return `${c.path}|${c.modifiedMs}`;
  }

  has(clip: ClipInfo): boolean {
    return this.entries.has(this.key(clip));
  }

  get(clip: ClipInfo): Promise<AudioBuffer[]> {
    const k = this.key(clip);
    let p = this.entries.get(k);
    if (p) {
      this.entries.delete(k); // move to most-recent
    } else {
      p = this.loader(clip);
      p.catch(() => {
        if (this.entries.get(k) === p) this.entries.delete(k);
      });
    }
    this.entries.set(k, p);
    while (this.entries.size > this.max) {
      this.entries.delete(this.entries.keys().next().value!);
    }
    return p;
  }

  prefetch(clips: ClipInfo[]): void {
    for (const c of clips) this.get(c).catch(() => {});
  }
}
