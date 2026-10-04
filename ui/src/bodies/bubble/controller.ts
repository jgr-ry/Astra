// The Bubble body: a black liquid drop hanging from the top edge of the screen.
//
// It emerges as the cursor approaches, swells under the pointer, stretches when
// pulled, and opens into a notch-like panel on click — one object throughout:
// nothing appears, everything transforms. The liquid look comes from a "goo"
// filter (blur + alpha threshold) over two black shapes: a thin lip along the top
// edge and the drop itself. Where they meet, a neck and concave fillets form on
// their own, exactly like a drop of ink.
//
// Every visual value is a spring, written to the DOM once per frame; when all
// springs settle, no frame runs at all.

import physics from "../../shared/tokens/physics.json";
import { bridge, type DragEvent, type Placement } from "../../shared/bridge";
import { frames } from "../../shared/motion/frames";
import { Spring, springs, type SpringToken } from "../../shared/motion/spring";
import { approach, clamp, easeOut, lerp, panelCenterX, rubber, type Point } from "./layout";
import { PresenceMachine, type Presence, type PresenceInput } from "./presence";

const B = physics.bubble;
const D = B.diameter;
const P = B.panel;

export interface BubbleElements {
  stage: HTMLElement;
  drop: HTMLElement;
  lip: HTMLElement;
  shine: HTMLElement;
  content: HTMLElement;
  debug: HTMLElement | null;
}

interface Targets {
  cx: number;
  top: number;
  w: number;
  h: number;
  rTop: number;
  rBottom: number;
  lip: number;
  content: number;
  shine: number;
  token: SpringToken;
}

export class BubbleController {
  readonly machine = new PresenceMachine();
  private els: BubbleElements;
  private placement: Placement;
  private reduced: boolean;
  private cursor = { x: 0, y: 0, far: true };
  private velocity = { x: 0, y: 0 };
  private pull = 0;

  private cx = new Spring(0);
  private top = new Spring(-D * 2);
  private w = new Spring(D);
  private h = new Spring(D);
  private rTop = new Spring(D / 2);
  private rBottom = new Spring(D / 2);
  private lip = new Spring(D);
  private content = new Spring(0);
  private shine = new Spring(0);

  private pushed = { x: -1, y: -1, w: -1, h: -1 };
  private ticker: number | null = null;
  private removeTick: () => void;

  onPresence: ((p: Presence) => void) | null = null;

  constructor(els: BubbleElements, placement: Placement, reduced: boolean) {
    this.els = els;
    this.placement = placement;
    this.reduced = reduced;
    const start = this.targets("hidden");
    this.cx.jump(start.cx);
    this.top.jump(start.top);
    this.w.jump(start.w);
    this.h.jump(start.h);
    this.lip.jump(start.lip);
    this.machine.onChange = (_from, to) => this.presenceChanged(to);
    this.removeTick = frames.add(this.frame);
    this.applyClip();
    this.draw();
  }

  dispose(): void {
    this.removeTick();
    if (this.ticker !== null) window.clearInterval(this.ticker);
  }

  // ── Inputs ────────────────────────────────────────────────────────────────

  setPlacement(p: Placement): void {
    this.placement = p;
    this.applyClip();
    this.retarget();
  }

  setReducedMotion(on: boolean): void {
    this.reduced = on;
    this.retarget();
  }

  setCursor(x: number, y: number, far: boolean): void {
    this.cursor = { x, y, far };
    this.machine.update(this.input(), performance.now());
    this.retarget();
  }

  tap(): void {
    this.machine.tap(performance.now(), this.input());
  }

  outsidePress(): void {
    this.machine.outsidePress(performance.now(), this.input());
  }

  reveal(): void {
    this.machine.reveal(performance.now());
  }

  drag(e: DragEvent): void {
    this.velocity = { x: e.vx, y: e.vy };
    this.pull = e.pull;
    if (e.phase === "start") {
      this.machine.dragStart();
    } else if (e.phase === "settled") {
      this.velocity = { x: 0, y: 0 };
      this.pull = 0;
      this.machine.dragEnd(performance.now(), this.input());
    } else if (e.phase === "release") {
      this.pull = 0;
    }
    this.retarget();
  }

  /** Primary button down on the drop: Rust decides whether it is a tap or a drag. */
  press(): void {
    if (!this.machine.expanded) void bridge.press();
  }

  // ── Presence → targets ────────────────────────────────────────────────────

  private anchor(): Point {
    return { x: this.placement.windowWidth / 2, y: 0 };
  }

