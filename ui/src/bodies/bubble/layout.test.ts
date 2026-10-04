import { describe, expect, it } from "vitest";
import { cardCenter, tuckDirection } from "./layout";

const work = { x: 0, y: 0, width: 1000, height: 800 };
const card = { width: 300, height: 150 };

describe("cardCenter", () => {
  it("grows inwards from a right-docked bubble", () => {
    const c = cardCenter({ x: 960, y: 400 }, "right", work, card, 52);
    expect(c.x + card.width / 2).toBeCloseTo(960 + 26);
    expect(c.y).toBe(400);
  });

  it("stays on screen near a corner", () => {
    const c = cardCenter({ x: 40, y: 40 }, "top-left", work, card, 52);
    expect(c.x - card.width / 2).toBeGreaterThanOrEqual(8);
    expect(c.y - card.height / 2).toBeGreaterThanOrEqual(8);
  });

  it("free bubble grows towards the larger side", () => {
    const c = cardCenter({ x: 800, y: 400 }, "free", work, card, 52);
    expect(c.x).toBeLessThan(800);
  });

  it("clamps vertically inside the work area", () => {
    const c = cardCenter({ x: 960, y: 10 }, "right", work, card, 52);
    expect(c.y - card.height / 2).toBe(8);
  });
});

describe("tuckDirection", () => {
  it("points off screen", () => {
    expect(tuckDirection("right")).toEqual({ x: 1, y: 0 });
    expect(tuckDirection("top-left")).toEqual({ x: -1, y: -1 });
    expect(tuckDirection("free")).toEqual({ x: 0, y: 0 });
  });
});
