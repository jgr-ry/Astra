import { describe, expect, it } from "vitest";
import { daysFrom, placeDate } from "./forecast";

const day = (date: string) => ({ date });

describe("Today's days", () => {
  it("dates the place's today in its own zone", () => {
    // 27 Nov 2026, 23:30 UTC: still the 27th in London, already the 28th in Madrid.
    const t = Date.UTC(2026, 10, 27, 23, 30);
    expect(placeDate(t, "Europe/London")).toBe("2026-11-27");
    expect(placeDate(t, "Europe/Madrid")).toBe("2026-11-28");
    // An unknown zone falls back to the PC's own instead of failing.
    expect(placeDate(t, "Not/AZone")).toMatch(/^\d{4}-\d{2}-\d{2}$/);
  });

  it("never calls yesterday's forecast today", () => {
    const forecast = ["2026-11-27", "2026-11-28", "2026-11-29", "2026-11-30", "2026-12-01", "2026-12-02"].map(day);
    // Read on the 27th, shown after midnight in Madrid (the PC slept, or the network was down).
    const afterMidnight = Date.UTC(2026, 10, 27, 23, 30);
    expect(daysFrom(forecast, afterMidnight, "Europe/Madrid", 4).map((d) => d.date)).toEqual(["2026-11-28", "2026-11-29", "2026-11-30", "2026-12-01"]);
    // The same day: today and the next three.
    const noon = Date.UTC(2026, 10, 27, 11, 0);
    expect(daysFrom(forecast, noon, "Europe/Madrid", 4).map((d) => d.date)).toEqual(["2026-11-27", "2026-11-28", "2026-11-29", "2026-11-30"]);
    // All of it old: nothing (the page shows no forecast rather than a wrong one).
    expect(daysFrom(forecast, Date.UTC(2026, 11, 9, 12), "Europe/Madrid", 4)).toEqual([]);
  });
});
