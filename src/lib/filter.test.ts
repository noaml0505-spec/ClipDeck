import { describe, expect, it } from 'vitest';
import type { ClipInfo } from './api';
import { filterClips } from './filter';
import { nameError } from './names';

const clip = (name: string): ClipInfo => ({
  path: `C:\\c\\${name}.mp4`, name, folder: 'C:\\c', size: 1, modifiedMs: 1, duration: 60, audioTracks: 4, hasVideo: true, thumb: null, game: null, gameSource: 'none',
});
const clips = [clip('Replay 2026-12-09'), clip('קליפ מטורף'), clip('UltraKill'), clip('replay old')];

describe('filterClips', () => {
  it('returns everything for an empty query', () => {
    expect(filterClips(clips, '  ', false, new Set())).toEqual(clips);
  });
  it('matches case-insensitively and keeps order', () => {
    expect(filterClips(clips, 'REPLAY', false, new Set()).map((c) => c.name)).toEqual(['Replay 2026-12-09', 'replay old']);
  });
  it('matches Hebrew', () => {
    expect(filterClips(clips, 'קליפ', false, new Set()).map((c) => c.name)).toEqual(['קליפ מטורף']);
  });
  it('favorites only (paths compared case-insensitively)', () => {
    const favs = new Set(['c:\\c\\ultrakill.mp4']);
    expect(filterClips(clips, '', true, favs).map((c) => c.name)).toEqual(['UltraKill']);
    expect(filterClips(clips, 'replay', true, favs)).toEqual([]);
  });
});

describe('nameError', () => {
  it('accepts normal and Hebrew names', () => {
    expect(nameError('Best clip')).toBeNull();
    expect(nameError('הקליפ הכי טוב')).toBeNull();
  });
  it('explains what is wrong', () => {
    expect(nameError('   ')).toBe("Name can't be empty.");
    expect(nameError('a:b')).toBe("Names can't contain :");
    expect(nameError('end.')).toBe("Names can't end with a dot.");
    expect(nameError('con')).toBe('con is reserved by Windows.');
  });
});
