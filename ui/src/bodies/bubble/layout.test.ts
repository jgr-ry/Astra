import { describe, expect, it } from "vitest";
import physics from "../../shared/tokens/physics.json";
import { dropShape, emergence, followX, panelCenterX, RISE, shapeBounds, shapePath, type DropState } from "./layout";

const panel = { width: 420, height: 150 };
const T = physics.drop;
const at = (o: Partial<DropState>): DropState => ({ e: 1, ev: 0, r: 16, nx: 500, bx: 500, ox: 0, oy: 0, px: 500, panel, ...o });

describe("emergence", () => {
  it("is 0 outside the zone and grows towards the edge", () => {
    expect(emergence(80, 64)).toBe(0);
    expect(emergence(-1, 64)).toBe(0);
    const far = emergence(60, 64);
    const near = emergence(2, 64);
    expect(far).toBeGreaterThan(0);
    expect(near).toBeGreaterThan(far);
    expect(near).toBeLessThan(1);
    expect(far).toBeLessThan(RISE + 0.1);
  });
});

describe("follow and panel placement", () => {
  it("follows the pointer but keeps off the sides", () => {
    expect(followX(500, 2560, 34)).toBe(500);
    expect(followX(5, 2560, 34)).toBe(34);
    expect(followX(2559, 2560, 34)).toBe(2526);
  });
  it("opens under the click, inside the monitor", () => {
    expect(panelCenterX(1000, 420, 2560)).toBe(1000);
    expect(panelCenterX(30, 420, 2560)).toBe(220);
  });
});

describe("dropShape", () => {
  it("is entirely inside the edge at e = 0", () => {
    const s = dropShape(at({ e: 0 }), T);
    expect(s.dy + s.yb).toBeLessThan(0);
    expect(shapeBounds(s)).toBeNull();
  });
  it("hangs below the edge at e = 1: a narrow neck and a round bulb", () => {
    const s = dropShape(at({}), T);
    expect(s.dy).toBe(0);
    expect(s.a).toBeLessThan(s.w / 2);
    expect(s.rbx).toBe(s.w);
    expect(s.yb).toBeGreaterThan(2 * s.w);
    expect(shapeBounds(s)!.y1).toBe(s.yb);
  });
  it("the bulb trails the neck but never further than maxLean radii", () => {
    const s = dropShape(at({ bx: 300 }), T);
    expect(s.ax).toBe(500);
    expect(s.cx).toBeLessThan(500);
    expect(500 - s.cx).toBeLessThanOrEqual(T.maxLean * 16);
    // Leaning stretches the neck.
    expect(s.yb).toBeGreaterThan(dropShape(at({}), T).yb);
  });
  it("becomes the panel, a notch with ears, at o = 1", () => {
    const s = dropShape(at({ ox: 1, oy: 1, px: 700, bx: 520 }), T);
    expect(s).toEqual({ ax: 700, a: 210, f: T.panelEar, cx: 700, w: 210, yb: 150, rbx: T.panelRadius, rby: T.panelRadius, dy: 0 });
    expect(shapeBounds(s)).toEqual({ x0: 490 - T.panelEar, y0: 0, x1: 910 + T.panelEar, y1: 150 });
  });
  it("opens attached to the edge even from hidden (an alert)", () => {
    const s = dropShape(at({ e: 0, ox: 1, oy: 1 }), T);
    expect(s.dy).toBe(0);
  });
  it("draws one closed outline with finite numbers, at every stage", () => {
    for (const o of [0, 0.3, 0.7, 1, 1.05]) {
      for (const e of [0, 0.2, 0.5, 1, 1.15]) {
        const d = shapePath(dropShape(at({ e, ox: o, oy: o * 0.8, bx: 470, ev: 3 }), T));
        expect(d.startsWith("M")).toBe(true);
        expect(d.endsWith("Z")).toBe(true);
        expect(d).not.toMatch(/NaN|Infinity/);
      }
    }
  });
});

describe("notch", () => {
  const N = physics.notch;
  const notch = (o: Partial<DropState> & { hover?: number } = {}) =>
    dropShape(at({ px: 960, notch: { width: N.width, height: N.height, hover: o.hover ?? 0 }, ...o }), T, N);

  it("rests as a short tab centred at px, attached to the edge", () => {
    const s = notch();
    expect(s).toEqual({ ax: 960, a: N.width / 2, f: N.ear, cx: 960, w: N.width / 2, yb: N.height, rbx: N.radius, rby: N.radius, dy: 0 });
  });
  it("swells under the pointer", () => {
    const rest = notch();
    const woken = notch({ hover: 1 });
    expect(woken.w).toBe(rest.w + N.hoverGrow);
    expect(woken.yb).toBe(rest.yb + N.hoverDrop);
  });
  it("is tucked into the edge at e = 0 and stretches on the bounce", () => {
    const hidden = notch({ e: 0 });
    expect(shapeBounds(hidden)).toBeNull();
    const bounce = notch({ e: 1.15 });
    expect(bounce.yb).toBeGreaterThan(N.height);
    expect(bounce.w).toBeLessThan(N.width / 2);
  });
  it("opens into the same panel as the drop", () => {
    const fromNotch = notch({ ox: 1, oy: 1 });
    const fromDrop = dropShape(at({ ox: 1, oy: 1, px: 960 }), T);
    expect(fromNotch).toEqual(fromDrop);
  });
  it("draws finite outlines all the way", () => {
    for (const o of [0, 0.4, 1, 1.05]) {
      for (const hover of [-0.2, 0, 1, 1.2]) {
        const d = shapePath(notch({ ox: o, oy: o * 0.7, hover, e: 1.1 }));
        expect(d).not.toMatch(/NaN|Infinity/);
      }
    }
  });
});
