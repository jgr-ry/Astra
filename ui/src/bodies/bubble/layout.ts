// Where the expanded card goes: it grows out of the bubble towards the inside of
// the screen, and is kept within the monitor's work area.

import type { Dock, Rect } from "../../shared/bridge";

export interface Size {
  width: number;
  height: number;
}

export interface Point {
  x: number;
  y: number;
}

const clamp = (v: number, lo: number, hi: number) => (hi < lo ? (lo + hi) / 2 : Math.min(hi, Math.max(lo, v)));

/** Card centre for a bubble of `diameter` at `anchor`. */
export function cardCenter(anchor: Point, dock: Dock, work: Rect, card: Size, diameter: number, margin = 8): Point {
  const r = diameter / 2;
  const halfW = card.width / 2;
  const halfH = card.height / 2;
  let x = anchor.x;
  let y = anchor.y;

  const left = dock === "left" || dock === "top-left" || dock === "bottom-left";
  const right = dock === "right" || dock === "top-right" || dock === "bottom-right";
  const top = dock === "top" || dock === "top-left" || dock === "top-right";
  const bottom = dock === "bottom" || dock === "bottom-left" || dock === "bottom-right";

  // Keep the edge that touches the screen edge where the bubble's edge is.
  if (left) x = anchor.x - r + halfW;
  if (right) x = anchor.x + r - halfW;
  if (top) y = anchor.y - r + halfH;
  if (bottom) y = anchor.y + r - halfH;

  if (dock === "free") {
    // Grow towards the side with more room, so the card never covers the bubble's
    // neighbourhood more than needed.
    const roomRight = work.x + work.width - anchor.x;
    const roomLeft = anchor.x - work.x;
    x = roomRight >= roomLeft ? anchor.x - r + halfW : anchor.x + r - halfW;
  }

  return {
    x: clamp(x, work.x + margin + halfW, work.x + work.width - margin - halfW),
    y: clamp(y, work.y + margin + halfH, work.y + work.height - margin - halfH),
  };
}

/** Direction a docked bubble tucks away when hidden (unit-ish vector). */
export function tuckDirection(dock: Dock): Point {
  const x = dock.includes("left") ? -1 : dock.includes("right") ? 1 : 0;
  const y = dock.includes("top") ? -1 : dock.includes("bottom") ? 1 : 0;
  return { x, y };
}
