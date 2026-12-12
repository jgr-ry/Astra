// What the closed notch (or island) shows: pure, so the rules are tested, not
// eyeballed.
//
// An agent waiting for an answer (a permission, a question) always shows. Then
// the user's items in the user's order (Settings › Drop): the first one that
// has something to show wins — and the next ones (up to the user's "at once")
// go beside it: in bubbles on the island, in segments of the same black tab
// on the notch (glued to the edge, it grows rather than splits). The drop
// shows nothing closed: it is hidden at rest.

import type { Activity } from "../bodies/bubble/Activity";
import type { NotchSide, PillWidth } from "../bodies/bubble/layout";
import type { AgentState, DayEvent, InUse } from "../shared/bridge";

export type NotchItemId =
  | "notices"
  | "recording"
  | "agents"
  | "call"
  | "timer"
  | "stopwatch"
  | "meeting"
  | "event"
  | "phone"
  | "download"
  | "packages"
  | "steam"
  | "printer"
  | "builds"
  | "servers"
  | "integrations"
  | "media"
  | "deviceBattery"
  | "weather"
  | "battery"
  | "countdown"
  | "clock";
export interface NotchItemSetting {
  id: NotchItemId;
  visible: boolean;
}

/** How many things the notch or island shows at once (Settings › Drop): 1–3, 2 by default. */
export const NOTCH_MAX = { min: 1, max: 3, default: 2 } as const;

/** The default order (the same as Rust's `NotchItem::ALL`). The items that
 *  always have something to show — the weather, the battery, the clock — are
 *  off until asked for: the resting notch stays quiet. */
export const DEFAULT_NOTCH: NotchItemSetting[] = [
  { id: "notices", visible: true },
  { id: "recording", visible: true },
  { id: "agents", visible: true },
  { id: "call", visible: true },
  { id: "timer", visible: true },
  { id: "stopwatch", visible: true },
  { id: "meeting", visible: true },
  { id: "event", visible: true },
  { id: "phone", visible: true },
  { id: "download", visible: true },
  { id: "packages", visible: true },
  { id: "steam", visible: true },
  { id: "printer", visible: true },
  { id: "builds", visible: true },
  { id: "servers", visible: true },
  { id: "integrations", visible: true },
  { id: "media", visible: true },
  { id: "deviceBattery", visible: true },
  { id: "weather", visible: false },
  { id: "battery", visible: false },
  { id: "countdown", visible: false },
  { id: "clock", visible: false },
];

export interface NotchState {
  /** A permission request or a question is waiting. */
  attention: boolean;
  /** Each session's state (empty with the feature off). */
  agents: AgentState[];
  /** The busy agent's project and what it is doing (agentLabelOf). */
  agentLabel?: string | null;
  /** A note from an automation, or unread notifications. */
  notices: boolean;
  /** What the first note waiting is, when it is one of the user's reminders
   *  or an event about to begin (its glyph and colour in the notch). */
  noticeOf?: "reminder" | "event" | null;
  /** The logo of the app whose notification is waiting (`data:` URL), when
   *  that is what the notice is and Windows (or the Start menu) gave one. */
  noticeLogo?: string | null;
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
  /** A call (an app using the microphone or the camera): its name, how long
   *  as the user reads it ("12:34"), and whether the camera is on. */
  call?: { name: string; elapsed: string; video: boolean } | null;
  /** A call ringing (a notification that says so): who, and whether with
   *  video. It comes before the call going on in the same item. */
  ring?: { name: string; video: boolean } | null;
  /** A call missed while ASTRA watched, until the user sees to it: who. */
  missedCall?: { name: string } | null;
  /** The next event from 15 minutes before it, or the one going on: its
   *  title and "en 5 min" / "quedan 20 min" (meetingOf + the catalog). */
  meeting?: { title: string; text: string; live: boolean } | null;
  /** The stopwatch while it runs: how long as the user reads it. */
  stopwatch?: { elapsed: string } | null;
  /** A browser download going on: its name (or "Descargando" until the
   *  browser names it), how much so far as the user reads it ("340 MB"), and
   *  whether it just finished (a short check). */
  download?: { name: string; size: string; done: boolean } | null;
  /** The phone sending or receiving: "Recibiendo del móvil", how much is
   *  done (0–1) and as the user reads it ("45 %"). */
  phone?: { label: string; done: number; text: string; sending: boolean } | null;
  /** Steam downloading or updating a game: its name, cover, how far (0–1)
   *  and the value shown ("38 MB/s", or "37 %" until the speed is known). */
  steam?: { name: string; cover: string | null; done: number; text: string } | null;
  /** The nearest countdown: its name and the days left ("12 d", "¡Hoy!"). */
  countdown?: { name: string; text: string; today: boolean } | null;
  /** The Bluetooth device lowest on battery, under 20 %: its name and level. */
  deviceBattery?: { name: string; percent: number; text: string } | null;
  /** The screen being recorded: how long as the user reads it ("00:42"),
   *  or (`saving`) the file being finished. */
  recording?: { elapsed: string; saving?: boolean } | null;
  /** A parcel's news (a shop's or courier's notification): which, the
   *  carrier's name and the status as worded ("En reparto"). */
  parcel?: Omit<Extract<Activity, { kind: "parcel" }>, "kind"> | null;
  /** Something printing, just printed, or a printer that needs a hand
   *  (state/printer.ts `printerActivity`). */
  printer?: Omit<Extract<Activity, { kind: "printer" }>, "kind"> | null;
  /** A build going on (state/dev.ts `buildActivity`), with «Compilaciones y tests» on. */
  build?: Omit<Extract<Activity, { kind: "dev" }>, "kind"> | null;
  /** The local development servers up (state/dev.ts `serverActivity`), with «Tus servidores» on. */
  server?: Omit<Extract<Activity, { kind: "dev" }>, "kind"> | null;
  /** A live integration (state/live.ts), as worded (liveWords). */
  live?: Omit<Extract<Activity, { kind: "live" }>, "kind"> | null;
}

