// Date-only calendar arithmetic uses UTC internally to avoid DST jumps.
export const TYPING_BASELINE = 40;
export const ACTIVITY_WEEKS = 26;

export function localDateKey(date: Date): string {
  return [
    String(date.getFullYear()).padStart(4, '0'),
    String(date.getMonth() + 1).padStart(2, '0'),
    String(date.getDate()).padStart(2, '0'),
  ].join('-');
}

export function dateFromKey(key: string): Date {
  return new Date(`${key}T12:00:00Z`);
}

export function activityWeeks(today: string, page = 0, weekCount = ACTIVITY_WEEKS): string[][] {
  const start = dateFromKey(today);
  start.setUTCDate(start.getUTCDate() - start.getUTCDay() - (weekCount - 1 + page * weekCount) * 7);
  return Array.from({ length: weekCount }, (_, week) =>
    Array.from({ length: 7 }, (_, weekday) => {
      const day = new Date(start);
      day.setUTCDate(start.getUTCDate() + week * 7 + weekday);
      return day.toISOString().slice(0, 10);
    }),
  );
}

export function activityLevel(count: number): number {
  if (count <= 0) return 0;
  if (count === 1) return 1;
  if (count < 5) return 2;
  if (count < 10) return 3;
  return 4;
}

export function outputMetrics(words: number, duration: number) {
  return {
    rate: duration > 0 ? Math.round(words * 60 / duration) : null,
    savedSeconds: duration > 0
      ? Math.max(0, Math.round(words * 60 / TYPING_BASELINE - duration))
      : words === 0 ? 0 : null,
  };
}
