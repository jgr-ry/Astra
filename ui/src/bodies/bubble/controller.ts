// The Bubble body: a black liquid drop hanging from the top edge of the screen.
//
// It follows the pointer along the top edge, falls towards the pointer coming
// up from below and draws back up into a bead as it reaches the edge (ADR 0011),
// swells a little under it and opens into a panel where it is clicked — one
// object throughout: nothing appears, everything transforms (ADR 0004).
//
// The drop is a single SVG outline (see layout.ts) whose numbers are springs:
// the neck follows the pointer, the bulb trails it on an underdamped spring and
// leans like a hanging drop, the emergence spring overshoots so the drop bounces
// out of the edge, and its velocity stretches and squashes the bulb. Opening
// moves the horizontal and vertical measures on slightly different springs, so
// the drop spreads along the edge and then pours down into the panel.
//
// Notch mode is the same body at rest in one place: a short black tab at the
// top centre of the main screen that swells under the pointer and opens into
// the same panel, with the same springs. With more than one thing going on
// (Settings › Drop › at once) the tab grows a segment on its right (the
// second thing) and its left (the third), on the island's bouncy spring; the
// island instead buds them off into bubbles beside its pill.
//
// Every spring is written to the DOM once per frame; when all of them settle,
// no frame runs at all.

import physics from "../../shared/tokens/physics.json";
import { bridge, type DisplayMode, type MotionPreset, type Placement } from "../../shared/bridge";
import { frames } from "../../shared/motion/frames";
import { Spring, springs, type SpringToken } from "../../shared/motion/spring";
import {
  clamp,
  dropShape,
  emergence,
  filmRetreat,
  followX,
  GOO_UNTIL,
  lerp,
  notchSegments,
  notchSideWidth,
  panelCenterX,
  pillWidth,
  RISE,
  sideAt,
  shapeBounds,
  shapePath,
  smooth,
  type NotchSide,
  type PillWidth,
  type Shape,
  type SideSlot,
  type Size,
} from "./layout";
import { PresenceMachine, type Presence, type PresenceInput } from "./presence";

/** Top corner radius of the drop or panel floating below the edge (Settings › Drop › gap). */
const FLOAT_RADIUS = 16;
/** How often the last shape is repeated to Rust as a sign of life. */
const HEARTBEAT_MS = 2000;

const T = physics.drop;
const N = physics.notch;
const I = physics.island;

export interface BubbleElements {
  stage: HTMLElement;
  drop: SVGPathElement;
  /** The group the liquid filter applies to (the drop and the film at the edge it merges with). */
  liquid: SVGGElement | null;
  film: SVGRectElement | null;
  /** A droplet that falls off when the drop goes back in, and the ring a tap sends out. */
  drip: SVGEllipseElement | null;
  ripple: SVGCircleElement | null;
  content: HTMLElement;
  /** Notch mode: what is going on, shown small inside the closed notch. */
  compact: HTMLElement | null;
  /** The second and third things going on (right, then left): inside the
   *  island's side bubbles, or the notch's segments. */
  compactSides: HTMLElement[];
  /** Notch and island modes: the mascot's place, over the first stretch (not clipped). */
  mascot?: HTMLElement | null;
  debug: HTMLElement | null;
  /** «Liquid Glass»: the paths that draw the sheen, the rim and the edge
   *  light (and clip the edge band), redrawn with the drop's outline while
   *  the glass is on (`setGlass`); never touched without it. */
  glass?: SVGPathElement[];
}

/** Gravity for the falling droplet, px/s². */
const DRIP_G = 1400;
const DRIP_LIFE_MS = 520;
/** The film's resting top (Bubble.tsx: 10.4 px tall, its bottom just inside the edge). */
const FILM_Y = -11;
/**
 * Hovering, the pointer still counts as on the drop this much further out
 * (px, on top of the hit margin). The drop trails a moving pointer by a few
 * tens of px (its neck, then its bulb, each on its spring: ~35 px at 300 px/s);
 * without this hold a sweep along the edge flips hover ⇄ peek and the drop
 * swells and shrinks with every change of speed. It only ever follows the
 * pointer, so the hold costs nothing: leaving downwards still ends the hover.
 */
