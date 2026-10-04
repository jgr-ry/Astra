// The Bubble body: turns presence, placement, cursor and drag events into one
// physical object. Everything visual is driven by springs and written to the DOM
// once per frame; when everything has settled, no frame runs at all.
//
// The window is a square centred on the anchor (the collapsed bubble's centre),
// so the anchor is always the window's centre and never moves inside the page.

import physics from "../../shared/tokens/physics.json";
import { bridge, type DragEvent, type Placement } from "../../shared/bridge";
import { frames } from "../../shared/motion/frames";
import { Spring, springs, type SpringToken } from "../../shared/motion/spring";
import { cardCenter, tuckDirection, type Point } from "./layout";
import { PresenceMachine, type Presence, type PresenceInput } from "./presence";

const B = physics.bubble;
const D = B.diameter;
/** Anchor → screen edge distance when docked (core: bubble::allowed_area). */
const EDGE = D / 2 + B.edgeMargin;

export interface BubbleElements {
  stage: HTMLElement;
  body: HTMLElement;
  card: HTMLElement;
  core: HTMLElement;
}

interface Targets {
  cx: number;
  cy: number;
  w: number;
  h: number;
  radius: number;
  scale: number;
  opacity: number;
  content: number;
  token: SpringToken;
}

export class BubbleController {
  readonly machine = new PresenceMachine();
  private els: BubbleElements;
  private placement: Placement;
  private reduced: boolean;
  private cursor: { x: number; y: number; far: boolean } = { x: 0, y: 0, far: true };
  private velocity = { x: 0, y: 0 };
  private dragging = false;

