import { describe, expect, it } from 'vitest';
import { audioStartOffset, heardTime, needsResync } from './sync';

describe('sync math (video is the clock)', () => {
  it('audio starts where the video will be when the sound is actually heard', () => {
    expect(audioStartOffset(10, 0.05, 0.05)).toBeCloseTo(10.1, 9);
  });
  it('heardTime is the media time reaching the speakers now', () => {
    // started at ctx 5.0 with offset 10.1, latency 0.05: at ctx 5.05 we hear 10.1
    expect(heardTime(10.1, 5.05, 5.0, 0.05)).toBeCloseTo(10.1, 9);
    expect(heardTime(10.1, 6.05, 5.0, 0.05)).toBeCloseTo(11.1, 9);
  });
  it('resync only past 30 ms drift and at most every 400 ms', () => {
    expect(needsResync(0.031, 401)).toBe(true);
    expect(needsResync(0.031, 399)).toBe(false);
    expect(needsResync(-0.05, 1000)).toBe(true);
    expect(needsResync(0.02, 1000)).toBe(false);
  });
});