const HOVER_HOLD = 40;

export class BubbleController {
  readonly machine = new PresenceMachine();
  private els: BubbleElements;
  private placement: Placement;
  private reduced: boolean;
  private preset: MotionPreset = "full";
  private mode: DisplayMode = "bubble";
  private activity = false;
  /** How wide the pill rests for it: a label (a call's app) or a line of
   *  text (a lyric) widens it further. */
  private width: PillWidth = "rest";
  /** How many more activities go beside the first (0–2): the island's
   *  bubbles, the notch's segments. */
  private split = 0;
  /** Notch mode: what each segment carries (right, then left). */
  private sideKinds: NotchSide[] = [];
  /** A quick alert holds the closed notch or island a little swollen (M-6). */
  private swell = false;
  private gap = 0;
  /** Closed, the drop takes a click this close to the edge (Settings › Drop). */
  private grab = 14;
  private cursor = { x: 0, y: 0, far: true };
  /** The view's size as designed; the shape takes it times `textScale`. */
  private viewSize: Size = { width: 360, height: 118 };
  private textScale = 1;
  private panel: Size = { width: 360, height: 118 };

  private nx = new Spring(0, springs.follow);
  private bx = new Spring(0, springs.swing);
  private e = new Spring(0, springs.drip);
  private r = new Spring(T.radius, springs.drip);
  private ox = new Spring(0, springs.morph);
  private oy = new Spring(0, springs.unfold);
  private px = new Spring(0, springs.morph);
  private pw = new Spring(360, springs.morph);
  private ph = new Spring(118, springs.unfold);
  /** Notch and island modes: woken by the pointer (0–1), and the resting width. */
  private hv = new Spring(0, springs.drip);
  private nw = new Spring(N.width, springs.morph);
  /** How far the side bubbles (island) or segments (notch) are out, right
   *  and left (0–1, bounce past). */
  private sb = new Spring(0, springs.island);
  private sl = new Spring(0, springs.island);
  /** Notch mode: each segment's width (px), so a new kind beside resizes smoothly. */
  private swr = new Spring(N.sideGlyph, springs.morph);
  private swl = new Spring(N.sideGlyph, springs.morph);

  private shape: Shape;
  /** The falling droplet while it lives: where it is, how fast, how long. */
  private dripState: { x: number; y: number; vy: number; age: number; r: number } | null = null;
  private goo = false;
  private pushed = { x: -1, y: -1, w: -1, h: -1 };
  private ticker: number | null = null;
  /** Repeats the last shape to Rust every few seconds: a page that falls silent is reloaded. */
  private pulse: number;
  private removeTick: () => void;

  onPresence: ((p: Presence) => void) | null = null;

  constructor(els: BubbleElements, placement: Placement, reduced: boolean) {
    this.els = els;
    this.placement = placement;
    this.reduced = reduced;
    const mid = placement.windowWidth / 2;
    for (const s of [this.nx, this.bx, this.px]) s.jump(mid);
    this.shape = this.computeShape();
    this.machine.onChange = (_from, to) => this.presenceChanged(to);
    this.removeTick = frames.add(this.frame);
    this.pulse = window.setInterval(() => this.pushShape(this.shape, true), HEARTBEAT_MS);
    this.draw();
  }

  dispose(): void {
    this.removeTick();
    window.clearInterval(this.pulse);
    if (this.ticker !== null) window.clearInterval(this.ticker);
  }

  // ── Inputs ────────────────────────────────────────────────────────────────

  setPlacement(p: Placement): void {
    this.placement = p;
    // A new monitor: the drop starts from wherever the pointer is, out of sight.
    if (this.machine.state === "hidden") this.e.jump(0);
    if (this.fixed()) this.px.jump(p.windowWidth / 2);
    this.fitPanel();
    // Rust dropped the shape it had (drawn for the old placement): the one
    // drawn now goes out even if it happens to be the same.
    this.pushed = { x: -1, y: -1, w: -1, h: -1 };
    this.draw();
  }

