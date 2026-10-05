// Which view the open panel shows. Pure, so the rules are tested, not eyeballed.
//
// Order is priority: the first available view is what opening the drop shows,
// unless the user picked another one with the pager while it was open.

export type ViewId = "media" | "clock";

export interface Availability {
  /** Something is playing (or paused) in a media session. */
  media: boolean;
}

export function availableViews(a: Availability): ViewId[] {
  const views: ViewId[] = [];
  if (a.media) views.push("media");
  views.push("clock");
  return views;
}

/** The user's pick while it is still available; otherwise the first. */
export function chooseView(available: ViewId[], chosen: ViewId | null): ViewId {
  return chosen !== null && available.includes(chosen) ? chosen : available[0];
}

/** The view `step` pages away from `current`, clamped to the ends. */
export function stepView(available: ViewId[], current: ViewId, step: number): ViewId {
  const i = Math.max(0, available.indexOf(current));
  return available[Math.min(available.length - 1, Math.max(0, i + step))];
}
