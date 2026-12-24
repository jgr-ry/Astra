// Settings' own back and forward (the ‹ › at the top): where you have been and
// how far down each page was, as in a browser.

export interface Place<T> {
  page: T;
  scroll: number;
}

export interface Trail<T> {
  past: Place<T>[];
  future: Place<T>[];
}

/** Places kept each way. */
const MOST = 30;

export const emptyTrail = <T>(): Trail<T> => ({ past: [], future: [] });

/** Going to a new page from `here`: what was ahead is forgotten. */
export function visit<T>(trail: Trail<T>, here: Place<T>): Trail<T> {
  return { past: [...trail.past, here].slice(-MOST), future: [] };
}

/** One step back or forward from `here`; null when there is nowhere to go. */
export function step<T>(trail: Trail<T>, here: Place<T>, way: "back" | "forward"): { to: Place<T>; trail: Trail<T> } | null {
  if (way === "back") {
    const to = trail.past.at(-1);
    return to ? { to, trail: { past: trail.past.slice(0, -1), future: [here, ...trail.future].slice(0, MOST) } } : null;
  }
  const to = trail.future[0];
  return to ? { to, trail: { past: [...trail.past, here].slice(-MOST), future: trail.future.slice(1) } } : null;
}
