// Pure geometry of the drop and its panel. Window-logical pixels; the top edge
// of the screen is y = 0 and the window spans the monitor's full width.
//
// The drop is ONE closed outline (ADR 0004), so it can lean, stretch and open
// without ever tearing apart:
//
//      ear ╮   ╭ ear        ← the liquid clings to the edge (concave fillets)
//          │   │            ← the sides, straight into the corners
//          (   )
//          ╲___╱            ← bottom: two elliptical corners — the bead, or
//                             the panel's rounded corners with a flat bottom
//
// Floating below the edge (Settings › Drop › gap) the top is rounded too
// (`rt`): a pebble, or the island's pill, or a floating card. The same outline
// with other numbers is the open panel.

export interface Point {
  x: number;
  y: number;
}

export interface Size {
  width: number;
  height: number;
}

export const clamp = (v: number, lo: number, hi: number) => (hi < lo ? (lo + hi) / 2 : Math.min(hi, Math.max(lo, v)));
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const smooth = (t: number) => {
  const x = clamp(t, 0, 1);
  return x * x * (3 - 2 * x);
};

/** Where the drop hangs for a pointer at `x`: under it, never closer to a side than `margin`. */
export function followX(x: number, width: number, margin: number): number {
  return clamp(x, margin, width - margin);
}

/** Horizontal centre of the open panel: under the click, never off the monitor. */
export function panelCenterX(x: number, panelWidth: number, width: number, margin = 10): number {
  return clamp(x, margin + panelWidth / 2, width - margin - panelWidth / 2);
}

/** Below this emergence the drop is still rising out of the edge; above it, it stretches. */
export const RISE = 0.4;

/**
 * How the drop answers a pointer coming up from below (ADR 0011): it falls
 * towards it — longest a little above the middle of the zone, its bulb
 * reaching for the pointer — and, as the pointer goes on up to the edge, it
 * draws back up into a small bead that still marks where to click.
 */
export const FALL = {
  /** At the edge: a bead just out of it. */
  top: 0.52,
  /** Fully fallen (a little past hanging: the neck stretches). */
  peak: 1.12,
  /** At the bottom of the zone, where it starts to fall. */
  bottom: 0.62,
  /** Where in the zone it hangs longest (0 = edge, 1 = bottom). */
  peakAt: 0.5,
};

/**
 * How far out of the edge the drop is (0 = inside the edge, RISE = just out,
 * 1 = hanging) for a pointer `depth` pixels below the top edge, within a zone
 * `zone` deep: see FALL. Continuous, so the drop never jumps.
 */
export function emergence(depth: number, zone: number): number {
  if (!(depth >= 0) || depth > zone) return 0;
  const p = zone * FALL.peakAt;
  if (depth <= p) return lerp(FALL.top, FALL.peak, smooth(depth / p));
  return lerp(FALL.peak, FALL.bottom, smooth((depth - p) / (zone - p)));
}

/**
 * The liquid filter (Bubble.tsx `#goo`) is on only below this emergence: while
 * the drop is still coming out of the edge or going back in. Below the bead's
 * rest at the edge (`FALL.top`), so a drop resting there never sits on the
 * switch and flickers.
 */
export const GOO_UNTIL = RISE + 0.08;
/** Blur of the liquid filter (`stdDeviation` in Bubble.tsx), px. */
export const GOO_BLUR = 3;

/**
 * How far (px) the film inside the edge has drawn back up for emergence `e`:
 * 0 while the drop comes out (it is one with the edge, joined by a neck), then
 * smoothly up and away as it finishes, so the neck thins and pinches off over
 * a few frames — and by `GOO_UNTIL`, where the filter switches off, the film is
 * more than three blurs above the edge and no longer reaches the drop: the
 * switch changes nothing on screen.
 */
export function filmRetreat(e: number): number {
  const from = RISE - 0.15;
  return 3.5 * GOO_BLUR * smooth((e - from) / (GOO_UNTIL - from));
}

