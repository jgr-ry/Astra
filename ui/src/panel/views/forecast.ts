// Which days of a forecast the Today page shows (pure, so it is tested).

/** The date at the forecast's place ("2026-11-27", the form Open-Meteo
 *  dates its days in), in its time zone when known. */
export function placeDate(now: number, timeZone?: string | null): string {
  const opts: Intl.DateTimeFormatOptions = { year: "numeric", month: "2-digit", day: "2-digit" };
  let f: Intl.DateTimeFormat;
  try {
    f = new Intl.DateTimeFormat("en-US", timeZone ? { ...opts, timeZone } : opts);
  } catch {
    // A zone this browser does not know: the PC's own.
    f = new Intl.DateTimeFormat("en-US", opts);
  }
  // By parts, not by a locale's layout of the whole date.
  const part = (type: string) => f.formatToParts(now).find((p) => p.type === type)?.value ?? "";
  return `${part("year")}-${part("month")}-${part("day")}`;
}

/** The days to show from a forecast: from the place's today on (a forecast
 *  read last night, kept while the PC slept or the network was down, starts
 *  with yesterday — it must not be called "Today"), at most `n`. */
export function daysFrom<T extends { date: string }>(days: T[], now: number, timeZone: string | null | undefined, n: number): T[] {
  const today = placeDate(now, timeZone);
  return days.filter((d) => d.date >= today).slice(0, n);
}