  private proximity(): number {
    if (this.cursor.far) return Infinity;
    return approach(this.cursor, this.anchor(), B.proximityWidth, B.proximityDepth);
  }

  private input(): PresenceInput {
    return { proximity: this.proximity(), inside: !this.cursor.far && this.hit(this.cursor.x, this.cursor.y) };
  }

  /** The drawn body: from the top edge down to the bottom of the drop/panel. */
  private bodyRect(): { x0: number; y0: number; x1: number; y1: number } | null {
    const bottom = this.top.value + this.h.value;
    if (bottom <= 2) return null;
    const c = this.clipRect();
    const x0 = Math.max(this.cx.value - this.w.value / 2, c.x0);
    const x1 = Math.min(this.cx.value + this.w.value / 2, c.x1);
    if (x1 <= x0) return null;
    return { x0, y0: 0, x1, y1: bottom };
  }

  private hit(x: number, y: number): boolean {
    const r = this.bodyRect();
    const m = B.hitMargin;
    return r !== null && x >= r.x0 - m && x <= r.x1 + m && y >= r.y0 - m && y <= r.y1 + m;
  }

  private presenceChanged(p: Presence): void {
    const expanded = p === "expanded" || p === "interactive";
    void bridge.setExpanded(expanded);
    this.els.stage.dataset.presence = p;
    this.onPresence?.(p);
    // A slow timer only while something can still change on its own
    // (auto-collapse, linger). Hidden = no timers at all.
    if (p !== "hidden" && this.ticker === null) {
      this.ticker = window.setInterval(() => this.machine.tick(this.input(), performance.now()), 200);
    } else if (p === "hidden" && this.ticker !== null) {
      window.clearInterval(this.ticker);
      this.ticker = null;
    }
    if (this.els.debug) this.els.debug.textContent = p;
    void bridge.log("info", `bubble ${p}`);
    this.retarget();
  }

  private targets(p: Presence): Targets {
    const a = this.anchor();
    const r = this.reduced;
    const drop = (d: number, top: number, cx: number, token: SpringToken, stretch = 0): Targets => ({
      cx,
      top,
      w: d - stretch * 0.3,
      h: d + stretch,
      rTop: d / 2,
      rBottom: d / 2,
      lip: d * 1.7,
      content: 0,
      shine: 1,
      token: r ? springs.reduced : token,
    });
    // A little attraction towards the pointer, like a drop leaning.
    const lean = (max: number) => (r || this.cursor.far ? 0 : clamp((this.cursor.x - a.x) * 0.06, -max, max));

    switch (p) {
      case "hidden": {
        const t = drop(D * 0.8, -D * 0.8 - 8, a.x, springs.snappy);
        return { ...t, shine: 0 };
      }
      case "peek": {
        // Emerges continuously with proximity: the closer, the more of it shows.
        const e = easeOut(1 - clamp(this.proximity(), 0, 1));
        const d = D * lerp(0.74, 1, e);
        return drop(d, -d + d * lerp(0.28, 0.82, e), a.x + lean(10), springs.gentle);
      }
      case "hover":
        return drop(B.hoverDiameter, 5, a.x + lean(4), springs.liquid);
      case "dragging": {
        // Pulled down it stretches like a drop about to fall; moved sideways the
        // body lags behind the neck.
        const stretch = r ? 0 : rubber(this.pull, 34, 70);
        const lag = r ? 0 : clamp(-this.velocity.x * 0.008, -14, 14);
        return drop(B.hoverDiameter * 1.04, 5, a.x + lag, springs.liquid, stretch);
      }
      case "expanded":
      case "interactive":
        return {
          cx: panelCenterX(a.x, P.width, this.placement.bounds),
          top: 0,
          w: P.width,
          h: P.height,
          rTop: 0,
          rBottom: P.radius,
          lip: P.width + 6 * B.goo,
          content: 1,
          shine: 0,
          token: r ? springs.reduced : springs.morph,
        };
    }
  }

  private retarget(): void {
    const t = this.targets(this.machine.state);
    const pairs: Array<[Spring, number]> = [
      [this.cx, t.cx],
      [this.top, t.top],
      [this.w, t.w],
      [this.h, t.h],
      [this.rTop, t.rTop],
      [this.rBottom, t.rBottom],
      [this.lip, t.lip],
    ];
    for (const [s, v] of pairs) s.to(v, t.token);
    this.content.to(t.content, t.content > 0 ? springs.gentle : springs.snappy);
    this.shine.to(t.shine, springs.gentle);
    frames.request();
  }

