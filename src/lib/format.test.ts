import { describe, expect, it } from 'vitest';
import { dayLabel, formatTime } from './format';

describe('formatTime', () => {
  it('formats m:ss', () => {
    expect(formatTime(59.9)).toBe('0:59');
    expect(formatTime(60)).toBe('1:00');
    expect(formatTime(NaN)).toBe('0:00');
  });
});

describe('dayLabel', () => {
  const now = new Date(2026, 11, 9, 23, 0);
  it('names today and yesterday', () => {
    expect(dayLabel(new Date(2026, 11, 9, 0, 5).getTime(), now)).toBe('Today');
    expect(dayLabel(new Date(2026, 11, 8, 23, 59).getTime(), now)).toBe('Yesterday');
  });
  it('uses a short date otherwise, with the year only for other years', () => {
    expect(dayLabel(new Date(2026, 11, 5).getTime(), now)).toBe('Sat, Dec 5');
    expect(dayLabel(new Date(2025, 0, 2).getTime(), now)).toBe('Thu, Jan 2, 2025');
  });
});