/** A phone transfer going on (LocalSend), once the phone has accepted: which
 *  way and how much is done (0–1, by bytes). Null otherwise. */
export function phoneProgressOf(
  a: { state: string; bytes?: number; total?: number; waiting?: boolean } | null,
): { sending: boolean; done: number } | null {
  if (!a || (a.state !== "receiving" && a.state !== "sending") || a.waiting) return null;
  const total = a.total ?? 0;
  const done = total > 0 ? Math.min(1, Math.max(0, (a.bytes ?? 0) / total)) : 0;
  return { sending: a.state === "sending", done };
}

/** How wide the closed notch or island rests for `a`: a label between the
 *  glyph and the value (a call's app, a meeting's title) and the line being
 *  sung widen it. */
export function pillWidthOf(a: Activity | null): PillWidth {
  if (!a) return "rest";
  if (a.kind === "media" && a.lyric) return "lyric";
  if (a.kind === "call" || a.kind === "meeting" || a.kind === "download" || a.kind === "phone" || a.kind === "device" || a.kind === "steam" || a.kind === "countdown" || a.kind === "live" || a.kind === "parcel" || a.kind === "printer" || a.kind === "dev") return "label";
  if (a.kind === "agent" && a.label) return "label";
  return "activity";
}

/** What a notch segment (the second or third thing) carries beside its
 *  drawing: a short value that fits ("03:12", "45 %", "21°"), or nothing —
 *  the music (its cover says it), an agent, a note, and what would need a
 *  sentence (a meeting's "quedan 20 min"). */
export function notchSideOf(a: Activity): NotchSide {
  switch (a.kind) {
    case "timer":
    case "stopwatch":
    case "call":
    case "weather":
    case "battery":
    case "phone":
    case "device":
    case "download":
    case "steam":
    case "countdown":
    case "recording":
    case "printer":
    case "dev":
      return "value";
    default:
      return "glyph";
  }
}

/** The app logo for the notice: only when the notice is unread notifications
 *  (no note of ASTRA's own is waiting) — the newest one's app, if its logo is
 *  known. Null: the generic glyph. */
export function noticeLogoOf(notes: number, unread: number, newest: { appId: string } | null | undefined, icon: (appId: string) => string | null): string | null {
  if (notes > 0 || unread <= 0 || !newest) return null;
  return icon(newest.appId) ?? null;
}

/** What the closed notch or island says of the coding agents: the project
 *  of the session that matters most now (working, then failed, then just
 *  finished; the most recent first) and, while it works, what it is at —
 *  "astra · notch.ts". Null when none is doing anything to show. */
