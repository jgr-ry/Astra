// A line that does not fit glides sideways once, so it can be read whole
// (the closed island's lyric line, the karaoke's line being sung), instead
// of ending in "…". Pure numbers here (tested); Slide.tsx draws it.

/** How fast it glides (px per second): read comfortably, not a ticker. */
export const SLIDE_SPEED = 38;
/** It waits this long before gliding, so the start is read first (ms). */
export const SLIDE_DELAY = 600;
/** A glide never takes less than this (ms)… */
export const SLIDE_MIN = 1200;
/** …nor more: a sung line rarely lasts much longer than this, and the end
 *  must be read before the next one comes (ms). */
export const SLIDE_MAX = 3000;
/** Room left after the glide, before the line goes (ms). */
const SLIDE_REST = 400;

/** Past the last letter it glides this much more, so the line ends clear of
 *  the fade at the edge (px). */
export const SLIDE_END_ROOM = 14;

/** How far it glides (px, ≥ 0): what does not fit, nothing for a pixel or two. */
export function slideBy(textWidth: number, boxWidth: number): number {
  const over = Math.ceil(textWidth - boxWidth);
  return over > 2 ? over + SLIDE_END_ROOM : 0;
}

/** How long the glide takes (ms) for `by` px: at a reading pace, within
 *  `SLIDE_MIN`…`SLIDE_MAX`, and done before the line goes when it is known
 *  how long it stays (`within`, ms: a synced line until the next one). */
export function slideMs(by: number, within?: number): number {
  if (by <= 0) return 0;
  let ms = Math.min(SLIDE_MAX, Math.max(SLIDE_MIN, Math.round((by / SLIDE_SPEED) * 1000)));
  if (within !== undefined && within > 0) ms = Math.min(ms, Math.max(700, within - SLIDE_DELAY - SLIDE_REST));
  return ms;
}