  /** Bubble (follows the pointer), Notch (rests at the top centre) or Island (a pill floating there). */
  setMode(mode: DisplayMode): void {
    if (mode === this.mode) return;
    this.mode = mode;
    this.els.stage.dataset.mode = mode;
    if (this.fixed() && !this.machine.expanded) {
      // The notch (or the island) comes out of the edge at the centre, with a bounce.
      this.px.jump(this.placement.windowWidth / 2);
      this.e.jump(0);
      this.nw.jump(mode === "island" ? I.width : N.width);
    }
    this.machine.update(this.input(), performance.now());
    // The room under the content depends on the mode (fitPanel retargets).
    this.fitPanel();
  }

  /** Rests in one place (notch, island) rather than following the pointer. */
  private fixed(): boolean {
    return this.mode !== "bubble";
  }

  /** Something is going on (music, an agent): the notch or the pill widens
   *  for it, and further when it carries a label or a line of text (a call's
   *  app, the song's words). The next things going on (up to two, `sides`
   *  says what each carries) go beside it, right then left: the island buds
   *  them off into bubbles, the notch grows a segment for each. */
  setActivity(on: boolean, width: PillWidth = "activity", sides: NotchSide[] = []): void {
    const w: PillWidth = on ? (width === "rest" ? "activity" : width) : "rest";
    const kinds = on ? sides.slice(0, 2) : [];
    const n = kinds.length;
    if (on === this.activity && w === this.width && n === this.split && kinds.every((k, i) => k === this.sideKinds[i])) return;
    this.activity = on;
    this.width = w;
    this.split = n;
    // A segment going away keeps its width while it closes.
    kinds.forEach((k, i) => (this.sideKinds[i] = k));
    this.retarget();
  }

  /** A quick alert (M-6): the closed notch or island swells a little while
   *  it shows, then settles back. */
  setSwell(on: boolean): void {
    if (on === this.swell) return;
    this.swell = on;
    this.retarget();
  }

  /** Which side bubble or notch segment (the second or third activity) a click at `x` lands on. */
  hitSide(x: number): SideSlot | null {
    return sideAt(this.shape, x);
  }

  /** A click at `x` lands on the right end of the closed notch or island,
   *  where the camera and microphone dot sits. */
  hitEnd(x: number): boolean {
    if (!this.fixed()) return false;
    // On the notch the dot is at the end of the first thing's stretch, left of a segment.
    const seg = this.shape.segs?.find((g) => g.slot === 0);
    const right = seg ? seg.x0 : this.shape.cx + this.shape.w;
    return x <= right + 4 && x >= right - 30;
  }

  setReducedMotion(on: boolean): void {
    this.reduced = on;
    this.markReduced();
    this.retarget();
  }

  private markReduced(): void {
    const still = this.reduced || this.preset === "reduced";
    if (still) this.els.stage.dataset.reduced = "";
    else delete this.els.stage.dataset.reduced;
  }

  /** Full: as designed. Balanced: less bounce. Minimal: no bounce at all. */
  setMotionPreset(preset: MotionPreset): void {
    this.preset = preset;
    this.markReduced();
    this.retarget();
  }

  /** The open panel's size, from the view on show. */
  setPanelSize(size: Size): void {
    this.viewSize = size;
    this.fitPanel();
  }

  /** Accessibility › Text size: the content is zoomed (CSS `zoom` on the
   * panel, bubble.css), so the shape grows by the same factor. */
  /** The glass on or off: its paths follow the drop's outline only while on. */
  setGlass(on: boolean): void {
    this.glassOn = on;
    this.glassD = "";
    if (on) this.drawGlass(this.els.drop.getAttribute("d") ?? "");
  }

  private glassOn = false;

  private glassD = "";

  /** Only when the outline really changed: an unchanged one is not repainted. */
  private drawGlass(d: string): void {
    if (d === this.glassD) return;
    this.glassD = d;
    for (const p of this.els.glass ?? []) p.setAttribute("d", d);
  }

  setTextScale(scale: number): void {
    this.textScale = Math.min(2, Math.max(1, scale || 1));
    this.fitPanel();
  }