export interface DropTokens {
  /** Half-width of the neck (Rust's mirrors on other screens; the bead itself has none). */
  neck: number;
  /** Radius of the meniscus where the bead meets the edge. */
  ear: number;
  /** How far below the meniscus the bead's bottom hangs once out, in radii (1 = a half-circle). */
  reach: number;
  /** Furthest the body can trail the point it hangs from, in radii. */
  maxLean: number;
  panelRadius: number;
  panelEar: number;
}

export interface DropState {
  /** Emergence (may overshoot 1 while it bounces). */
  e: number;
  /** Rate of change of `e` (1/s): stretches the bulb as it drops, squashes it as it pulls back. */
  ev: number;
  /** Bulb radius. */
  r: number;
  /** Neck (follows the pointer) and bulb (trails it) centres. */
  nx: number;
  bx: number;
  /** Opening progress, horizontal and vertical (they move on different springs). */
  ox: number;
  oy: number;
  /** Open panel's centre and size. */
  px: number;
  panel: Size;
  /**
   * How far the drop has let go of the edge (0 = clinging to it with a neck
   * and ears, 1 = floating below it as a drop of its own, point up). Rises
   * with the gap as the drop comes out.
   */
  float?: number;
  /** Notch mode: the closed shape is a notch at `px` instead of a drop. */
  notch?: NotchState;
  /** Island mode: the closed shape is a pill floating below the edge at `px`. */
  island?: IslandState;
}

/** The outline's parameters. */
export interface Shape {
  /** Neck: centre and half-width where it leaves the ears. */
  ax: number;
  a: number;
  /** Ear radius. */
  f: number;
  /** Body: centre, half-width, bottom, bottom corner radii. */
  cx: number;
  w: number;
  yb: number;
  rbx: number;
  rby: number;
  /** Vertical shift: negative while the drop is still (partly) inside the edge. */
  dy: number;
  /**
   * Floating below the edge (the gap): no ears, and the top corners rounded
   * with this radius instead — a drop of its own, not one clinging to the edge.
   */
  rt?: number;
  /**
   * The rounded top corners' vertical radius (`rt` when absent, never more):
   * a floating drop squashed by its motion is flatter on top as well as
   * below — an ellipse, not a dome with a flattened bottom.
   */
  rty?: number;
  /**
   * Blobs beside the main outline (the split island): circles, each centre's
   * x absolute and its y measured from `dy`, as `yb` is. `slot` 0 is the
   * second thing going on (on the right), 1 the third (on the left).
   */
  sides?: SideBlob[];
  /**
   * The closed notch's segments (Notch mode, several things at once): the
   * stretches of the one black tab that belong to the second thing (slot 0,
   * on the right) and the third (slot 1, on the left), absolute x. Not drawn
   * (the tab is one outline); a click in one opens that thing (`sideAt`).
   */
  segs?: Segment[];
}

/** A stretch of the closed notch given to one more thing going on. */
export interface Segment {
  x0: number;
  x1: number;
  slot: SideSlot;
}

/** How wide the closed notch or island rests: empty, with an activity's
 *  glyph and value, with a label between them (a call's app, a meeting's
 *  title), or with the line being sung. */
export type PillWidth = "rest" | "activity" | "label" | "lyric";

export function pillWidth(t: { width: number; activityWidth: number; labelWidth: number; lyricWidth: number }, w: PillWidth): number {
  return w === "lyric" ? t.lyricWidth : w === "label" ? t.labelWidth : w === "activity" ? t.activityWidth : t.width;
}

/** One bubble beside the island's pill. */
export interface SideBlob {
  cx: number;
  cy: number;
  r: number;
  slot: SideSlot;
}

/** 0: the bubble or notch segment on the right (the second thing going on); 1: the one on the left (the third). */
export type SideSlot = 0 | 1;

/** The resting notch (Notch mode): its size, and how far the pointer has woken it. */
export interface NotchState {
  width: number;
  height: number;
  /** 0 at rest, 1 under the pointer (springs past it). */
  hover: number;
  /**
   * More things going on (Settings › Drop › at once): px the tab grows by
   * on the right (the second thing) and on the left (the third). A notch is
   * glued to the edge, so they are not bubbles but stretches of the same
   * black tab beside the first thing — the whole stays centred on `px`.
   */
  right?: number;
  left?: number;
}

