// What the closed notch shows: pure, so the rules are tested, not eyeballed.
//
// An agent waiting for an answer (a permission, a question) always shows. Then
// the user's items in the user's order (Settings › Drop): the first one that
// has something to show wins.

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

export function notchActivity(s: NotchState, items: NotchItemSetting[] = DEFAULT_NOTCH): Activity | null {
  if (s.attention || s.agents.some((a) => a === "question" || a === "approval")) return { kind: "agent", state: "attention" };
  for (const item of items) {
    if (!item.visible) continue;
    switch (item.id) {
      case "notices":
        if (s.notices) return { kind: "notice" };
        break;
      case "agents":
        if (s.agents.some((a) => a === "working" || a === "thinking")) return { kind: "agent", state: "working" };
        if (s.agents.some((a) => a === "error" || a === "rateLimited")) return { kind: "agent", state: "error" };
        if (s.agents.some((a) => a === "finished")) return { kind: "agent", state: "done" };
        break;
      case "media":
        if (s.media) return { kind: "media", artwork: s.media.artwork, playing: true, accent: s.media.accent, lyric: s.media.lyric ?? null };
        break;
      case "timer":
        if (s.timer) return { kind: "timer", left: s.timer.left, done: s.timer.done, paused: s.timer.paused };
        break;
      case "event":
        if (s.event) return { kind: "event", soon: s.event.soon };
        break;
      case "weather":
        if (s.weather) return { kind: "weather", code: s.weather.code, day: s.weather.day, temp: s.weather.temp };
        break;
      case "battery":
        if (batteryShows(s.battery)) {
          const b = s.battery!;
          return { kind: "battery", percent: b.percent, text: b.text, charging: b.charging, low: !b.charging && b.percent <= 20 };
        }
        break;
      case "clock":
        return { kind: "clock", time: s.time };
    }
  }
  return null;
}
