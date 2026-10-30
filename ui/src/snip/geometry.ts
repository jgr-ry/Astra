// The snipping layer's arithmetic: pure, so it is tested.

import type { SnipRect } from "../shared/bridge";

export interface Point {
  x: number;
  y: number;
}

/** The rectangle between two points (dragged either way), in CSS px. */
export function between(a: Point, b: Point): { x: number; y: number; w: number; h: number } {
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) };
}

/** CSS px → the monitor's own pixels. */
export function toDevice(r: { x: number; y: number; w: number; h: number }, ratio: number): SnipRect {
  return { x: Math.round(r.x * ratio), y: Math.round(r.y * ratio), width: Math.round(r.w * ratio), height: Math.round(r.h * ratio) };
}
