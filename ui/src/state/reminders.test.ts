import { describe, expect, it } from "vitest";
import { Catalog } from "../shared/i18n";
import { whenText } from "./reminders";

const es = new Catalog("es-ES");
const date = (d: Date, o: Intl.DateTimeFormatOptions) => es.date(d, o);
const t = (k: string, a?: Record<string, string>) => es.t(k, a);
// Friday 30 October 2026, 14:00 local time.
const now = new Date(2026, 9, 30, 14, 0).getTime();
const at = (day: number, h: number, m = 0) => new Date(2026, 9, day, h, m).getTime();

describe("when a reminder rings, as the list says it", () => {
  it("today and tomorrow by name, the coming week by weekday, later by date", () => {
    expect(whenText(at(30, 17, 30), now, date, t)).toBe("Hoy, 17:30");
    expect(whenText(at(31, 9), now, date, t)).toBe("Mañana, 9:00");
    const monday = whenText(at(33, 10), now, date, t);
    expect(monday).toMatch(/^lun\.? 10:00$/);
    const later = whenText(at(40, 10), now, date, t);
    expect(later).toMatch(/^9 nov\.? 10:00$/);
  });
});