export interface NotchTokens {
  radius: number;
  ear: number;
  /** Extra half-width and height under the pointer. */
  hoverGrow: number;
  hoverDrop: number;
  /** How wide a segment is (the second and third things): a glyph alone, or a glyph and a short value. */
  sideGlyph: number;
  sideValue: number;
}

/** What a notch segment carries: the drawing alone, or the drawing and a short value ("03:12"). */
export type NotchSide = "glyph" | "value";

export function notchSideWidth(t: NotchTokens, side: NotchSide): number {
  return side === "value" ? t.sideValue : t.sideGlyph;
}

/**
 * The notch's stretches for a tab centred on `px`, `hw` half-wide in all,
 * that gives `right` px on its right and `left` px on its left to more
 * things: where the first thing sits (between them) and each segment (absent
 * below a sliver).
 */
export function notchSegments(px: number, hw: number, right: number, left: number): { primary: { x0: number; x1: number }; segs: Segment[] } {
  const r = Math.max(0, right);
  const l = Math.max(0, left);
  const x0 = px - hw;
  const x1 = px + hw;
  const segs: Segment[] = [];
  if (r > 0.5) segs.push({ x0: x1 - r, x1, slot: 0 });
  if (l > 0.5) segs.push({ x0, x1: x0 + l, slot: 1 });
  return { primary: { x0: x0 + l, x1: x1 - r }, segs };
}

/** The resting island (Island mode): a pill, its size and how far the pointer has woken it. */
export interface IslandState {
  width: number;
  height: number;
  /** 0 at rest, 1 under the pointer (springs past it). */
  hover: number;
  /**
   * A second thing going on: a bubble that buds off the pill's right end and
   * floats beside it. 0 none, 1 out (springs past it); on the way it is one
   * with the pill, then pinches off (the liquid filter does the joining).
   */
  side?: number;
  /**
   * A third thing going on (Settings › Drop › at once: 3): a bubble the same
   * way off the pill's left end, so the three stay centred on the pill.
   */
  sideLeft?: number;
}

export interface IslandTokens {
  /** Logical px between the top edge and the pill. */
  gap: number;
  hoverGrow: number;
  hoverDrop: number;
  /** Corner radius of the open panel (all four corners). */
  panelRadius: number;
  /** The side bubble: its radius, and the water between it and the pill. */
  sideRadius: number;
  sideGap: number;
}

/**
 * The closed drop: a bead of liquid under the pointer, its body trailing it.
 * Not a picture of a drop — the shape is plain and matte; what says "liquid"
 * is how it moves (the springs, the stretch, the pinch-off through the
 * filter in bubble.css `.goo`).
 *
 * Clinging to the edge (`float` 0): a round-bottomed bead as wide at the edge
 * as in the body, with a small meniscus where it meets it. Floating (`float`
 * 1, the gap): a pebble, round all over. In between, one blends into the other.
 */
function closedDrop(s: DropState, t: DropTokens): Shape {
  const e = Math.max(0, s.e);
  const rise = smooth(e / RISE);
  // Unclamped above: an overshooting `e` stretches the bead a little further.
  const grow = Math.max(0, (e - RISE) / (1 - RISE));
  const g = Math.min(1, grow);
  const fl = clamp(s.float ?? 0, 0, 1);

  // The body trails the point it hangs from, softly limited so it never swings off.
  const maxLean = Math.max(1, t.maxLean * s.r);
  const lean = maxLean * Math.tanh((s.bx - s.nx) / maxLean);
  const pull = Math.abs(lean) / maxLean;
  // Stretches while coming out, squashes while pulling back (volume roughly kept).
  const jelly = clamp(s.ev * 0.05, -0.12, 0.16);

  const size = s.r * lerp(0.82, 1, g);
  const rx = size * (1 - jelly * 0.5 - pull * 0.06);
  const ry = size * (1 + jelly * 0.9 + pull * 0.05);
  // Clinging to the edge: a round-bottomed bead as wide at the edge as in the
  // body (no neck), with a small meniscus where it meets it; it hangs a touch
  // lower as it comes out, and leans with the pointer.
  const fHang = t.ear * lerp(0.5, 1, g);
  const aHang = rx * (1 - pull * 0.08);
  const yHang = fHang + ry * lerp(1, t.reach, grow) + pull * s.r * 0.3;
  // Floating below the edge (the gap): a pebble — round, squashed only by its own motion.
  const yFloat = 2 * ry * (1 + 0.08 * Math.max(0, grow - 1)) + pull * s.r * 0.2;

  const yb = lerp(yHang, yFloat, fl);
  const shape: Shape = {
    // Hanging, the top stays where it clings while the body trails (a shear);
    // floating, the whole pebble moves as one.
    ax: s.nx + lean * fl,
    a: lerp(aHang, rx, fl),
    f: fHang * (1 - fl),
    cx: s.nx + lean,
    w: rx,
    yb,
    rbx: rx,
    rby: ry,
    dy: -(1 - rise) * (yb + 3),
  };
  // The top rounds off as the bead lets go of the edge: a full half-circle once
  // it floats (half an ellipse while squashed, so it squashes top and bottom alike).
  if (fl > 0.001) {
    shape.rt = rx * fl;
    shape.rty = Math.min(rx, ry) * fl;
  }
  return shape;
}

