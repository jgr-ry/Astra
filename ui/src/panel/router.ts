// Which view the open panel shows. Pure, so the rules are tested, not eyeballed.
//
// Order is priority: the first available view is what opening the drop shows,
// unless the user picked another one with the page dots while it was open. A
// permission request takes the panel to itself until it is answered.

export type ViewId =
  | "approval"
  | "question"
  | "notice"
  | "notifications"
  | "agent"
  | "media"
  | "integrations"
  | "clock"
  | "system"
  | "chat"
  | "palette";

export interface Availability {
  /** A coding agent is waiting for a yes or a no. */
  approval: boolean;
  /** Claude is waiting for answers to its questions. */
  question?: boolean;
  /** A coding agent session is running or just finished. */
  agent: boolean;
  /** Something is playing (or paused) in a media session. */
  media: boolean;
  /** At least one integration is connected. */
  integrations?: boolean;
  /** An automation left a note. */
  notice?: boolean;
  /** Windows notifications are waiting (the Notifications feature). */
  notifications?: boolean;
  /** Features switched off leave the drop (both on unless said otherwise). */
  system?: boolean;
  chat?: boolean;
}

export function availableViews(a: Availability): ViewId[] {
  if (a.approval) return ["approval"];
  if (a.question) return ["question"];
  const views: ViewId[] = [];
  if (a.notice) views.push("notice");
  if (a.notifications) views.push("notifications");
  if (a.agent) views.push("agent");
  if (a.media) views.push("media");
  if (a.integrations) views.push("integrations");
  views.push("clock");
  if (a.system !== false) views.push("system");
  if (a.chat !== false) views.push("chat");
  return views;
}

/**
 * The user's pick while it is still available; otherwise the first. The
 * command palette is not a page: it shows whenever asked for, except over a
 * permission request.
 */
export function chooseView(available: ViewId[], chosen: ViewId | null): ViewId {
  if (available[0] === "approval" || available[0] === "question") return available[0];
  if (chosen === "palette") return chosen;
  return chosen !== null && available.includes(chosen) ? chosen : available[0];
}

/** The view `step` pages away from `current`, clamped to the ends. */
export function stepView(available: ViewId[], current: ViewId, step: number): ViewId {
  const i = Math.max(0, available.indexOf(current));
  return available[Math.min(available.length - 1, Math.max(0, i + step))];
}
