import type { ClipInfo } from '$lib/api';
import { layoutFor, type Stem } from '$lib/trackLayout';
import type { AudioCache } from './audioCache';
import { audioStartOffset, heardTime, needsResync } from './sync';

const SCHEDULE_AHEAD = 0.05;
const RAMP = 0.005; // gain time-constant (~15 ms to settle)

/**
 * Plays a muted <video> with its audio stems mixed in Web Audio.
 * The video is the clock and is never rate-adjusted (that caused visible stutter in the spike);
 * audio (re)starts aligned to it, and restarts again if drift exceeds 30 ms.
 * Play / pause / seek only drive the video; a per-frame loop keeps audio following it.
 */
export class MultiTrackPlayer {
  stems: Stem[] = [];
  private enabled: boolean[] = [];
  private buffers: AudioBuffer[] | null = null;
  private gains: GainNode[] = [];
  private sources: AudioBufferSourceNode[] = [];
  private master: GainNode;
  private offset = 0;
  private ctxStart = 0;
  private running = false;
  private lastResync = 0;
  private loadToken = 0;
  private raf = 0;

  constructor(
    private video: HTMLVideoElement,
    private ctx: AudioContext,
    private cache: AudioCache,
  ) {
    this.master = ctx.createGain();
    this.master.connect(ctx.destination);
    video.muted = true;
    const tick = () => {
      this.tick();
      this.raf = requestAnimationFrame(tick);
    };
    this.raf = requestAnimationFrame(tick);
  }

  get currentTime() { return this.video.currentTime; }
  get duration() { return this.video.duration || 0; }
  get paused() { return this.video.paused; }

  /** Start showing `clip` (video immediately; audio joins once its stems are decoded). */
  async load(clip: ClipInfo, src: string, autoplay = true): Promise<void> {
    const token = ++this.loadToken;
    this.stopAudio();
    this.buffers = null;
    this.gains.forEach((g) => g.disconnect());
    this.stems = layoutFor(clip.audioTracks);
    this.enabled = this.stems.map(() => true);
    this.gains = this.stems.map(() => {
      const g = this.ctx.createGain();
      g.connect(this.master);
      return g;
    });
    this.video.src = src;
    if (autoplay) this.play();
    try {
      const buffers = await this.cache.get(clip);
      if (token === this.loadToken) this.buffers = buffers;
    } catch (e) {
      console.warn('audio stems unavailable', e);
    }
  }

  play() {
    this.ctx.resume().catch(() => {});
    this.video.play().catch(() => {});
  }
  pause() { this.video.pause(); }
  toggle() { this.video.paused ? this.play() : this.pause(); }
  seek(t: number) { this.video.currentTime = Math.max(0, Math.min(t, this.duration)); }
  setVolume(v: number) { this.master.gain.setTargetAtTime(v, this.ctx.currentTime, RAMP); }

  setStemEnabled(i: number, on: boolean) {
    this.enabled[i] = on;
    this.gains[i]?.gain.setTargetAtTime(on ? 1 : 0, this.ctx.currentTime, RAMP);
  }
  isStemEnabled(i: number) { return this.enabled[i] ?? false; }

  destroy() {
    cancelAnimationFrame(this.raf);
    this.loadToken++;
    this.stopAudio();
    this.video.pause();
    this.video.removeAttribute('src');
    this.video.load();
    this.master.disconnect();
  }

  private latency() {
    return (this.ctx.outputLatency || 0) + (this.ctx.baseLatency || 0);
  }

  private videoRunning() {
    const v = this.video;
    return !v.paused && !v.seeking && !v.ended && v.readyState >= 3;
  }

  private tick() {
    if (!this.running) {
      if (this.buffers && this.videoRunning()) this.startAudio();
      return;
    }
    if (!this.videoRunning()) {
      this.stopAudio();
      return;
    }
    const drift = this.video.currentTime - heardTime(this.offset, this.ctx.currentTime, this.ctxStart, this.latency());
    if (needsResync(drift, performance.now() - this.lastResync)) this.startAudio();
  }

  private startAudio() {
    this.stopAudio();
    if (!this.buffers) return;
    const when = this.ctx.currentTime + SCHEDULE_AHEAD;
    this.offset = audioStartOffset(this.video.currentTime, SCHEDULE_AHEAD, this.latency());
    this.ctxStart = when;
    this.sources = this.buffers.map((b, i) => {
      const s = this.ctx.createBufferSource();
      s.buffer = b;
      s.connect(this.gains[i]);
      if (this.offset < b.duration) s.start(when, this.offset);
      return s;
    });
    this.running = true;
    this.lastResync = performance.now();
  }

  private stopAudio() {
    for (const s of this.sources) {
      try { s.stop(); } catch { /* never started */ }
      s.disconnect();
    }
    this.sources = [];
    this.running = false;
  }
}