  /** The shape's panel: the view times the text scale, as far as the window
   * (480 px tall, monitor wide) has room — a tall view at 150 % stays whole
   * at what fits, rather than cut at the window's edge. The content itself
   * is zoomed by `--text-zoom` (Bubble.tsx): the same factor, so it fits. */
  private fitPanel(): void {
    // The room under the content's top (the drop's gap, the island's own).
    const top = this.mode === "island" ? I.gap : this.mode === "bubble" ? this.gap : 0;
    const roomY = this.placement.windowHeight - 28 - top;
    const roomX = this.placement.windowWidth - 24;
    const k = Math.max(1, Math.min(this.textScale, roomY / this.viewSize.height, roomX / this.viewSize.width));
    this.panel = { width: Math.round(this.viewSize.width * k), height: Math.round(this.viewSize.height * k) };
    this.els.stage.style.setProperty("--text-zoom", String(k));
    this.retarget();
  }

  setStay(stay: boolean): void {
    this.machine.stay = stay;
  }

  /** How long an open panel waits for the pointer before closing. */
  setAutoClose(seconds: number): void {
    this.machine.collapseAfter = Math.max(1, seconds) * 1000;
  }

  setPinned(pinned: boolean): void {
    this.machine.pinned = pinned;
  }

  setCursor(x: number, y: number, far: boolean): void {
    const wasHidden = this.machine.state === "hidden";
    this.cursor = { x, y, far };
    // Coming back from hidden: the drop starts right under the pointer instead
    // of sliding over from where it last was.
    if (this.mode === "bubble" && wasHidden && !far && this.e.value < 0.05) {
      const fx = followX(x, this.placement.windowWidth, T.edgeMargin);
      this.nx.jump(fx);
      this.bx.jump(fx);
    }
    this.machine.update(this.input(), performance.now());
    this.retarget();
  }

  /** Whether a window point is on the drop (or its open panel). */
  contains(x: number, y: number, extra = 0): boolean {
    const b = shapeBounds(this.shape);
    const m = T.hitMargin + extra;
    return b !== null && x >= b.x0 - m && x <= b.x1 + m && y >= b.y0 - m && y <= b.y1 + m;
  }

  tap(x: number): void {
    if (!this.machine.expanded) {
      this.px.jump(panelCenterX(this.anchorX(x), this.panel.width, this.placement.windowWidth));
      // A small press: the drop gives a little before it opens, and a ring
      // goes out from where it was touched, as on water.
      if (this.fixed()) this.hv.velocity -= 6;
      else this.e.velocity -= 2.5;
      this.ripple(this.fixed() ? this.shape.cx : clamp(x, 0, this.placement.windowWidth), Math.max(8, this.shape.dy + this.shape.yb * 0.6));
    }
    this.machine.tap(performance.now(), this.input());
  }

  /** Still: reduced motion, or the preset that wants no flourish. */
  private lively(): boolean {
    return this.reduced || this.preset === "reduced" || this.preset === "minimal";
  }

  private ripple(x: number, y: number): void {
    const r = this.els.ripple;
    if (!r || this.lively()) return;
    r.setAttribute("cx", String(x));
    r.setAttribute("cy", String(y));
    r.classList.remove("on");
    // Restart the CSS animation.
    void r.getBoundingClientRect();
    r.classList.add("on");
  }

  private startDrip(): void {
    if (!this.els.drip) return;
    const s = this.shape;
    const bottom = s.dy + s.yb;
    // Only from a drop that was really out (not from a bead at the edge).
    if (bottom < 12) return;
    this.dripState = { x: s.cx, y: bottom - 2, vy: 20, age: 0, r: Math.max(1.5, Math.min(3.2, s.w * 0.22)) };
    frames.request();
  }

  /** Moves the falling droplet; true while it is still in the air. */
  private advanceDrip(dt: number): boolean {
    const d = this.dripState;
    const el = this.els.drip;
    if (!d || !el) return false;
    d.age += dt * 1000;
    d.vy += DRIP_G * dt;
    d.y += d.vy * dt;
    const life = clamp(d.age / DRIP_LIFE_MS, 0, 1);
    if (life >= 1) {
      this.dripState = null;
      el.style.opacity = "0";
      return false;
    }
    el.setAttribute("cx", String(d.x));
    el.setAttribute("cy", String(d.y));
    // Stretches a touch as it speeds up, and fades out at the end.
    el.setAttribute("rx", String(d.r * (1 - life * 0.25)));
    el.setAttribute("ry", String(d.r * (1 + life * 0.5)));
    el.style.opacity = String(1 - smooth((life - 0.55) / 0.45));
    return true;
  }