/**
 * The closed notch: a short black tab hanging from the edge at `px`. It comes
 * out of the edge with `e` — an overshooting `e` stretches it down and narrows
 * it a touch, so it lands with a little bounce — and swells under the pointer.
 */
function closedNotch(s: DropState, n: NotchState, t: NotchTokens): Shape {
  const e = Math.max(0, s.e);
  const over = clamp(e - 1, -0.3, 0.3);
  const hover = Math.max(-0.2, n.hover);
  const squeeze = 1 - over * 0.12;
  // More things at once: the tab grows by each segment, centred on `px`.
  const right = Math.max(0, n.right ?? 0) * squeeze;
  const left = Math.max(0, n.left ?? 0) * squeeze;
  const hw = (n.width / 2 + hover * t.hoverGrow) * squeeze + (right + left) / 2;
  const h = (n.height + hover * t.hoverDrop) * (1 + Math.max(0, over) * 0.5);
  const r = clamp(t.radius + hover * 1.5, 0, Math.min(hw, h - 1));
  const shape: Shape = {
    ax: s.px,
    a: hw,
    f: t.ear,
    cx: s.px,
    w: hw,
    yb: h,
    rbx: r,
    rby: r,
    dy: -(1 - smooth(e)) * (h + 3),
  };
  const { segs } = notchSegments(s.px, hw, right, left);
  if (segs.length) shape.segs = segs;
  return shape;
}

/**
 * The closed island: a pill floating `gap` below the edge at `px`, every
 * corner a half-circle. It drops in from the edge with `e` (an overshoot
 * stretches it a touch, so it lands with a bounce) and swells under the
 * pointer. `dy` is measured from the top edge: the pill's own top is at `gap`
 * once it has arrived.
 */
function closedIsland(s: DropState, i: IslandState, t: IslandTokens): Shape {
  const e = Math.max(0, s.e);
  const over = clamp(e - 1, -0.3, 0.3);
  const hover = Math.max(-0.2, i.hover);
  const hw = (i.width / 2 + hover * t.hoverGrow) * (1 - over * 0.08);
  const h = (i.height + hover * t.hoverDrop) * (1 + Math.max(0, over) * 0.35);
  const r = Math.min(hw, h / 2);
  // Split, the pill makes room: it moves away from each bubble by half of
  // what that bubble adds, so the whole stays centred on `px` (a bubble on
  // each side: the pill stays where it is).
  const cx = islandCenter(s.px, i.side ?? 0, i.sideLeft ?? 0, t);
  const shape: Shape = {
    ax: cx,
    a: hw,
    f: 0,
    cx,
    w: hw,
    yb: h,
    rbx: r,
    rby: r,
    // Arrives from inside the edge, to rest `gap` below it.
    dy: t.gap - (1 - smooth(e)) * (h + t.gap + 3),
    rt: r,
  };
  const sides = [sideBubble(cx + hw, h / 2, i.side ?? 0, t, 0), sideBubble(cx - hw, h / 2, i.sideLeft ?? 0, t, 1)].filter((b): b is SideBlob => !!b);
  if (sides.length) shape.sides = sides;
  return shape;
}

