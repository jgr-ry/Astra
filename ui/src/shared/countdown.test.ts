import { describe, expect, it } from "vitest";
import { daysLeft, nearest } from "./countdown";

const at = (s: string) => new Date(`${s}T15:30:00`);

describe("countdowns", () => {
  it("counts local days, like Rust", () => {
    expect(daysLeft({ name: "x", date: "2026-12-24", yearly: false }, at("2026-12-04"))).toBe(20);
    expect(daysLeft({ name: "x", date: "2026-12-04", yearly: false }, at("2026-12-04"))).toBe(0);
    expect(daysLeft({ name: "x", date: "2026-12-01", yearly: false }, at("2026-12-04"))).toBeNull();
    expect(daysLeft({ name: "x", date: "1999-03-10", yearly: true }, at("2026-12-04"))).toBe(96);
    expect(daysLeft({ name: "x", date: "2000-02-29", yearly: true }, at("2027-02-01"))).toBe(27);
    expect(daysLeft({ name: "x", date: "2026-02-30", yearly: false }, at("2026-01-01"))).toBeNull();
  });
  it("picks the nearest one still to come", () => {
    const list = [
      { name: "Vacaciones", date: "2027-07-01", yearly: false },
      { name: "Cumple", date: "1999-12-10", yearly: true },
      { name: "Pasado", date: "2026-01-01", yearly: false },
    ];
    expect(nearest(list, at("2026-12-04"))).toEqual({ c: list[1], days: 6 });
    expect(nearest([], at("2026-12-04"))).toBeNull();
  });
});
