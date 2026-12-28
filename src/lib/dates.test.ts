import { describe, expect, it } from 'vitest';
import { addMonths, formatHours, monthWeeks, weekStartOf } from './dates';

describe('formatHours', () => {
  it('formats whole and fractional hours', () => {
    expect(formatHours(2)).toBe('2h');
    expect(formatHours(1.5)).toBe('1.50h');
    expect(formatHours(null)).toBe('—');
  });
});

describe('weeks', () => {
  it('start on Sunday', () => {
    expect(weekStartOf('2026-12-20')).toBe('2026-12-20');
    expect(weekStartOf('2026-12-26')).toBe('2026-12-20');
    expect(weekStartOf('2027-01-01')).toBe('2026-12-27');
  });

  it('cover the whole month', () => {
    const december = monthWeeks('2026-12-15');
    expect(december).toHaveLength(5);
    expect(december[0]?.start).toBe('2026-11-29');
    expect(december[4]?.days[6]).toBe('2027-01-02');
    expect(monthWeeks('2026-02-10')).toHaveLength(4);
  });

  it('step months across a year end', () => {
    expect(addMonths('2026-12-31', 1)).toBe('2027-01-01');
    expect(addMonths('2027-01-31', -1)).toBe('2026-12-01');
  });
});