/**
 * The pill's centre with its bubbles out by `right` and `left` (0–1): moved
 * away from each by half of what it adds, so the whole stays centred on `px`.
 */
export function islandCenter(px: number, right: number, left: number, t: IslandTokens): number {
  const half = (t.sideGap + 2 * t.sideRadius) / 2;
  return px - half * (smooth(clamp(right, 0, 1)) - smooth(clamp(left, 0, 1)));
}

/**
 * A side bubble at `out` (0–1, may overshoot): it swells inside the pill's
 * end (`end`: its right end for slot 0, its left end for slot 1) and moves
 * out to float `sideGap` beyond it — joined to the pill on the way (the
 * liquid filter merges them while they touch), on its own once there.
 * Nothing below a sliver.
 */
function sideBubble(end: number, cy: number, out: number, t: IslandTokens, slot: SideSlot): SideBlob | undefined {
  if (out <= 0.01) return undefined;
  const dir = slot === 0 ? 1 : -1;
  const o = clamp(out, 0, 1.25);
  const r = t.sideRadius * clamp(o * 1.5, 0, 1);
  // Starts well inside the pill, so it grows out of it rather than beside it.
  const cx = end + dir * (lerp(-r * 0.8, t.sideGap + r, smooth(Math.min(1, o))) + Math.max(0, o - 1) * t.sideRadius);
  return { cx, cy, r, slot };
}

/**
 * The outline for a moment of the animation: the closed drop (or notch, or
 * island), opened towards the panel by `ox` (horizontal measures) and `oy`
 * (vertical).
 */
export function dropShape(s: DropState, t: DropTokens, nt?: NotchTokens, it?: IslandTokens): Shape {
  if (s.island && it) return islandShape(s, s.island, it, t);
  const c = s.notch && nt ? closedNotch(s, s.notch, nt) : closedDrop(s, t);
  const ox = clamp(s.ox, 0, 1.08);
  const oy = clamp(s.oy, 0, 1.08);
  const hw = s.panel.width / 2;
  const pr = t.panelRadius;
  const shape: Shape = {
    ax: lerp(c.ax, s.px, ox),
    a: lerp(c.a, hw, ox),
    f: lerp(c.f, t.panelEar, oy),
    cx: lerp(c.cx, s.px, ox),
    w: lerp(c.w, hw, ox),
    yb: lerp(c.yb, s.panel.height, oy),
    rbx: lerp(c.rbx, pr, ox),
    rby: lerp(c.rby, pr, oy),
    // Opening pins it to the edge, even from hidden (an alert).
    dy: c.dy * (1 - clamp(oy, 0, 1)) + 0, // + 0: never -0
  };
  if (c.rt !== undefined) shape.rt = c.rt;
  if (c.rty !== undefined) shape.rty = c.rty;
  // The notch's segments only while what they show is still there (it fades
  // out by a third of the way open).
  if (c.segs && Math.max(ox, oy) < 1 / 3) shape.segs = c.segs;
  return shape;
}

/**
 * The island, closed or opening: the pill grows into a floating panel with
 * every corner rounded — it never joins the edge, so `dy` keeps the gap and
 * the top radius follows the corners.
 */
function islandShape(s: DropState, i: IslandState, it: IslandTokens, t: DropTokens): Shape {
  const c = closedIsland(s, i, it);
  const ox = clamp(s.ox, 0, 1.08);
  const oy = clamp(s.oy, 0, 1.08);
  const hw = s.panel.width / 2;
  const pr = Math.min(it.panelRadius, t.panelRadius);
  const w = lerp(c.w, hw, ox);
  const yb = lerp(c.yb, s.panel.height, oy);
  const r = Math.min(lerp(c.rbx, pr, Math.max(ox, oy)), w, yb / 2);
  const shape: Shape = {
    ax: lerp(c.ax, s.px, ox),
    a: w,
    f: 0,
    cx: lerp(c.cx, s.px, ox),
    w,
    yb,
    rbx: r,
    rby: r,
    // Opening from inside the edge (an alert while hidden): it comes down to its gap.
    dy: lerp(c.dy, it.gap, clamp(oy, 0, 1)),
    rt: r,
  };
  // The side bubbles are swallowed by the growing panel.
  const open = clamp(Math.max(ox, oy) * 3, 0, 1);
  if (c.sides && open < 1) shape.sides = c.sides.map((b) => ({ ...b, r: b.r * (1 - open) }));
  return shape;
}