  outsidePress(): void {
    this.machine.outsidePress(performance.now(), this.input());
  }

  /** Where the pointer is along the edge (window px). */
  cursorX(): number {
    return this.cursor.far ? this.placement.windowWidth / 2 : this.cursor.x;
  }

  /** Where the panel opens for a click at `x`: there, or the notch's place. */
  private anchorX(x: number): number {
    const W = this.placement.windowWidth;
    return this.fixed() ? W / 2 : clamp(x, 0, W);
  }

  /** Open on its own at `x` (an alert, the tray's "Show"). */
  reveal(x: number): void {
    if (!this.machine.expanded) {
      const fx = followX(x, this.placement.windowWidth, T.edgeMargin);
      for (const s of [this.nx, this.bx]) s.jump(fx);
      this.px.jump(panelCenterX(this.anchorX(x), this.panel.width, this.placement.windowWidth));
    }
    this.machine.reveal(performance.now());
  }

  /** Close from the content (a button, an answered alert). */
  close(): void {
    this.machine.close(performance.now(), this.input());
  }

  // ── Presence → targets ────────────────────────────────────────────────────

  private input(): PresenceInput {
    // Closed, the drop is "under the pointer" only near the edge (Rust lets
    // clicks lower down through to the window below, ADR 0008/0012); open,
    // the whole panel counts.
    const open = this.machine.expanded;
    const atEdge = this.fixed() || open || this.cursor.y <= this.grab;
    // The following drop trails a moving pointer: once hovered, it lets go a
    // little further out (HOVER_HOLD), so speed alone does not flip the state.
    const hold = !this.fixed() && !open && this.machine.state === "hover" ? HOVER_HOLD : 0;
    const inside = !this.cursor.far && atEdge && this.contains(this.cursor.x, this.cursor.y, hold);
    // The notch and the island are always out: only the pointer on them wakes them (no peek).
    if (this.fixed()) return { proximity: inside ? 0 : Infinity, inside };
    const proximity = this.cursor.far || this.cursor.y < -2 ? Infinity : Math.max(0, this.cursor.y) / T.zoneDepth;
    return { proximity, inside };
  }

  /** Drop mode: how far below the edge a click opens the closed drop (Settings › Drop). */
  setGrab(px: number): void {
    this.grab = clamp(px, 4, 24);
  }

  /** Drop mode: a thin gap between the top of the screen and the drop (Settings › Drop). */
  setGap(px: number): void {
    const gap = clamp(px, 0, 8);
    if (gap === this.gap) return;
    this.gap = gap;
    frames.request();
  }

  /** How far the drop hangs below the edge right now: the whole gap as soon as it is out of the edge. */
  private lift(): number {
    return this.mode === "bubble" ? this.gap * smooth(this.e.value / RISE) : 0;
  }

  /** Where the content's top sits: under the drop's gap as it comes out, or
   *  under the island's own (it floats `gap` below the edge, open or closed). */
  private contentTop(): number {
    return this.mode === "island" ? I.gap : this.lift();
  }

  /** How far the drop has let go of the edge (the gap): with the lift. */
  private floating(): number {
    return this.mode === "bubble" && this.gap > 0 ? smooth(this.e.value / RISE) : 0;
  }

  /** How far a notch segment is out: its spring, a little bounce allowed, never inwards. */
  private segOut(s: Spring): number {
    return clamp(s.value, 0, 1.12);
  }

