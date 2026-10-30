// Pure geometry of the drop and its panel. Window-logical pixels; the top edge
// of the screen is y = 0 and the window spans the monitor's full width.
//
// The drop is ONE closed outline (ADR 0004), so it can lean, stretch and open
// without ever tearing apart:
//
//      ear ╮   ╭ ear        ← the liquid clings to the edge (concave fillets)
//           │ │             ← neck
//          ╱   ╲            ← sides: concave at the neck, convex at the bulb
//         (  ·  )             (`bulge`), tangent to the bulb
//          ╲___╱            ← bottom: two elliptical corners — the bulb, or
//                             the panel's rounded corners with a flat bottom
//
// Floating below the edge (Settings › Drop › gap) the closed drop is the drop
// everyone knows — a point on top, a round belly below (💧): `rt` is a tiny
// top radius and `bulge` bows the sides out. The same outline with other
// numbers is the open panel: a notch with ears (or a floating card).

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

export interface DropTokens {
  /** Half-width of the neck when hanging. */
  neck: number;
  /** Radius of the meniscus where the drop meets the edge. */
  ear: number;
  /** Distance from the neck to the bulb's centre when hanging, in bulb radii. */
  reach: number;
  /** Floating: distance from the point to the belly's centre, in bulb radii. */
  tipReach: number;
  /** Furthest the bulb can trail the neck, in bulb radii. */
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
   * How the sides leave the neck: −1 straight down (a waist, as a hanging
   * drop's neck), 0 halfway to their course, +1 outwards (bowed sides that
   * close into a point on top: the drop icon). Default 0.
   */
  bulge?: number;
  /**
   * A second blob beside the main outline (the split island): a circle, its
   * centre's x absolute and its centre's y measured from `dy`, as `yb` is.
   */
  side?: { cx: number; cy: number; r: number };
}

/** The resting notch (Notch mode): its size, and how far the pointer has woken it. */
export interface NotchState {
  width: number;
  height: number;
  /** 0 at rest, 1 under the pointer (springs past it). */
  hover: number;
}