  // ── Frame ─────────────────────────────────────────────────────────────────

  private frame = (dt: number): boolean => {
    let busy = false;
    for (const s of [this.cx, this.top, this.w, this.h, this.rTop, this.rBottom, this.lip]) busy = s.advance(dt, 0.02) || busy;
    busy = this.content.advance(dt, 0.002) || busy;
    busy = this.shine.advance(dt, 0.002) || busy;
    this.draw();
    return busy;
  };

  private draw(): void {
    const { drop, lip, shine, content } = this.els;
    const w = Math.max(0, this.w.value);
    const h = Math.max(0, this.h.value);
    const cx = this.cx.value;
    const top = this.top.value;
    const half = Math.min(w, h) / 2;
    const rt = clamp(this.rTop.value, 0, half);
    const rb = clamp(this.rBottom.value, 0, half);

    drop.style.width = `${w}px`;
    drop.style.height = `${h}px`;
    drop.style.transform = `translate3d(${cx - w / 2}px, ${top}px, 0)`;
    drop.style.borderRadius = `${rt}px ${rt}px ${rb}px ${rb}px`;

    const lw = Math.max(0, this.lip.value);
    lip.style.width = `${lw}px`;
    lip.style.transform = `translate3d(${cx - lw / 2}px, 0, 0)`;

    const morph = clamp((w - B.hoverDiameter) / (P.width - B.hoverDiameter), 0, 1);

    // Gloss: the drop is black liquid, so it carries a reflection and a lit rim
    // (visible even on a black wallpaper). It sits exactly over the drop's body,
    // slightly inset so it never spills past the goo edge, and fades as it opens.
    const visible = clamp((top + h) / (h || 1), 0, 1);
    const s = clamp(this.shine.value, 0, 1) * visible * (1 - morph) * (1 - morph);
    const inset = 1.5;
    shine.style.opacity = `${s}`;
    shine.style.width = `${Math.max(0, w - inset * 2)}px`;
    shine.style.height = `${Math.max(0, h - inset * 2)}px`;
    shine.style.borderRadius = `${rt}px ${rt}px ${rb}px ${rb}px`;
    shine.style.transform = `translate3d(${cx - w / 2 + inset}px, ${top + inset}px, 0)`;

    // The panel's content appears once there is room for it, and is clipped to
    // the body so nothing ever shows outside the black shape while it morphs.
    const c = clamp((this.content.value - 0.35) / 0.65, 0, 1) * morph;
    content.style.opacity = `${c}`;
    content.style.transform = `translate3d(${cx - P.width / 2}px, 0, 0)`;
    const side = Math.max(0, (P.width - w) / 2);
    const bottom = Math.max(0, P.height - (top + h));
    content.style.clipPath = `inset(0px ${side}px ${bottom}px ${side}px round 0px 0px ${rb}px ${rb}px)`;
    content.style.pointerEvents = c > 0.5 ? "auto" : "none";

    this.pushShape();
  }

  /** Reports the drawn body to Rust, which decides click-through from it. */
  private pushShape(): void {
    const r = this.bodyRect();
    const x = r ? r.x0 : 0;
    const y = r ? r.y0 : 0;
    const w = r ? r.x1 - r.x0 : 0;
    const h = r ? r.y1 - r.y0 : 0;
    const p = this.pushed;
    if (Math.abs(p.x - x) > 0.5 || Math.abs(p.y - y) > 0.5 || Math.abs(p.w - w) > 0.5 || Math.abs(p.h - h) > 0.5) {
      this.pushed = { x, y, w, h };
      void bridge.setShape(x, y, w, h);
    }
  }

  /** The visible region of the window: the drop's own monitor, unless it is moving
   *  (then the window may straddle two monitors). */
  private clipRect(): { x0: number; y0: number; x1: number; y1: number } {
    const p = this.placement;
    if (p.moving) return { x0: -Infinity, y0: -Infinity, x1: Infinity, y1: Infinity };
    const b = p.bounds;
    return { x0: b.x, y0: b.y, x1: b.x + b.width, y1: b.y + b.height };
  }

  private applyClip(): void {
    const { stage } = this.els;
    const p = this.placement;
    if (p.moving) {
      stage.style.clipPath = "none";
      return;
    }
    const b = p.bounds;
    const left = Math.max(0, b.x);
    const right = Math.max(0, p.windowWidth - (b.x + b.width));
    stage.style.clipPath = `inset(0px ${right}px 0px ${left}px)`;
  }
}