  private computeShape(): Shape {
    const shape = dropShape(
      {
        e: this.e.value,
        ev: this.reduced || this.preset === "reduced" || this.preset === "minimal" ? 0 : this.e.velocity,
        r: this.r.value,
        nx: this.nx.value,
        bx: this.bx.value,
        ox: this.ox.value,
        oy: this.oy.value,
        px: this.px.value,
        panel: { width: this.pw.value, height: this.ph.value },
        float: this.floating(),
        notch:
          this.mode === "notch"
            ? { width: this.nw.value, height: N.height, hover: this.hv.value, right: this.segOut(this.sb) * this.swr.value, left: this.segOut(this.sl) * this.swl.value }
            : undefined,
        island:
          this.mode === "island" ? { width: this.nw.value, height: I.height, hover: this.hv.value, side: this.sb.value, sideLeft: this.sl.value } : undefined,
      },
      T,
      N,
      I,
    );
    const lift = this.lift();
    shape.dy += lift;
    // Off the edge: a drop (its point on top) or a panel (rounded top corners) of its own.
    if (lift >= 1) {
      const open = clamp(Math.max(this.ox.value, this.oy.value), 0, 1);
      const k = smooth(open * 1.5);
      const rt = shape.rt ?? 0;
      shape.rt = Math.min(shape.a, lerp(rt, FLOAT_RADIUS, k));
      shape.rty = Math.min(shape.rt, lerp(shape.rty ?? rt, FLOAT_RADIUS, k));
    }
    return shape;
  }

  private presenceChanged(p: Presence): void {
    const expanded = p === "expanded" || p === "interactive";
    void bridge.setExpanded(expanded);
    // Going back into the edge from hanging out: a droplet lets go and falls.
    if (p === "hidden" && this.mode === "bubble" && !this.lively()) this.startDrip();
    this.els.stage.dataset.presence = p;
    // A slow timer only while something can still change on its own
    // (auto-collapse, linger). Hidden = no timers at all. Started before the
    // app is told: a listener that throws must not leave an open panel
    // without the timer that closes it.
    if (p !== "hidden" && this.ticker === null) {
      this.ticker = window.setInterval(() => this.machine.tick(this.input(), performance.now()), 200);
    } else if (p === "hidden" && this.ticker !== null) {
      window.clearInterval(this.ticker);
      this.ticker = null;
    }
    try {
      this.onPresence?.(p);
    } catch (err) {
      console.error("[astra] presence listener failed", err);
    }
    if (this.els.debug) this.els.debug.textContent = p;
    void bridge.log("info", `bubble ${p}`);
    this.retarget();
  }

  private token(t: SpringToken): SpringToken {
    if (this.reduced || this.preset === "reduced") return springs.reduced;
    if (this.preset === "balanced") return { response: t.response, damping: Math.max(t.damping, 0.78) };
    if (this.preset === "minimal") return { response: t.response * 0.85, damping: 1 };
    return t;
  }

  private retarget(): void {
    const s = this.machine.state;
    const W = this.placement.windowWidth;
    const open = s === "expanded" || s === "interactive";
    // The neck follows the pointer along the edge, only while the pointer is up
    // there: leaving downwards, the drop goes back in where it is.
    const following = this.mode === "bubble" && !open && !this.cursor.far && this.cursor.y <= T.wakeDepth;
    if (following) this.nx.to(followX(this.cursor.x, W, T.edgeMargin), this.token(springs.follow));

    let e = 0;
    let r = T.radius;
    const island = this.mode === "island";
    if (this.fixed()) {
      e = 1;
      // The island answers with a bouncier spring, as a phone's does.
      const wake = island ? springs.island : springs.drip;
      this.hv.to(s === "hover" ? 1 : this.swell && !open ? 0.6 : 0, this.token(wake));
      const widths = island ? I : N;
      this.nw.to(pillWidth(widths, this.width), this.token(wake));
      this.sb.to(this.split >= 1 && !open ? 1 : 0, this.token(springs.island));
      this.sl.to(this.split >= 2 && !open ? 1 : 0, this.token(springs.island));
      if (!island) {
        this.swr.to(notchSideWidth(N, this.sideKinds[0] ?? "glyph"), this.token(springs.morph));
        this.swl.to(notchSideWidth(N, this.sideKinds[1] ?? "glyph"), this.token(springs.morph));
      }
    } else if (open) {
      e = 1;
      r = T.hoverRadius;
    } else if (s === "peek" || s === "hover") {
      // Falls towards the pointer coming up, draws back up at the edge (FALL);
      // under the pointer at the edge, the bead swells a little to be clicked.
      e = emergence(clamp(this.cursor.y, 0, T.zoneDepth), T.zoneDepth);
      if (s === "hover") {
        e += 0.06;
        r = T.hoverRadius;
      }
    }
    // Hidden: it goes back up quickly. Following the pointer: a soft, liquid
    // spring that does not wobble at every small move. Opening: the drip.
    const token = s === "hidden" ? springs.snappy : open ? springs.drip : springs.fall;
    this.e.to(e, this.token(this.mode === "bubble" ? token : island ? springs.island : springs.drip));
    this.r.to(r, this.token(springs.drip));
    // Opening: spreads along the edge first, then pours down. Closing: the
    // other way round, so it gathers back into the drop before letting go.
    // The island opens with one bouncy spring in both directions.
    this.ox.to(open ? 1 : 0, this.token(island ? springs.island : open ? springs.morph : springs.unfold));
    this.oy.to(open ? 1 : 0, this.token(island ? springs.island : open ? springs.unfold : springs.morph));
    this.pw.to(this.panel.width, this.token(springs.morph));
    this.ph.to(this.panel.height, this.token(springs.unfold));
    if (open) this.px.to(panelCenterX(this.px.target, this.panel.width, W), this.token(springs.morph));
    frames.request();
  }

