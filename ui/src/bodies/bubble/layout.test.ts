import { describe, expect, it } from "vitest";
import physics from "../../shared/tokens/physics.json";
import {
  dropShape,
  emergence,
  FALL,
  filmRetreat,
  followX,
  GOO_BLUR,
  GOO_UNTIL,
  islandCenter,
  notchSegments,
  notchSideWidth,
  panelCenterX,
  pillWidth,
  RISE,
  shapeBounds,
  shapePath,
  sideAt,
  type DropState,
  type Shape,
} from "./layout";

const panel = { width: 420, height: 150 };
const T = physics.drop;
const at = (o: Partial<DropState>): DropState => ({ e: 1, ev: 0, r: 16, nx: 500, bx: 500, ox: 0, oy: 0, px: 500, panel, ...o });

describe("emergence", () => {
  it("is 0 outside the zone; falls towards a pointer coming up and draws back up at the edge", () => {
    expect(emergence(80, 64)).toBe(0);
    expect(emergence(-1, 64)).toBe(0);
    const bottom = emergence(63, 64);
    const middle = emergence(32, 64);
    const edge = emergence(0, 64);
    // Coming up from below, it grows (falls) towards the pointer…
    expect(middle).toBeGreaterThan(bottom);
    expect(middle).toBeGreaterThan(1);
    // …and right at the edge it is a bead again, smaller, but out of the edge.
    expect(edge).toBeLessThan(middle);
    expect(edge).toBeLessThan(bottom);
    expect(edge).toBeGreaterThan(RISE);
    // Never a jump: neighbouring depths give neighbouring sizes.
    for (let d = 0; d < 64; d++) expect(Math.abs(emergence(d + 1, 64) - emergence(d, 64))).toBeLessThan(0.05);
  });
});