export interface NotchTokens {
  radius: number;
  ear: number;
  /** Extra half-width and height under the pointer. */
  hoverGrow: number;
  hoverDrop: number;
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
 * The closed drop: neck (or point) under the pointer, bulb trailing it.
 *
 * Clinging to the edge (`float` 0): a meniscus (ears), a thin neck with a
 * waist, and a round bulb `reach` radii below — a drop hanging from a ceiling.
 * Floating (`float` 1, the gap): the drop icon, a point on top and a belly
 * below, the sides bowed. In between, one blends into the other while the
 * liquid filter (bubble.css `.goo`) makes the pinch-off look like water.
 */
function closedDrop(s: DropState, t: DropTokens): Shape {
  const e = Math.max(0, s.e);
  const rise = smooth(e / RISE);
  // Unclamped above: an overshooting `e` stretches the neck a little further.
  const grow = Math.max(0, (e - RISE) / (1 - RISE));
  const g = Math.min(1, grow);
  const fl = clamp(s.float ?? 0, 0, 1);

  // The bulb trails the neck, softly limited so it never swings off.
  const maxLean = Math.max(1, t.maxLean * s.r);
  const lean = maxLean * Math.tanh((s.bx - s.nx) / maxLean);
  const pull = Math.abs(lean) / maxLean;
  // Stretches while falling out, squashes while pulling back (volume roughly kept).
  const jelly = clamp(s.ev * 0.05, -0.12, 0.16);

  const size = s.r * lerp(0.82, 1, g);
  const rx = size * (1 - jelly * 0.55 - pull * 0.07);
  const ry = size * lerp(0.96, 1.02, fl) * (1 + jelly + pull * 0.05);
  // Hanging: ears and a neck that thins quickly as the drop forms.
  const fHang = t.ear * lerp(0.6, 1, g);
  const aHang = lerp(rx * 0.8, t.neck, smooth(Math.min(1, g * 1.5))) * (1 - pull * 0.15);
  const cyHang = fHang + ry * lerp(1.05, t.reach, grow) + pull * s.r * 0.4;
  // Floating: a point on top, the belly `tipReach` radii below it.
  const tip = 1.1;
  const cyFloat = tip + ry * lerp(1.35, t.tipReach, grow) + pull * s.r * 0.3;

  const cy = lerp(cyHang, cyFloat, fl);
  const dropBottom = cy + ry;
  return {
    ax: s.nx,
    a: lerp(aHang, tip, fl),
    f: fHang * (1 - fl),
    cx: s.nx + lean,
    w: rx,
    yb: dropBottom,
    rbx: rx,
    rby: ry,
    dy: -(1 - rise) * (dropBottom + 3),
    rt: fl > 0.001 ? tip * fl : undefined,
    bulge: lerp(-0.45 * smooth(g), 0.9, fl),
  };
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
  const hw = (n.width / 2 + hover * t.hoverGrow) * (1 - over * 0.12);
  const h = (n.height + hover * t.hoverDrop) * (1 + Math.max(0, over) * 0.5);
  const r = clamp(t.radius + hover * 1.5, 0, Math.min(hw, h - 1));
  return {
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
  // Split, the pill makes room: it moves left by half of what the bubble
  // adds, so the two together stay centred on `px`.
  const out = clamp(i.side ?? 0, 0, 1);
  const cx = s.px - ((t.sideGap + 2 * t.sideRadius) / 2) * smooth(out);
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
  const side = sideBubble(cx + hw, h / 2, i.side ?? 0, t);
  if (side) shape.side = side;
  return shape;
}

/**
 * The side bubble at `out` (0–1, may overshoot): it swells inside the pill's
 * right end and moves out to float `sideGap` beyond it — joined to the pill
 * on the way (the liquid filter merges them while they touch), on its own
 * once there. Nothing below a sliver.
 */
function sideBubble(pillRight: number, cy: number, out: number, t: IslandTokens): Shape["side"] | undefined {
  if (out <= 0.01) return undefined;
  const o = clamp(out, 0, 1.25);
  const r = t.sideRadius * clamp(o * 1.5, 0, 1);
  // Starts well inside the pill, so it grows out of it rather than beside it.
  const cx = pillRight + lerp(-r * 0.8, t.sideGap + r, smooth(Math.min(1, o))) + Math.max(0, o - 1) * t.sideRadius;
  return { cx, cy, r };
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
  // The drop's own touches fade as it becomes the panel.
  if (c.rt !== undefined) shape.rt = c.rt;
  const bulge = (c.bulge ?? 0) * (1 - clamp(Math.max(ox, oy), 0, 1));
  if (bulge) shape.bulge = bulge;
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
  // The side bubble is swallowed by the growing panel.
  const open = clamp(Math.max(ox, oy) * 3, 0, 1);
  if (c.side && open < 1) shape.side = { ...c.side, r: c.side.r * (1 - open) };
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
  const f = rt > 0 ? 0 : Math.max(0, s.f);
  const w = Math.max(0, s.w);
  const rbx = clamp(s.rbx, 0, w);
  const neckY = top + f + rt;
  const bottom = top + Math.max(s.yb, f + rt + 0.5);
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
  // the ear, the neck and the side flow into each other without a corner —
  // or straight down (a waist: `bulge` < 0), or outwards (bowed sides that
  // close into a point: `bulge` > 0). It always arrives tangent to the bulb.
  const bulge = clamp(s.bulge ?? 0, -1, 1);
  const side = (x0: number, y0: number, x1: number, y1: number, out: -1 | 1) => {
    const len = Math.hypot(x1 - x0, y1 - y0) || 1;
    const ux = (x1 - x0) / len;
    const uy = (y1 - y0) / len;
    const hx = ux * 0.5;
    const hy = 0.5 + uy * 0.5;
    const hl = Math.hypot(hx, hy) || 1;
    let dx = hx / hl;
    let dy = hy / hl;
    let c1 = Math.min(len * 0.35, f * 1.5 + 2);
    let c2 = len * 0.3;
    if (bulge > 0) {
      // Leaves the point at about 55° from vertical — outside the straight
      // tangent to the bulb (≈ 40°) — and bows round to it: a taper, not a cone.
      dx = lerp(dx, out * 0.82, bulge);
      dy = lerp(dy, 0.57, bulge);
      c1 = lerp(c1, len * 0.5, bulge);
      c2 = lerp(c2, len * 0.3, bulge);
    } else if (bulge < 0) {
      // Straight down for a while: the neck keeps thin before the bulb.
      dx = lerp(dx, 0, -bulge);
      dy = lerp(dy, 1, -bulge);
      c1 = lerp(c1, len * 0.42, -bulge);
    }
    const dl = Math.hypot(dx, dy) || 1;
    return { ux, uy, dx: dx / dl, dy: dy / dl, c1, c2 };
  };
  const sl = side(L, neckY, jlx, jly, -1);
  const sr = side(R, neckY, jrx, jry, 1);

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
  // The side bubble (the split island): a second subpath, a circle.
  const bubble =
    s.side && s.side.r > 0.3
      ? `M${x(s.side.cx + s.side.r)} ${n(top + s.side.cy)}A${n(s.side.r)} ${n(s.side.r)} 0 1 0 ${x(s.side.cx - s.side.r)} ${n(top + s.side.cy)}A${n(s.side.r)} ${n(s.side.r)} 0 1 0 ${x(s.side.cx + s.side.r)} ${n(top + s.side.cy)}Z`
      : "";
  // Floating (the gap): rounded top corners, then the same sides and bottom.
  if (rt > 0) {
    return [
      `M${x(L + rt)} ${n(top)}`,
      `A${n(rt)} ${n(rt)} 0 0 0 ${x(L)} ${n(neckY)}`,
      ...sides,
      `A${n(rt)} ${n(rt)} 0 0 0 ${x(R - rt)} ${n(top)}Z`,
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
  const side = s.side && s.side.r > 0.3 ? s.side : null;
  return {
    x0: Math.min(s.ax - s.a - f, s.cx - s.w),
    y0: 0,
    x1: Math.max(s.ax + s.a + f, s.cx + s.w, side ? side.cx + side.r : -Infinity),
    y1: Math.max(bottom, side ? s.dy + side.cy + side.r : -Infinity),
  };
}