  // ── Frame ─────────────────────────────────────────────────────────────────

  private frame = (dt: number): boolean => {
    // The bulb hangs from the neck: it chases wherever the neck is right now.
    this.bx.target = this.nx.value;
    this.bx.configure(this.token(springs.swing));
    let busy = false;
    for (const s of [this.nx, this.bx, this.px, this.pw, this.ph, this.nw, this.swr, this.swl]) busy = s.advance(dt, 0.05) || busy;
    for (const s of [this.e, this.r, this.ox, this.oy, this.hv, this.sb, this.sl]) busy = s.advance(dt, 0.002) || busy;
    busy = this.advanceDrip(dt) || busy;
    this.draw();
    return busy;
  };

  private draw(): void {
    const { drop, content } = this.els;
    const s = (this.shape = this.computeShape());
    const d = shapePath(s);
    drop.setAttribute("d", d);
    if (this.glassOn) this.drawGlass(d);
    this.drawLiquid(s);

    // The panel's content sits at its final size and is clipped by the outline,
    // so the shape reveals it as it grows and nothing ever reflows.
    const open = Math.min(this.ox.value, this.oy.value);
    const left = this.px.value - this.panel.width / 2;
    // Hanging below the edge (the gap): the content moves down with the shape.
    // Opening, the content settles into place from a few px up, as the
    // outline catches up with it; still with reduced motion.
    const lift = this.contentTop();
    const still = this.reduced || this.preset === "reduced";
    const settle = still ? 0 : -6 * (1 - smooth(clamp((open - 0.3) / 0.7, 0, 1)));
    content.style.transform = `translate3d(${left}px, ${lift + settle}px, 0)`;
    content.style.width = `${this.panel.width}px`;
    content.style.height = `${this.panel.height}px`;
    if (open > 0.01) content.style.clipPath = `path("${shapePath({ ...s, dy: s.dy - lift - settle }, left)}")`;
    content.style.opacity = `${clamp((open - 0.5) / 0.45, 0, 1)}`;
    content.style.pointerEvents = open > 0.9 ? "auto" : "none";

    // Notch and island modes: the activity sits inside the closed shape and
    // fades as it opens. The island floats: its box starts at its own top.
    const compact = this.els.compact;
    const shown = this.fixed() ? clamp(1 - Math.max(this.ox.value, this.oy.value) * 3, 0, 1) * clamp(this.e.value, 0, 1) : 0;
    const top = Math.max(0, s.dy);
    const h = Math.max(0, s.dy + s.yb - top);
    const mascot = this.els.mascot;
    if (compact || mascot) {
      if (compact) compact.style.opacity = `${shown}`;
      if (mascot) mascot.style.opacity = `${shown}`;
      if (shown > 0) {
        // The notch's first thing keeps to its own stretch, between the segments.
        const segs = s.segs ?? [];
        const right = segs.find((g) => g.slot === 0);
        const left = segs.find((g) => g.slot === 1);
        const p = notchSegments(s.cx, s.w, right ? right.x1 - right.x0 : 0, left ? left.x1 - left.x0 : 0).primary;
        for (const el of [compact, mascot]) {
          if (!el) continue;
          el.style.transform = `translate3d(${p.x0}px, ${top}px, 0)`;
          el.style.width = `${p.x1 - p.x0}px`;
          el.style.height = `${h}px`;
        }
      }
    }
    // The side bubbles' content, once each has pinched off; the notch
    // segments', once each has opened most of its room.
    this.els.compactSides.forEach((el, slot) => {
      const spring = slot === 0 ? this.sb : this.sl;
      const b = s.sides?.find((x) => x.slot === slot);
      const g = s.segs?.find((x) => x.slot === slot);
      const out = b || g ? shown * clamp((spring.value - (g ? 0.55 : 0.6)) / 0.3, 0, 1) : 0;
      el.style.opacity = `${out}`;
      if (b && out > 0) {
        el.style.transform = `translate3d(${b.cx - b.r}px, ${s.dy + b.cy - b.r}px, 0)`;
        el.style.width = `${b.r * 2}px`;
        el.style.height = `${b.r * 2}px`;
      } else if (g && out > 0) {
        el.style.transform = `translate3d(${g.x0}px, ${top}px, 0)`;
        el.style.width = `${g.x1 - g.x0}px`;
        el.style.height = `${h}px`;
      }
    });

    this.pushShape(s);
  }

