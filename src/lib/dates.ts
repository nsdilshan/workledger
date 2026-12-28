export function todayIso(): string {
  const d = new Date();
  return toIsoDate(d);
}

export function toIsoDate(d: Date): string {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

export function addDays(iso: string, days: number): string {
  const d = new Date(`${iso}T12:00:00`);
  d.setDate(d.getDate() + days);
  return toIsoDate(d);
}

/** First day of the month `months` away from the month containing `iso`. */
export function addMonths(iso: string, months: number): string {
  const d = new Date(`${iso.slice(0, 7)}-01T12:00:00`);
  d.setMonth(d.getMonth() + months);
  return toIsoDate(d);
}

/** The Sunday on or before the given date. */
export function weekStartOf(iso: string): string {
  return addDays(iso, -new Date(`${iso}T12:00:00`).getDay());
}

/** Sunday-first weeks covering the month that contains `iso`. */
export function monthWeeks(iso: string): Array<{ start: string; days: string[] }> {
  const month = iso.slice(0, 7);
  const weeks: Array<{ start: string; days: string[] }> = [];
  let start = weekStartOf(`${month}-01`);
  do {
    const first = start;
    weeks.push({
      start: first,
      days: Array.from({ length: 7 }, (_, i) => addDays(first, i)),
    });
    start = addDays(start, 7);
  } while (start.slice(0, 7) === month);
  return weeks;
}

export function weekdayLabel(iso: string): string {
  return new Date(`${iso}T12:00:00`).toLocaleDateString(undefined, {
    weekday: 'short',
  });
}

export function formatDay(iso: string, withYear = false): string {
  return new Date(`${iso}T12:00:00`).toLocaleDateString(undefined, {
    day: 'numeric',
    month: 'short',
    ...(withYear ? { year: 'numeric' } : {}),
  });
}

export function formatMonth(iso: string): string {
  return new Date(`${iso}T12:00:00`).toLocaleDateString(undefined, {
    month: 'long',
    year: 'numeric',
  });
}

export function formatWeek(start: string): string {
  return `${formatDay(start)} – ${formatDay(addDays(start, 6), true)}`;
}

export function formatHours(hours?: number | null): string {
  if (hours == null || Number.isNaN(hours)) return '—';
  return `${hours.toFixed(hours % 1 === 0 ? 0 : 2)}h`;
}