const K = 0.5523; // cubic Bézier approximation of a quarter circle
const n = (v: number) => (Math.round(v * 100) / 100).toString();

/**
 * Where the tangent from point (px, py) touches the ellipse centred at (cx, cy)
 * with radii (rx, ry): the parameter t of the point (cx + rx·cos t, cy + ry·sin t).
 * `side` −1 takes the tangent on the left, +1 on the right. A point inside the
 * ellipse has no tangent: the side then meets it at its widest point.
 */
export function tangentAt(px: number, py: number, cx: number, cy: number, rx: number, ry: number, side: -1 | 1): number {
  if (!(rx > 0 && ry > 0)) return side < 0 ? Math.PI : 0;
  const ux = (px - cx) / rx;
  const uy = (py - cy) / ry;
  const d = Math.hypot(ux, uy);
  if (d <= 1.0001) return side < 0 ? Math.PI : 0;
  const phi = Math.atan2(uy, ux);
  const alpha = Math.acos(1 / d);
  return side < 0 ? phi - alpha : phi + alpha;
}

const TAU = Math.PI * 2;
const wrap = (t: number, from: number) => from + ((((t - from) % TAU) + TAU) % TAU);

/** The outline as SVG path data, shifted by `-offsetX` (for clipping content placed at `offsetX`). */
export function shapePath(s: Shape, offsetX = 0): string {
  const x = (v: number) => n(v - offsetX);
  const top = s.dy;
  const a = Math.max(0, s.a);
  const rt = clamp(s.rt ?? 0, 0, a);
  const rty = clamp(s.rty ?? rt, 0, rt);
  const f = rt > 0 ? 0 : Math.max(0, s.f);
  const w = Math.max(0, s.w);
  const rbx = clamp(s.rbx, 0, w);
  const neckY = top + f + rty;
  const bottom = top + Math.max(s.yb, f + rty + 0.5);
  const rby = clamp(s.rby, 0, bottom - neckY);
  const cyc = bottom - rby; // corner centres' y
  const lc = s.cx - w + rbx; // left corner centre x
  const rc = s.cx + w - rbx; // right corner centre x
  const L = s.ax - a;
  const R = s.ax + a;

  // The sides leave the neck downwards and run straight into the corners, tangent to them.
  const tl = tangentAt(L, neckY, lc, cyc, rbx, rby, -1);
  const tr = tangentAt(R, neckY, rc, cyc, rbx, rby, 1);
  const jlx = lc + rbx * Math.cos(tl);
  const jly = cyc + rby * Math.sin(tl);
  const jrx = rc + rbx * Math.cos(tr);
  const jry = cyc + rby * Math.sin(tr);

  // Each side leaves the neck halfway between straight down and its course, so
  // the ear, the neck and the side flow into each other without a corner, and
  // arrives tangent to the corner below.
  const side = (x0: number, y0: number, x1: number, y1: number) => {
    const len = Math.hypot(x1 - x0, y1 - y0) || 1;
    const ux = (x1 - x0) / len;
    const uy = (y1 - y0) / len;
    const hx = ux * 0.5;
    const hy = 0.5 + uy * 0.5;
    const hl = Math.hypot(hx, hy) || 1;
    return { ux, uy, dx: hx / hl, dy: hy / hl, c1: Math.min(len * 0.35, f * 1.5 + 2), c2: len * 0.3 };
  };
  const sl = side(L, neckY, jlx, jly);
  const sr = side(R, neckY, jrx, jry);

  // Corner arcs, counter-clockwise on screen (t decreasing): left join → bottom, bottom → right join.
  const spanL = wrap(tl, Math.PI / 2) - Math.PI / 2;
  const spanR = Math.PI / 2 - wrap(tr, Math.PI / 2 - TAU);
  const arc = (span: number, ex: number, ey: number) =>
    rbx > 0 && rby > 0 ? `A${n(rbx)} ${n(rby)} 0 ${span > Math.PI ? 1 : 0} 0 ${x(ex)} ${n(ey)}` : `L${x(ex)} ${n(ey)}`;

  const sides = [
    `C${x(L + sl.dx * sl.c1)} ${n(neckY + sl.dy * sl.c1)} ${x(jlx - sl.ux * sl.c2)} ${n(jly - sl.uy * sl.c2)} ${x(jlx)} ${n(jly)}`,
    arc(spanL, lc, bottom),
    `L${x(rc)} ${n(bottom)}`,
    arc(spanR, jrx, jry),
    `C${x(jrx - sr.ux * sr.c2)} ${n(jry - sr.uy * sr.c2)} ${x(R + sr.dx * sr.c1)} ${n(neckY + sr.dy * sr.c1)} ${x(R)} ${n(neckY)}`,
  ];
  // The side bubbles (the split island): one more subpath each, a circle.
  const bubble = (s.sides ?? [])
    .filter((b) => b.r > 0.3)
    .map((b) => `M${x(b.cx + b.r)} ${n(top + b.cy)}A${n(b.r)} ${n(b.r)} 0 1 0 ${x(b.cx - b.r)} ${n(top + b.cy)}A${n(b.r)} ${n(b.r)} 0 1 0 ${x(b.cx + b.r)} ${n(top + b.cy)}Z`)
    .join("");
  // Floating (the gap): rounded top corners, then the same sides and bottom.
  if (rt > 0) {
    return [
      `M${x(L + rt)} ${n(top)}`,
      `A${n(rt)} ${n(rty)} 0 0 0 ${x(L)} ${n(neckY)}`,
      ...sides,
      `A${n(rt)} ${n(rty)} 0 0 0 ${x(R - rt)} ${n(top)}Z`,
      bubble,
    ].join("");
  }
  // Joined to the edge, the outline starts a little above it so no seam shows.
  const lip = top > 0.5 ? 0 : 3;
  return [
    `M${x(L - f)} ${n(top - lip)}`,
    `L${x(L - f)} ${n(top)}`,
    `C${x(L - f + K * f)} ${n(top)} ${x(L - sl.dx * K * f)} ${n(neckY - sl.dy * K * f)} ${x(L)} ${n(neckY)}`,
    ...sides,
    `C${x(R - sr.dx * K * f)} ${n(neckY - sr.dy * K * f)} ${x(R + f - K * f)} ${n(top)} ${x(R + f)} ${n(top)}`,
    `L${x(R + f)} ${n(top - lip)}Z`,
    bubble,
  ].join("");
}