  /**
   * What makes the drop read as liquid without painting a drop: while it
   * comes out of the edge or goes back in, a filter merges it with a film
   * just inside the edge so the join pinches off like water; the island's
   * side bubble buds off the same way. On only in that window: at rest and
   * open the outline is crisp, matte and costs nothing to keep.
   */
  private drawLiquid(s: Shape): void {
    const { liquid, film } = this.els;
    const open = clamp(Math.max(this.ox.value, this.oy.value), 0, 1);
    const bubble = this.mode === "bubble";
    if (liquid && film) {
      const e = this.e.value;
      const buds = (v: number) => v > 0.02 && v < 0.92;
      const budding = this.mode === "island" && (buds(this.sb.value) || buds(this.sl.value));
      // By emergence alone, never by its speed: on with the drop already out,
      // the film would join a floating drop (the gap) back to the edge for as
      // long as it moved, and let go of it in one frame when it slowed down.
      const want = !this.lively() && open < 0.05 && ((bubble && e > 0.02 && e < GOO_UNTIL) || budding);
      if (want !== this.goo) {
        this.goo = want;
        liquid.classList.toggle("goo", want);
      }
      if (want) {
        // The film the drop merges with, just inside the edge over it: never
        // seen itself, only its blur reaching the drop's top. It draws back up
        // as the drop comes out (filmRetreat), so the neck pinches off
        // gradually and is gone before the filter switches off. The island
        // has no film: it merges with its own bubble.
        const half = bubble ? Math.max(12, s.w * 1.1) : 0;
        film.setAttribute("x", String(s.ax - half));
        film.setAttribute("y", String(FILM_Y - filmRetreat(e)));
        film.setAttribute("width", String(half * 2));
      }
    }
  }

  /** Reports the drawn outline to Rust, which decides click-through from it
   * (`again`: even if unchanged — the heartbeat). */
  private pushShape(s: Shape, again = false): void {
    const r = shapeBounds(s);
    const x = r ? r.x0 : 0;
    const y = r ? r.y0 : 0;
    const w = r ? r.x1 - r.x0 : 0;
    const h = r ? r.y1 - r.y0 : 0;
    const p = this.pushed;
    if (again || Math.abs(p.x - x) > 0.5 || Math.abs(p.y - y) > 0.5 || Math.abs(p.w - w) > 0.5 || Math.abs(p.h - h) > 0.5) {
      this.pushed = { x, y, w, h };
      void bridge.setShape(x, y, w, h, this.placement.seq);
    }
  }
}