describe("liquid filter", () => {
  it("switches off below the bead's rest at the edge, so a resting drop never sits on the switch", () => {
    expect(GOO_UNTIL).toBeGreaterThan(RISE);
    expect(GOO_UNTIL).toBeLessThan(FALL.top - 0.02);
  });
  it("the film draws back smoothly and is out of the blur's reach where the filter switches off", () => {
    // Joined to the edge while the drop comes out…
    expect(filmRetreat(0)).toBe(0);
    expect(filmRetreat(RISE * 0.5)).toBe(0);
    // …gone (more than three blurs up) by the switch: switching changes nothing.
    expect(filmRetreat(GOO_UNTIL)).toBeGreaterThanOrEqual(3 * GOO_BLUR);
    // Never a jump on the way: the neck thins over several frames.
    let last = filmRetreat(0);
    for (let e = 0; e <= 1.2; e += 0.005) {
      const v = filmRetreat(e);
      expect(v).toBeGreaterThanOrEqual(last);
      expect(v - last).toBeLessThan(0.5);
      last = v;
    }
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
  it("hangs below the edge at e = 1: a bead deeper than a half-circle", () => {
    const s = dropShape(at({}), T);
    expect(s.dy).toBe(0);
    expect(s.rbx).toBe(s.w);
    expect(s.yb).toBeGreaterThan(s.w);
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
  it("hanging from the edge it is a bead: a meniscus, no neck, a round bottom", () => {
    const s = dropShape(at({}), T);
    expect(s.f).toBeCloseTo(T.ear, 5);
    // As wide at the edge as in the body: nothing to pinch into a stalk.
    expect(s.a).toBeCloseTo(s.w, 5);
    expect(s.rt).toBeUndefined();
    expect(s.rbx).toBe(s.w);
    // The bottom hangs `reach` radii under the meniscus.
    expect(s.yb).toBeCloseTo(s.f + s.rby * T.reach, 5);
  });
  it("floating (the gap) it is a pebble: round all over, no ears", () => {
    const s = dropShape(at({ float: 1 }), T);
    expect(s.f).toBe(0);
    expect(s.a).toBeCloseTo(s.w, 5);
    expect(s.rt).toBeCloseTo(s.w, 5);
    expect(s.yb).toBeCloseTo(2 * s.rby, 5);
    const d = shapePath({ ...s, dy: s.dy + 3 });
    expect(d).not.toMatch(/NaN|Infinity/);
    // Half way through letting go, the meniscus shrinks and the top rounds.
    const mid = dropShape(at({ float: 0.5 }), T);
    expect(mid.f).toBeGreaterThan(0);
    expect(mid.f).toBeLessThan(T.ear);
    expect(mid.rt!).toBeGreaterThan(0);
    expect(mid.rt!).toBeLessThan(s.rt!);
  });
  it("coming out it stretches, pulling back it squashes, and it leans after the pointer", () => {
    const still = dropShape(at({}), T);
    const out = dropShape(at({ ev: 3 }), T);
    const back = dropShape(at({ ev: -2 }), T);
    expect(out.rby).toBeGreaterThan(still.rby);
    expect(out.rbx).toBeLessThan(still.rbx);
    expect(back.rby).toBeLessThan(still.rby);
    const leaning = dropShape(at({ bx: 520 }), T);
    expect(leaning.cx).toBeGreaterThan(leaning.ax);
    expect(leaning.cx - leaning.ax).toBeLessThanOrEqual(T.maxLean * 16);
  });
  it("floating and squashed, it is flatter on top as well as below (an ellipse, not a dome)", () => {
    const s = dropShape(at({ float: 1, ev: -3 }), T);
    expect(s.rt!).toBeGreaterThan(s.rby);
    expect(s.rty).toBeCloseTo(s.rby, 5);
    // Top and bottom halves alike: the outline is as tall above its widest line as below it.
    expect(s.yb - s.rty!).toBeCloseTo(s.rty! + (s.yb - 2 * s.rby), 5);
    const d = shapePath(s);
    expect(d).toMatch(new RegExp(`^M[^A]+A${s.rt!.toFixed(2).replace(/\.?0+$/, "")} ${s.rty!.toFixed(2).replace(/\.?0+$/, "")} `));
    // Stretched (coming out) it keeps a round top over a longer bottom.
    const out = dropShape(at({ float: 1, ev: 3 }), T);
    expect(out.rty).toBeCloseTo(out.rt!, 5);
  });
  it("floating below the edge (the gap), it has no ears and a rounded top", () => {
    for (const o of [0, 0.5, 1]) {
      const s = dropShape(at({ e: 0.8, ox: o, oy: o, bx: 470 }), T);
      s.dy += 3;
      s.rt = Math.min(s.a, 16);
      const d = shapePath(s);
      // Starts on the top edge, inside the neck, and turns down with an arc.
      expect(d).toMatch(new RegExp(`^M${(s.ax - s.a + s.rt).toFixed(2).replace(/\.?0+$/, "")} ${s.dy.toFixed(2).replace(/\.?0+$/, "")}A`));
      expect(d.endsWith("Z")).toBe(true);
      expect(d).not.toMatch(/NaN|Infinity/);
      // Nothing above its own top: the gap stays clear.
      const ys = [...d.matchAll(/[MLCA][^MLCAZ]*/g)].flatMap((seg) => {
        const nums = seg[0].slice(1).trim().split(/[ ,]+/).map(Number);
        return seg[0][0] === "A" ? [nums[6]] : nums.filter((_, i) => i % 2 === 1);
      });
      expect(Math.min(...ys)).toBeGreaterThanOrEqual(s.dy - 0.01);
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

  // Several things at once: the tab grows a segment per thing, never splits.
  const split = (right: number, left: number, o: Partial<DropState> & { hover?: number } = {}) =>
    dropShape(at({ px: 960, notch: { width: N.width, height: N.height, hover: o.hover ?? 0, right, left }, ...o }), T, N);

  it("grows a segment on the right for a second thing, staying one tab centred on px", () => {
    const one = notch();
    const two = split(N.sideValue, 0);
    expect(two.cx).toBe(960);
    expect(two.w).toBe(one.w + N.sideValue / 2);
    expect(two.sides).toBeUndefined();
    expect(two.segs).toEqual([{ x0: 960 + two.w - N.sideValue, x1: 960 + two.w, slot: 0 }]);
    // Still one outline glued to the edge (ears, no rounded top).
    expect(two.f).toBe(N.ear);
    expect(two.rt).toBeUndefined();
    expect(shapePath(two).match(/M/g)).toHaveLength(1);
  });
  it("grows a third on the left; a click in each segment picks it, the middle picks none", () => {
    const three = split(N.sideValue, N.sideGlyph);
    expect(three.w).toBe(N.width / 2 + (N.sideValue + N.sideGlyph) / 2);
    const right = 960 + three.w;
    const left = 960 - three.w;
    expect(sideAt(three, right - 5)).toBe(0);
    expect(sideAt(three, left + 5)).toBe(1);
    expect(sideAt(three, left + N.sideGlyph + 10)).toBeNull();
    expect(sideAt(three, 960)).toBeNull();
    // The click area covers the whole tab.
    const b = shapeBounds(three)!;
    expect(b.x0).toBeLessThanOrEqual(left);
    expect(b.x1).toBeGreaterThanOrEqual(right);
  });
  it("a segment just starting is too thin to aim at, and opening forgets them", () => {
    const sliver = split(8, 0);
    expect(sideAt(sliver, 960 + sliver.w - 2)).toBeNull();
    expect(split(N.sideValue, N.sideGlyph, { ox: 0.5, oy: 0.4 }).segs).toBeUndefined();
    // Open, it is the same panel as ever.
    expect(split(N.sideValue, N.sideGlyph, { ox: 1, oy: 1 })).toEqual(notch({ ox: 1, oy: 1 }));
  });
  it("swells under the pointer and bounces with its segments, finite all the way", () => {
    const rest = split(N.sideGlyph, N.sideGlyph);
    expect(split(N.sideGlyph, N.sideGlyph, { hover: 1 }).w).toBe(rest.w + N.hoverGrow);
    for (const e of [0, 0.5, 1, 1.2]) {
      for (const k of [0, 0.3, 1, 1.12]) expect(shapePath(split(N.sideValue * k, N.sideGlyph * k, { e }))).not.toMatch(/NaN|Infinity/);
    }
  });
  it("notchSegments: the first thing keeps the stretch between the segments", () => {
    expect(notchSegments(500, 100, 40, 30)).toEqual({
      primary: { x0: 430, x1: 560 },
      segs: [
        { x0: 560, x1: 600, slot: 0 },
        { x0: 400, x1: 430, slot: 1 },
      ],
    });
    expect(notchSegments(500, 100, 0, 0)).toEqual({ primary: { x0: 400, x1: 600 }, segs: [] });
    expect(notchSideWidth(N, "value")).toBeGreaterThan(notchSideWidth(N, "glyph"));
  });
});

describe("island", () => {
  const I = physics.island;
  const island = (o: Partial<DropState> & { hover?: number; side?: number; sideLeft?: number } = {}) => {
    const { hover = 0, side, sideLeft, ...rest } = o;
    return dropShape(at({ px: 960, island: { width: I.width, height: I.height, hover, side, sideLeft }, ...rest }), T, physics.notch, I);
  };
  it("rests as a pill floating below the edge, every corner a half-circle", () => {
    const s = island();
    expect(s.dy).toBe(I.gap);
    expect(s.f).toBe(0);
    expect(s.w).toBe(I.width / 2);
    expect(s.yb).toBe(I.height);
    expect(s.rbx).toBe(I.height / 2);
    expect(s.rt).toBe(I.height / 2);
    const b = shapeBounds(s)!;
    expect(b.y1).toBe(I.gap + I.height);
    expect(b.x1 - b.x0).toBe(I.width);
  });
  it("swells under the pointer and bounces in from the edge", () => {
    const woken = island({ hover: 1 });
    expect(woken.w).toBe(island().w + I.hoverGrow);
    expect(woken.yb).toBe(I.height + I.hoverDrop);
    expect(shapeBounds(island({ e: 0 }))).toBeNull();
    expect(island({ e: 1.2 }).yb).toBeGreaterThan(I.height);
  });
  it("opens into a floating panel with every corner rounded, never joining the edge", () => {
    const open = island({ ox: 1, oy: 1 });
    expect(open.dy).toBe(I.gap);
    expect(open.w).toBe(panel.width / 2);
    expect(open.yb).toBe(panel.height);
    expect(open.rt).toBe(Math.min(I.panelRadius, T.panelRadius));
    expect(open.rbx).toBe(open.rt);
    expect(open.f).toBe(0);
    // The path never draws the edge seam (a floating outline starts with a rounded top).
    expect(shapePath(open)).toMatch(/^M[\d.]+ [\d.]+A/);
  });
  const right = (s: Shape) => s.sides?.find((b) => b.slot === 0);
  const left = (s: Shape) => s.sides?.find((b) => b.slot === 1);
  it("splits: a second thing buds off the right end into a bubble beside the pill", () => {
    expect(island().sides).toBeUndefined();
    expect(island({ side: 0 }).sides).toBeUndefined();
    const out = island({ side: 1 });
    const b = right(out)!;
    expect(out.sides).toHaveLength(1);
    expect(b.r).toBe(I.sideRadius);
    // The pill moves left by half of what the bubble adds: the pair stays centred.
    const shift = (I.sideGap + 2 * I.sideRadius) / 2;
    expect(out.cx).toBeCloseTo(960 - shift, 5);
    expect(b.cx).toBeCloseTo(960 - shift + I.width / 2 + I.sideGap + I.sideRadius, 5);
    expect(b.cy).toBe(I.height / 2);
    const bounds1 = shapeBounds(out)!;
    expect((bounds1.x0 + bounds1.x1) / 2).toBeCloseTo(960, 5);
    // One outline string, two closed subpaths: the pill and the circle.
    const d = shapePath(out);
    expect(d.match(/Z/g)?.length).toBe(2);
    expect(d.match(/M/g)?.length).toBe(2);
    // The click zone reaches the bubble, and a click there is on it.
    const bounds = shapeBounds(out)!;
    expect(bounds.x1).toBeCloseTo(b.cx + b.r, 5);
    expect(bounds.y1).toBe(I.gap + I.height);
    expect(sideAt(out, b.cx)).toBe(0);
    expect(sideAt(out, out.cx)).toBeNull();
    // On the way out it is still one with the pill (its centre inside the pill's end).
    const budding = island({ side: 0.25 });
    expect(right(budding)!.r).toBeLessThan(I.sideRadius);
    expect(right(budding)!.cx).toBeLessThan(budding.cx + I.width / 2 + I.sideGap);
    // Too small to aim at while it buds.
    expect(sideAt(island({ side: 0.1 }), right(island({ side: 0.1 }))!.cx)).toBeNull();
    // A bounce past 1 carries it a little further out, no bigger.
    const bounced = island({ side: 1.15 });
    expect(right(bounced)!.r).toBe(I.sideRadius);
    expect(right(bounced)!.cx).toBeGreaterThan(b.cx);
    // Opening swallows it.
    expect(island({ side: 1, ox: 0.5, oy: 0.4 }).sides).toBeUndefined();
    expect(shapePath(island({ side: 1, ox: 0.2, oy: 0.1 })).match(/Z/g)?.length).toBe(2);
  });
  it("splits three ways: a third thing buds off the left end, and the pill stays centred", () => {
    const three = island({ side: 1, sideLeft: 1 });
    expect(three.sides).toHaveLength(2);
    const r = right(three)!;
    const l = left(three)!;
    // One bubble on each side: the pill does not move.
    expect(three.cx).toBeCloseTo(960, 5);
    expect(r.cx).toBeCloseTo(960 + I.width / 2 + I.sideGap + I.sideRadius, 5);
    expect(l.cx).toBeCloseTo(960 - I.width / 2 - I.sideGap - I.sideRadius, 5);
    expect(l.r).toBe(I.sideRadius);
    expect(l.cy).toBe(r.cy);
    // The whole is centred and the click zone takes both bubbles in.
    const b = shapeBounds(three)!;
    expect(b.x0).toBeCloseTo(l.cx - l.r, 5);
    expect(b.x1).toBeCloseTo(r.cx + r.r, 5);
    expect((b.x0 + b.x1) / 2).toBeCloseTo(960, 5);
    expect(sideAt(three, l.cx - 3)).toBe(1);
    expect(sideAt(three, r.cx + 3)).toBe(0);
    // Three closed subpaths: the pill and two circles.
    expect(shapePath(three).match(/Z/g)?.length).toBe(3);
    // Budding on the left: from inside the pill's left end, outwards.
    const budding = island({ side: 1, sideLeft: 0.25 });
    const lb = left(budding)!;
    expect(lb.cx).toBeGreaterThan(budding.cx - I.width / 2 - I.sideGap - I.sideRadius);
    expect(lb.r).toBeLessThan(I.sideRadius);
    // Halfway, the pill has moved back part of the way to the centre.
    expect(budding.cx).toBeLessThan(960);
    expect(budding.cx).toBeGreaterThan(island({ side: 1 }).cx);
    // Opening swallows both.
    expect(island({ side: 1, sideLeft: 1, ox: 0.5, oy: 0.4 }).sides).toBeUndefined();
  });
  it("keeps the pill centred between its bubbles (islandCenter)", () => {
    const half = (I.sideGap + 2 * I.sideRadius) / 2;
    expect(islandCenter(500, 0, 0, I)).toBe(500);
    expect(islandCenter(500, 1, 0, I)).toBeCloseTo(500 - half, 5);
    expect(islandCenter(500, 0, 1, I)).toBeCloseTo(500 + half, 5);
    expect(islandCenter(500, 1, 1, I)).toBeCloseTo(500, 5);
    // A bounce past 1 does not push the pill further.
    expect(islandCenter(500, 1.2, 0, I)).toBeCloseTo(500 - half, 5);
  });
  it("rests wider for a label or a line of text", () => {
    expect(pillWidth(I, "rest")).toBe(I.width);
    expect(pillWidth(I, "activity")).toBe(I.activityWidth);
    expect(pillWidth(I, "label")).toBe(I.labelWidth);
    expect(pillWidth(I, "lyric")).toBe(I.lyricWidth);
    for (const t of [I, physics.notch]) {
      expect(t.width).toBeLessThan(t.activityWidth);
      expect(t.activityWidth).toBeLessThan(t.labelWidth);
      expect(t.labelWidth).toBeLessThan(t.lyricWidth);
    }
    // Three at once with a label in the pill still fits a small laptop's top edge.
    expect(I.labelWidth + 2 * (I.sideGap + 2 * I.sideRadius)).toBeLessThan(400);
  });
  it("draws finite outlines all the way", () => {
    for (const o of [0, 0.3, 0.7, 1, 1.05]) {
      for (const hover of [-0.2, 0, 1, 1.2]) {
        for (const e of [0, 0.5, 1, 1.2]) {
          for (const side of [undefined, 0.3, 1, 1.2]) {
            expect(shapePath(island({ ox: o, oy: o * 0.8, hover, e, side, sideLeft: side }))).not.toMatch(/NaN|Infinity/);
          }
        }
      }
    }
  });
});
