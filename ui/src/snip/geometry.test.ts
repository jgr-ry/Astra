import { describe, expect, it } from "vitest";
import { between, toDevice } from "./geometry";

describe("the snipping layer", () => {
  it("takes the rectangle between the two points, dragged any way", () => {
    expect(between({ x: 10, y: 20 }, { x: 110, y: 70 })).toEqual({ x: 10, y: 20, w: 100, h: 50 });
    expect(between({ x: 110, y: 70 }, { x: 10, y: 20 })).toEqual({ x: 10, y: 20, w: 100, h: 50 });
    expect(between({ x: 5, y: 5 }, { x: 5, y: 5 })).toEqual({ x: 5, y: 5, w: 0, h: 0 });
  });

  it("speaks the monitor's pixels at any scale", () => {
    expect(toDevice({ x: 10, y: 20, w: 100, h: 50 }, 1)).toEqual({ x: 10, y: 20, width: 100, height: 50 });
    expect(toDevice({ x: 10, y: 20, w: 100, h: 50 }, 1.5)).toEqual({ x: 15, y: 30, width: 150, height: 75 });
    expect(toDevice({ x: 10.4, y: 0, w: 33.3, h: 1 }, 1.25)).toEqual({ x: 13, y: 0, width: 42, height: 1 });
  });
});
