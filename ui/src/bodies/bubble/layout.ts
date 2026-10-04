// Pure geometry of the drop: how far it has emerged, where the open panel goes.

import type { Rect } from "../../shared/bridge";

export interface Point {
  x: number;
  y: number;
}

export const clamp = (v: number, lo: number, hi: number) => (hi < lo ? (lo + hi) / 2 : Math.min(hi, Math.max(lo, v)));
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const easeOut = (t: number) => 1 - Math.pow(1 - clamp(t, 0, 1), 3);

/**
 * Distance of the cursor to the anchor in "approach zones": 0 at the anchor,
 * 1 at the edge of the zone. The zone is an ellipse hanging below the top edge.
 */
export function approach(cursor: Point, anchor: Point, width: number, depth: number): number {
  if (cursor.y < anchor.y - 2) return Infinity;
  const nx = (cursor.x - anchor.x) / width;
  const ny = (cursor.y - anchor.y) / depth;
  return Math.hypot(nx, ny);
}

/** Horizontal centre of the open panel: under the drop, but never off the monitor. */
export function panelCenterX(anchorX: number, panelWidth: number, bounds: Rect, margin = 10): number {
  return clamp(anchorX, bounds.x + margin + panelWidth / 2, bounds.x + bounds.width - margin - panelWidth / 2);
}

/** Rubber band: the further the pull, the less it gives. */
export function rubber(pull: number, max: number, softness: number): number {
  if (pull <= 0) return 0;
  return max * (1 - 1 / (1 + pull / softness));
}
