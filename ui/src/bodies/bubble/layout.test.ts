import { describe, expect, it } from "vitest";
import { approach, panelCenterX, rubber } from "./layout";

describe("approach", () => {
  const a = { x: 360, y: 0 };
  it("is 0 at the anchor and 1 at the edge of the zone", () => {
    expect(approach({ x: 360, y: 0 }, a, 240, 150)).toBe(0);
    expect(approach({ x: 600, y: 0 }, a, 240, 150)).toBeCloseTo(1);
    expect(approach({ x: 360, y: 150 }, a, 240, 150)).toBeCloseTo(1);
  });
  it("is infinite above the top edge", () => {
    expect(approach({ x: 360, y: -10 }, a, 240, 150)).toBe(Infinity);
  });
});

describe("panelCenterX", () => {
  const bounds = { x: -1000, y: 0, width: 1400, height: 800 };
  it("stays under the drop when there is room", () => {
    expect(panelCenterX(0, 420, bounds)).toBe(0);
  });
  it("is pushed back inside near the monitor's edge", () => {
    expect(panelCenterX(380, 420, bounds)).toBe(400 - 10 - 210);
  });
});

describe("rubber", () => {
  it("gives less and less", () => {
    expect(rubber(0, 40, 60)).toBe(0);
    expect(rubber(60, 40, 60)).toBeCloseTo(20);
    expect(rubber(10000, 40, 60)).toBeLessThan(40);
  });
});
