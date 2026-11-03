// Whether a wheel or two-finger swipe over the open panel pages through its
// views, or scrolls the list under the pointer. Pure, so it is tested.
//
// A list that scrolls keeps the wheel until it reaches its end; a gesture that
// *starts* at that end (a new turn of the wheel, a new swipe) then pages, so
// an inertial scroll that runs into the end does not skip a page on its own.
// A sideways swipe pages too, unless it is over a strip that scrolls sideways
// (Today's hours), which keeps it the same way until its end.

/** Wheel events further apart than this start a new gesture. */
export const GESTURE_GAP_MS = 220;

export interface ListState {
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
}

/** The list cannot scroll any further in the direction of `delta`. */
export function atEnd(list: ListState, delta: number): boolean {
  if (list.scrollHeight <= list.clientHeight + 1) return true;
  return delta > 0 ? list.scrollTop + list.clientHeight >= list.scrollHeight - 1 : list.scrollTop <= 0;
}

export interface WheelGesture {
  /** Where the current gesture began: at the list's end (or over no list). */
  startedAtEnd: boolean;
  lastAt: number;
}

/** A strip that scrolls sideways. */
export interface RowState {
  scrollLeft: number;
  scrollWidth: number;
  clientWidth: number;
}

/**
 * Updates `g` for a wheel event and says whether it may page. `list` is the
 * scrolling list under the pointer, if any; `row`, the strip that scrolls
 * sideways under it.
 */
export function wheelMayPage(g: WheelGesture, now: number, dx: number, dy: number, list: ListState | null, row: RowState | null = null): boolean {
  const sideways = Math.abs(dx) > Math.abs(dy);
  const delta = sideways ? dx : dy;
  // What this gesture would scroll: the strip for a sideways one, the list otherwise.
  const target: ListState | null = sideways ? (row ? { scrollTop: row.scrollLeft, scrollHeight: row.scrollWidth, clientHeight: row.clientWidth } : null) : list;
  const ended = !target || atEnd(target, delta);
  if (now - g.lastAt > GESTURE_GAP_MS) g.startedAtEnd = ended;
  g.lastAt = now;
  if (!target) return true;
  return ended && g.startedAtEnd;
}
