// Countdowns (Settings › Hoy): days left until something, in local days.
// Mirrors `Countdown::days_left` (crates/astra-core/src/config/domains.rs).

import type { Countdown } from "./bridge";

/** Local midnight of "YYYY-MM-DD" (null: not a real day). */
function dayOf(y: number, m: number, d: number): Date | null {
  const t = new Date(y, m - 1, d);
  return t.getFullYear() === y && t.getMonth() === m - 1 && t.getDate() === d ? t : null;
}

/** Days from `now` to its day (0: today); a yearly one counts to its next
 *  time (29 February: the 28th in other years). Null: past or not a day. */
export function daysLeft(c: Countdown, now: Date): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(c.date);
  if (!m) return null;
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
  if (!dayOf(y, mo, d)) return null;
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const on = (year: number) => dayOf(year, mo, d) ?? dayOf(year, mo, d - 1);
  let day = c.yearly ? on(today.getFullYear()) : dayOf(y, mo, d);
  if (c.yearly && day && day < today) day = on(today.getFullYear() + 1);
  if (!day) return null;
  const left = Math.round((day.getTime() - today.getTime()) / 86_400_000);
  return left >= 0 ? left : null;
}

/** The nearest countdown still to come, with its days left. */
export function nearest(list: Countdown[], now: Date): { c: Countdown; days: number } | null {
  let best: { c: Countdown; days: number } | null = null;
  for (const c of list) {
    const days = daysLeft(c, now);
    if (days !== null && (!best || days < best.days)) best = { c, days };
  }
  return best;
}