export function agentLabelOf(
  sessions: { project: string; state: AgentState; updatedAtMs: number; steps: { kind: string; detail: string }[] }[],
): string | null {
  const rank = (st: AgentState) => (st === "working" || st === "thinking" ? 3 : st === "error" || st === "rateLimited" ? 2 : st === "finished" ? 1 : 0);
  const best = [...sessions].filter((x) => rank(x.state) > 0).sort((a, b) => rank(b.state) - rank(a.state) || b.updatedAtMs - a.updatedAtMs)[0];
  if (!best || !best.project.trim()) return null;
  const last = best.steps[best.steps.length - 1];
  const doing = rank(best.state) === 3 && last && last.kind === "tool" && last.detail.trim() ? last.detail.trim() : "";
  return doing ? `${best.project} · ${doing}` : best.project;
}

/** Elapsed time counting up: "mm:ss", or "h:mm:ss" past an hour (whole seconds gone by). */
export function countUp(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const two = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${two(m)}:${two(s % 60)}` : `${two(m)}:${two(s % 60)}`;
}

/** The call going on: an app (not ASTRA's own dictation) using the camera or
 *  the microphone — the one that has been at it longest; `video` when it
 *  uses the camera. When it started: Windows' record, else when the drop
 *  first saw it (`firstSeen`). */
export function callOf(now: InUse, firstSeen: (name: string) => number | undefined, at: number): { name: string; since: number; video: boolean } | null {
  const calls = new Map<string, { name: string; since: number; video: boolean }>();
  const look = (list: InUse["camera"], video: boolean) => {
    for (const u of list) {
      if (u.own) continue;
      const since = Math.min(u.sinceMs ?? firstSeen(u.name) ?? at, at);
      const known = calls.get(u.name);
      calls.set(u.name, known ? { name: u.name, since: Math.min(known.since, since), video: known.video || video } : { name: u.name, since, video });
    }
  };
  look(now.camera, true);
  look(now.microphone, false);
  let best: { name: string; since: number; video: boolean } | null = null;
  for (const c of calls.values()) if (!best || c.since < best.since) best = c;
  return best;
}

/** How long before an event the pill starts counting down to it. */
export const MEETING_SOON_MS = 15 * 60_000;
/** An event going on gives way to the next one this close to it. */
export const MEETING_NEXT_MS = 5 * 60_000;

/** The meeting the pill shows at `now`: the event going on (and how long is
 *  left), or the next one from 15 minutes before it (how long until it); the
 *  next one wins in its last 5 minutes. All-day events never. Minutes are
 *  rounded up: "en 1 min" until it starts. */
export function meetingOf(events: DayEvent[], now: number): { event: DayEvent; live: boolean; minutes: number } | null {
  const timed = events.filter((e) => !e.allDay);
  const next = timed.filter((e) => e.start > now && e.start - now <= MEETING_SOON_MS).sort((a, b) => a.start - b.start)[0];
  const live = timed.filter((e) => e.start <= now && now < e.end).sort((a, b) => a.end - b.end)[0];
  const mins = (ms: number) => Math.max(1, Math.ceil(ms / 60_000));
  if (next && (!live || next.start - now <= MEETING_NEXT_MS)) return { event: next, live: false, minutes: mins(next.start - now) };
  if (live) return { event: live, live: true, minutes: mins(live.end - now) };
  return null;
}

/** The battery earns its place while it is being used or filled: plugged in
 *  and full (or nearly), there is nothing to say. */
export function batteryShows(b: { percent: number; charging: boolean; onBattery: boolean } | null | undefined): boolean {
  if (!b) return false;
  return b.onBattery || (b.charging && b.percent < 100);
}

/** What the notch shows: the first thing going on (panel/notch.ts's rules). */
export function notchActivity(s: NotchState, items: NotchItemSetting[] = DEFAULT_NOTCH): Activity | null {
  return notchActivities(s, items, 1).primary;
}

/** The items that are always there when shown (a time, the weather, a level,
 *  days left): nothing "starts" for them. With the most recent in the middle
 *  they only fill in when nothing else is going on. */
export const AMBIENT: ReadonlySet<Activity["kind"]> = new Set(["clock", "weather", "battery", "countdown"]);

/** What cannot wait and takes the middle whatever started last: an agent
 *  waiting for an answer, a call ringing, a reminder or an event about to
 *  begin (an alert). */
export function urgentActivity(a: Activity): boolean {
  if (a.kind === "agent") return a.state === "attention";
  if (a.kind === "call") return a.state === "ringing";
  if (a.kind === "notice") return a.of === "reminder" || a.of === "event";
  return false;
}

/** How long something that went away keeps its start: a song changing (the
 *  music pauses a moment) or a download finishing and the next one starting
 *  is the same thing going on, not a new one jumping to the middle. */
export const START_GRACE_MS = 3000;

/** When each thing on show started (by `activityKey`), kept across updates. */
export interface StartTracker {
  /** What is going on now: what is new starts `now`; what stays keeps its
   *  time; what is gone (longer than START_GRACE_MS) is forgotten. Calling
   *  it again with the same keys changes nothing. */
  seen(keys: readonly string[], now: number): ReadonlyMap<string, number>;
}

export interface StartTimes {
  start: number;
  last: number;
}

/** One step of the tracker, pure: `prev` (start and last seen per key) and
 *  what is there `now` → the next times. */
export function trackStarts(prev: ReadonlyMap<string, StartTimes>, keys: readonly string[], now: number): Map<string, StartTimes> {
  const next = new Map<string, StartTimes>();
  for (const k of keys) {
    const was = prev.get(k);
    next.set(k, { start: was ? was.start : now, last: now });
  }
  for (const [k, t] of prev) if (!next.has(k) && now - t.last < START_GRACE_MS) next.set(k, t);
  return next;
}

export function createStartTracker(): StartTracker {
  let times = new Map<string, StartTimes>();
  return {
    seen(keys, now) {
      times = trackStarts(times, keys, now);
      return new Map([...times].filter(([k]) => keys.includes(k)).map(([k, t]) => [k, t.start]));
    },
  };
}

/** Which thing an activity is, for its start time: the item it comes from;
 *  a live integration by its run or deploy too (a new run is a new start). */
export function activityKey(item: NotchItemId | "attention", a: Activity): string {
  return a.kind === "live" ? `${item}:${a.id}` : item;
}

/** The most recent in the middle (Settings › Top, on by default): what the
 *  tracker remembers and the time now. */
export interface RecentFirst {
  tracker: StartTracker;
  now: number;
}

/**
 * What the notch or island shows: the first thing going on in the middle
 * and, up to `max` at once (Settings › Drop, 1–3), the next ones beside it —
 * the island's bubbles, the notch's segments (second on the right, third on
 * the left). An agent waiting for an answer is always first. The clock is
 * never beside: a time does not fit a bubble, and the middle says it when
 * nothing else is on. Never two of a kind.
 *
 * With `recent` (Settings › Top › "Lo más reciente en el centro") the middle
 * is what started last instead of the first in the user's order: what cannot
 * wait (urgentActivity) still comes first, the items that are always there
 * (AMBIENT) only when nothing else is; two that start together go in the
 * user's order. The sides stay in the user's order (the always-there ones
 * after the rest).
 */
export function notchActivities(
  s: NotchState,
  items: NotchItemSetting[] = DEFAULT_NOTCH,
  max: number = NOTCH_MAX.default,
  recent: RecentFirst | null = null,
): { primary: Activity | null; others: Activity[] } {
  const all = entries(s, items);
  let ordered = all;
  if (recent) {
    const starts = recent.tracker.seen(
      all.filter((e) => !AMBIENT.has(e.a.kind)).map((e) => e.key),
      recent.now,
    );
    const urgent = all.filter((e) => urgentActivity(e.a));
    const started = all
      .filter((e) => !urgentActivity(e.a) && !AMBIENT.has(e.a.kind))
      .sort((x, y) => (starts.get(y.key) ?? 0) - (starts.get(x.key) ?? 0) || x.order - y.order);
    const first = urgent[0] ?? started[0] ?? all[0];
    const rest = all.filter((e) => e !== first);
    ordered = first ? [first, ...rest.filter((e) => !AMBIENT.has(e.a.kind)), ...rest.filter((e) => AMBIENT.has(e.a.kind))] : [];
  }
  const primary = ordered[0]?.a ?? null;
  const n = Number.isFinite(max) ? Math.min(NOTCH_MAX.max, Math.max(NOTCH_MAX.min, Math.round(max))) : NOTCH_MAX.default;
  const others: Activity[] = [];
  for (const { a } of ordered.slice(1)) {
    if (others.length >= n - 1) break;
    if (a.kind === "clock" || a.kind === primary?.kind || others.some((o) => o.kind === a.kind)) continue;
    others.push(a);
  }
  return { primary, others };
}

/** One thing going on: what it shows, which thing it is (activityKey) and
 *  its place in the user's order (the agent waiting for an answer: -1). */
interface Entry {
  a: Activity;
  key: string;
  order: number;
}

/** Everything going on, in the user's order, one per item. The meeting and
 *  the event soon are the same thing told two ways: the first of them in the
 *  user's order stands for both. */
function entries(s: NotchState, items: NotchItemSetting[]): Entry[] {
  const out: Entry[] = [];
  if (s.attention || s.agents.some((a) => a === "question" || a === "approval")) {
    const a: Activity = { kind: "agent", state: "attention" };
    out.push({ a, key: activityKey("attention", a), order: -1 });
  }
  items.forEach((item, order) => {
    if (!item.visible) return;
    const a = activityOf(item.id, s);
    if (!a) return;
    // The agent waiting for an answer already stands for the agents.
    if (a.kind === "agent" && out[0]?.a.kind === "agent") return;
    if ((a.kind === "event" || a.kind === "meeting") && out.some((o) => o.a.kind === "event" || o.a.kind === "meeting")) return;
    out.push({ a, key: activityKey(item.id, a), order });
  });
  return out;
}

function activityOf(id: NotchItemId, s: NotchState): Activity | null {
  switch (id) {
    case "notices":
      if (!s.notices) return null;
      if (s.noticeOf) return { kind: "notice", of: s.noticeOf };
      return s.noticeLogo ? { kind: "notice", logo: s.noticeLogo } : { kind: "notice" };
    case "agents": {
      const label = s.agentLabel ? { label: s.agentLabel } : {};
      if (s.agents.some((a) => a === "working" || a === "thinking")) return { kind: "agent", state: "working", ...label };
      if (s.agents.some((a) => a === "error" || a === "rateLimited")) return { kind: "agent", state: "error", ...label };
      if (s.agents.some((a) => a === "finished")) return { kind: "agent", state: "done", ...label };
      return null;
    }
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
    case "call":
      // Ringing first (it cannot wait), then the call going on, then one missed.
      if (s.ring) return { kind: "call", name: s.ring.name, elapsed: "", video: s.ring.video, state: "ringing" };
      if (s.call) return { kind: "call", name: s.call.name, elapsed: s.call.elapsed, video: s.call.video };
      return s.missedCall ? { kind: "call", name: s.missedCall.name, elapsed: "", video: false, state: "missed" } : null;
    case "meeting":
      return s.meeting ? { kind: "meeting", title: s.meeting.title, text: s.meeting.text, live: s.meeting.live } : null;
    case "stopwatch":
      return s.stopwatch ? { kind: "stopwatch", elapsed: s.stopwatch.elapsed } : null;
    case "download":
      return s.download ? { kind: "download", name: s.download.name, size: s.download.size, done: s.download.done } : null;
    case "phone":
      return s.phone ? { kind: "phone", label: s.phone.label, done: s.phone.done, text: s.phone.text, sending: s.phone.sending } : null;
    case "countdown":
      return s.countdown ? { kind: "countdown", name: s.countdown.name, text: s.countdown.text, today: s.countdown.today } : null;
    case "steam":
      return s.steam ? { kind: "steam", name: s.steam.name, cover: s.steam.cover, done: s.steam.done, text: s.steam.text } : null;
    case "printer":
      return s.printer ? { kind: "printer", ...s.printer } : null;
    case "builds":
      return s.build ? { kind: "dev", ...s.build } : null;
    case "servers":
      return s.server ? { kind: "dev", ...s.server } : null;
    case "recording":
      return s.recording ? { kind: "recording", elapsed: s.recording.elapsed, saving: !!s.recording.saving } : null;
    case "integrations":
      return s.live ? { kind: "live", ...s.live } : null;
    case "packages":
      return s.parcel ? { kind: "parcel", ...s.parcel } : null;
    case "deviceBattery":
      return s.deviceBattery ? { kind: "device", name: s.deviceBattery.name, percent: s.deviceBattery.percent, text: s.deviceBattery.text } : null;
    case "clock":
      return { kind: "clock", time: s.time };
  }
}
