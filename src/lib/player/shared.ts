import { AudioCache, decodeStems } from './audioCache';

// One AudioContext and one stem cache for the app's lifetime, so reopening a clip is instant.
let ctx: AudioContext | null = null;
let cache: AudioCache | null = null;

export function audio(): { ctx: AudioContext; cache: AudioCache } {
  ctx ??= new AudioContext({ latencyHint: 'interactive' });
  cache ??= new AudioCache(decodeStems(ctx), 3);
  return { ctx, cache };
}