  private cx = new Spring(0);
  private cy = new Spring(0);
  private w = new Spring(D);
  private h = new Spring(D);
  private radius = new Spring(D / 2);
  private scale = new Spring(0.6);
  private opacity = new Spring(0);
  private content = new Spring(0);
  private squash = new Spring(0, springs.snappy);
  private angle = 0;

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
    this.cy.jump(start.cy);
    this.machine.onChange = (_from, to) => this.presenceChanged(to);
    this.removeTick = frames.add(this.frame);
    this.applyClip();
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
    if (e.phase === "start") {
      this.dragging = true;
      this.machine.dragStart();
    } else if (e.phase === "settled") {
      this.dragging = false;
      this.velocity = { x: 0, y: 0 };
      this.machine.dragEnd(performance.now(), this.input());
    }
    this.retarget();
  }

  /** Primary button down on the body: Rust decides whether it is a tap or a drag. */
  press(): void {
    if (!this.machine.expanded) void bridge.press();
  }

  // ── Presence → targets ────────────────────────────────────────────────────

  private anchor(): Point {
    const s = this.placement.windowSize / 2;
    return { x: s, y: s };
  }

  private input(): PresenceInput {
    const a = this.anchor();
    const proximity = this.cursor.far ? Infinity : Math.hypot(this.cursor.x - a.x, this.cursor.y - a.y) / B.proximityRadius;
    return { proximity, inside: !this.cursor.far && this.hit(this.cursor.x, this.cursor.y) };
  }

  /** The visible region of the window: the monitor when docked and still. */
  private clipRect(): { x0: number; y0: number; x1: number; y1: number } {
    const p = this.placement;
    if (p.moving || p.dock === "free") return { x0: -Infinity, y0: -Infinity, x1: Infinity, y1: Infinity };
    const b = p.bounds;
    return { x0: b.x, y0: b.y, x1: b.x + b.width, y1: b.y + b.height };
  }

  /** Cursor over the body as currently drawn (rounded rect, clipped). */
  private hit(x: number, y: number): boolean {
    if (this.opacity.value < 0.05) return false;
    const c = this.clipRect();
    if (x < c.x0 || x > c.x1 || y < c.y0 || y > c.y1) return false;
    const s = this.scale.value;
    const hw = (this.w.value * s) / 2 + B.hitMargin;
    const hh = (this.h.value * s) / 2 + B.hitMargin;
    const dx = Math.abs(x - this.cx.value);
    const dy = Math.abs(y - this.cy.value);
    if (dx > hw || dy > hh) return false;
    const r = Math.min(this.radius.value * s + B.hitMargin, hw, hh);
    const ex = dx - (hw - r);
    const ey = dy - (hh - r);
    return ex <= 0 || ey <= 0 || ex * ex + ey * ey <= r * r;
  }

  private presenceChanged(p: Presence): void {
    const expanded = p === "expanded" || p === "interactive";
    void bridge.setExpanded(expanded);
    this.els.body.dataset.presence = p;
    this.onPresence?.(p);
    // A slow timer only while something can still change on its own
    // (auto-collapse, linger). Hidden = no timers at all.
    if (p !== "hidden" && this.ticker === null) {
      this.ticker = window.setInterval(() => this.machine.tick(this.input(), performance.now()), 200);
    } else if (p === "hidden" && this.ticker !== null) {
      window.clearInterval(this.ticker);
      this.ticker = null;
    }
    this.retarget();
  }

  private targets(p: Presence): Targets {
    const a = this.anchor();
    const docked = this.placement.dock !== "free";
    const tuck = tuckDirection(this.placement.dock);
    const len = Math.hypot(tuck.x, tuck.y) || 1;
    const ux = tuck.x / len;
    const uy = tuck.y / len;
    const motion = this.reduced ? springs.reduced : springs.gentle;
    const collapsed = (scale: number, opacity: number, tuckBy: number, token: SpringToken): Targets => ({
      cx: a.x + ux * tuckBy,
      cy: a.y + uy * tuckBy,
      w: D,
      h: D,
      radius: D / 2,
      scale,
      opacity,
      content: 0,
      token,
    });

    switch (p) {
      case "hidden":
        return docked ? collapsed(0.9, 0, EDGE + D, motion) : collapsed(0.3, 0, 0, motion);
      case "peek": {
        // Docked: only a sliver shows past the screen edge, like something resting
        // just out of sight. Free: a small dot where the Bubble lives.
        const t = docked ? collapsed(0.86, 1, EDGE - D * 0.12, motion) : collapsed(0.6, 1, 0, motion);
        return this.magnet(t, 6);
      }
      case "hover":
        return this.magnet(collapsed(1, 1, 0, this.reduced ? springs.reduced : springs.snappy), 2.5);
      case "dragging":
        return collapsed(this.reduced ? 1 : 1.08, 1, 0, this.reduced ? springs.reduced : springs.snappy);
      case "expanded":
      case "interactive": {
        const card = { width: B.card.width, height: B.card.height };
        const c = cardCenter(a, this.placement.dock, this.placement.work, card, D);
        return {
          cx: c.x,
          cy: c.y,
          w: card.width,
          h: card.height,
          radius: B.card.radius,
          scale: 1,
          opacity: 1,
          content: 1,
          token: this.reduced ? springs.reduced : springs.morph,
        };
      }
    }
  }

  /** Slight attraction towards the approaching cursor. */
  private magnet(t: Targets, max: number): Targets {
    if (this.reduced || this.cursor.far) return t;
    const dx = this.cursor.x - t.cx;
    const dy = this.cursor.y - t.cy;
    const dist = Math.hypot(dx, dy);
    if (dist < 1) return t;
    const pull = max * Math.min(1, B.proximityRadius / Math.max(dist, B.proximityRadius / 4)) * 0.5;
    return { ...t, cx: t.cx + (dx / dist) * Math.min(pull, max), cy: t.cy + (dy / dist) * Math.min(pull, max) };
  }

  private retarget(): void {
    const t = this.targets(this.machine.state);
    this.cx.to(t.cx, t.token);
    this.cy.to(t.cy, t.token);
    this.w.to(t.w, t.token);
    this.h.to(t.h, t.token);
    this.radius.to(t.radius, t.token);
    this.scale.to(t.scale, t.token);
    this.opacity.to(t.opacity, this.reduced ? springs.reduced : springs.snappy);
    this.content.to(t.content, t.content > 0 ? springs.gentle : springs.snappy);
    // Squash & stretch along the motion while the Bubble is thrown around.
    const speed = Math.hypot(this.velocity.x, this.velocity.y);
    const amount = this.reduced || !this.dragging ? 0 : Math.min(1, speed / 3500) * 0.07;
    if (speed > 30) this.angle = Math.atan2(this.velocity.y, this.velocity.x);
    this.squash.to(amount);
    frames.request();
  }

  // ── Frame ─────────────────────────────────────────────────────────────────

  private frame = (dt: number): boolean => {
    let busy = false;
    for (const s of [this.cx, this.cy, this.w, this.h, this.radius, this.scale, this.squash]) busy = s.advance(dt, 0.01) || busy;
    busy = this.opacity.advance(dt, 0.002) || busy;
    busy = this.content.advance(dt, 0.002) || busy;
    this.draw();
    return busy;
  };

  private draw(): void {
    const { body, card, core } = this.els;
    const w = this.w.value;
    const h = this.h.value;
    const s = Math.max(0, this.scale.value);
    const q = this.squash.value;
    const opacity = Math.min(1, Math.max(0, this.opacity.value));
    body.style.width = `${w}px`;
    body.style.height = `${h}px`;
    body.style.borderRadius = `${Math.max(0, this.radius.value)}px`;
    body.style.opacity = `${opacity}`;
    const rot = q > 0.0005 ? ` rotate(${this.angle}rad) scale(${1 + q}, ${1 - q * 0.7}) rotate(${-this.angle}rad)` : "";
    body.style.transform = `translate3d(${this.cx.value - w / 2}px, ${this.cy.value - h / 2}px, 0)${rot} scale(${s})`;

    // The card's content appears once there is room for it.
    const morph = Math.min(1, Math.max(0, (w - D) / (B.card.width - D)));
    const c = Math.min(1, Math.max(0, (this.content.value - 0.35) / 0.65)) * morph;
    card.style.opacity = `${c}`;
    card.style.transform = `translate(-50%, -50%) translateY(${(1 - c) * 6}px)`;
    card.style.pointerEvents = c > 0.5 ? "auto" : "none";
    core.style.opacity = `${1 - morph}`;

    this.pushShape(opacity, s);
  }

  private pushShape(opacity: number, s: number): void {
    // Only what can be seen takes the mouse: a tucked bubble's off-screen half
    // must never swallow clicks on the neighbouring monitor.
    const c = this.clipRect();
    const bw = this.w.value * s;
    const bh = this.h.value * s;
    const x0 = Math.max(this.cx.value - bw / 2, c.x0);
    const y0 = Math.max(this.cy.value - bh / 2, c.y0);
    const x1 = Math.min(this.cx.value + bw / 2, c.x1);
    const y1 = Math.min(this.cy.value + bh / 2, c.y1);
    const visible = opacity > 0.05 && x1 > x0 && y1 > y0;
    const x = visible ? x0 : 0;
    const y = visible ? y0 : 0;
    const w = visible ? x1 - x0 : 0;
    const h = visible ? y1 - y0 : 0;
    const p = this.pushed;
    if (Math.abs(p.x - x) > 0.5 || Math.abs(p.y - y) > 0.5 || Math.abs(p.w - w) > 0.5 || Math.abs(p.h - h) > 0.5) {
      this.pushed = { x, y, w, h };
      void bridge.setShape(x, y, w, h);
    }
  }

  /** Docked and still: clip to the monitor so a tucked bubble never shows on the
   *  neighbouring screen. Moving: no clip (the window crosses monitors). */
  private applyClip(): void {
    const { stage } = this.els;
    const p = this.placement;
    if (p.moving || p.dock === "free") {
      stage.style.clipPath = "none";
      return;
    }
    const b = p.bounds;
    const top = Math.max(0, b.y);
    const left = Math.max(0, b.x);
    const right = Math.max(0, p.windowSize - (b.x + b.width));
    const bottom = Math.max(0, p.windowSize - (b.y + b.height));
    stage.style.clipPath = `inset(${top}px ${right}px ${bottom}px ${left}px)`;
  }
}