/** What can be clicked: from the top edge to the bottom of the outline. Null while nothing shows. */
export function shapeBounds(s: Shape): { x0: number; y0: number; x1: number; y1: number } | null {
  const bottom = s.dy + s.yb;
  if (bottom <= 1) return null;
  // No ears when the top is rounded (floating below the edge), as `shapePath` draws it.
  const f = (s.rt ?? 0) > 0 ? 0 : Math.max(0, s.f);
  const sides = (s.sides ?? []).filter((b) => b.r > 0.3);
  return {
    x0: Math.min(s.ax - s.a - f, s.cx - s.w, ...sides.map((b) => b.cx - b.r)),
    y0: 0,
    x1: Math.max(s.ax + s.a + f, s.cx + s.w, ...sides.map((b) => b.cx + b.r)),
    y1: Math.max(bottom, ...sides.map((b) => s.dy + b.cy + b.r)),
  };
}

/** Which side bubble (the island) or segment (the notch), if any, a click at
 *  `x` lands on: big enough to aim at; a bubble with a few px of slack, a
 *  segment exactly (it touches the first thing's stretch). */
export function sideAt(s: Shape, x: number): SideSlot | null {
  const hit = (s.sides ?? []).find((b) => b.r > 6 && Math.abs(x - b.cx) <= b.r + 4);
  if (hit) return hit.slot;
  const seg = (s.segs ?? []).find((g) => g.x1 - g.x0 > 12 && x >= g.x0 && x <= g.x1);
  return seg ? seg.slot : null;
}
