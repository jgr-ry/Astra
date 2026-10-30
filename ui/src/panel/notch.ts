// What the closed notch (or island) shows: pure, so the rules are tested, not
// eyeballed.
//
// An agent waiting for an answer (a permission, a question) always shows. Then
// the user's items in the user's order (Settings › Drop): the first one that
// has something to show wins — and, on the island, the next one gets the side
// bubble.

import type { Activity } from "../bodies/bubble/Activity";
import type { AgentState } from "../shared/bridge";

export type NotchItemId = "notices" | "agents" | "timer" | "event" | "media" | "weather" | "battery" | "clock";
export interface NotchItemSetting {
  id: NotchItemId;
  visible: boolean;
}

/** The default order (the same as Rust's `NotchItem::ALL`). The items that
 *  always have something to show — the weather, the battery, the clock — are
 *  off until asked for: the resting notch stays quiet. */
export const DEFAULT_NOTCH: NotchItemSetting[] = [
  { id: "notices", visible: true },
  { id: "agents", visible: true },
  { id: "timer", visible: true },
  { id: "event", visible: true },
  { id: "media", visible: true },
  { id: "weather", visible: false },
  { id: "battery", visible: false },
  { id: "clock", visible: false },
];

export interface NotchState {
  /** A permission request or a question is waiting. */
  attention: boolean;
  /** Each session's state (empty with the feature off). */
  agents: AgentState[];
  /** A note from an automation, or unread notifications. */
  notices: boolean;
  /** What the first note waiting is, when it is one of the user's reminders
   *  or an event about to begin (its glyph and colour in the notch). */
  noticeOf?: "reminder" | "event" | null;
  /** What is playing (null when nothing plays or the feature is off), and the
   *  line of the song being sung when its words are known. */
  media: { artwork: string | null; accent: string; lyric?: string | null } | null;
  /** The time as the user reads it ("17:42"). */
  time: string;
  /** The timer while it runs or is paused: what is left ("12:04") and how much is done (0–1). */
  timer?: { left: string; done: number; paused: boolean } | null;
  /** The next event when it starts soon: how long until it ("8 min"). */
  event?: { soon: string } | null;
  /** The weather of Today's place, when known: its WMO code, day or night, and the temperature as shown ("21°"). */
  weather?: { code: number; day: boolean; temp: string } | null;
  /** A laptop's battery: percent (and as the user reads it, "64 %"),
   *  charging, and whether it is being used (unplugged). Null on a desktop PC
   *  or when the level is unknown. */
  battery?: { percent: number; text: string; charging: boolean; onBattery: boolean } | null;
}

/** The battery earns its place while it is being used or filled: plugged in
 *  and full (or nearly), there is nothing to say. */
export function batteryShows(b: { percent: number; charging: boolean; onBattery: boolean } | null | undefined): boolean {
  if (!b) return false;
  return b.onBattery || (b.charging && b.percent < 100);
}

/** What the notch shows: the first thing going on (panel/notch.ts's rules). */
export function notchActivity(s: NotchState, items: NotchItemSetting[] = DEFAULT_NOTCH): Activity | null {
  return notchActivities(s, items).primary;
}

/**
 * What the island shows: the first thing going on in the pill and, when a
 * second is going on, that one in a bubble beside it (the split island). An
 * agent waiting for an answer is always first. The clock is never the second:
 * a time does not fit a bubble, and the pill says it when nothing else is on.
 */
export function notchActivities(s: NotchState, items: NotchItemSetting[] = DEFAULT_NOTCH): { primary: Activity | null; secondary: Activity | null } {
  const all = activities(s, items);
  const primary = all[0] ?? null;
  const secondary = all.slice(1).find((a) => a.kind !== "clock" && a.kind !== primary?.kind) ?? null;
  return { primary, secondary };
}

/** Everything going on, in the user's order, one per item. */
function activities(s: NotchState, items: NotchItemSetting[]): Activity[] {
  const out: Activity[] = [];
  if (s.attention || s.agents.some((a) => a === "question" || a === "approval")) out.push({ kind: "agent", state: "attention" });
  for (const item of items) {
    if (!item.visible) continue;
    const a = activityOf(item.id, s);
    // The agent waiting for an answer already stands for the agents.
    if (a && !(a.kind === "agent" && out[0]?.kind === "agent")) out.push(a);
  }
  return out;
}

function activityOf(id: NotchItemId, s: NotchState): Activity | null {
  switch (id) {
    case "notices":
      if (!s.notices) return null;
      return s.noticeOf ? { kind: "notice", of: s.noticeOf } : { kind: "notice" };
    case "agents":
      if (s.agents.some((a) => a === "working" || a === "thinking")) return { kind: "agent", state: "working" };
      if (s.agents.some((a) => a === "error" || a === "rateLimited")) return { kind: "agent", state: "error" };
      if (s.agents.some((a) => a === "finished")) return { kind: "agent", state: "done" };
      return null;
    case "media":
      return s.media ? { kind: "media", artwork: s.media.artwork, playing: true, accent: s.media.accent, lyric: s.media.lyric ?? null } : null;
    case "timer":
      return s.timer ? { kind: "timer", left: s.timer.left, done: s.timer.done, paused: s.timer.paused } : null;
    case "event":
      return s.event ? { kind: "event", soon: s.event.soon } : null;
    case "weather":
      return s.weather ? { kind: "weather", code: s.weather.code, day: s.weather.day, temp: s.weather.temp } : null;
    case "battery": {
      if (!batteryShows(s.battery)) return null;
      const b = s.battery!;
      return { kind: "battery", percent: b.percent, text: b.text, charging: b.charging, low: !b.charging && b.percent <= 20 };
    }
    case "clock":
      return { kind: "clock", time: s.time };
  }
}
