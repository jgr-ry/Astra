import { describe, expect, it } from "vitest";
import type { DayEvent, InUse } from "../shared/bridge";
import {
  activityKey,
  agentLabelOf,
  AMBIENT,
  batteryShows,
  callOf,
  countUp,
  createStartTracker,
  DEFAULT_NOTCH,
  meetingOf,
  MEETING_SOON_MS,
  notchActivities,
  notchActivity,
  notchSideOf,
  noticeLogoOf,
  phoneProgressOf,
  pillWidthOf,
  START_GRACE_MS,
  trackStarts,
  urgentActivity,
  type NotchItemSetting,
  type NotchState,
} from "./notch";

const idle: NotchState = { attention: false, agents: [], notices: false, media: null, time: "17:42" };
const playing = { artwork: null, accent: "#fff" };

describe("closed notch", () => {
  it("by default: notes, then agents, then music; the clock is off", () => {
    expect(notchActivity(idle)).toBeNull();
    expect(notchActivity({ ...idle, media: playing })?.kind).toBe("media");
    expect(notchActivity({ ...idle, media: playing, agents: ["working"] })).toEqual({ kind: "agent", state: "working" });
    expect(notchActivity({ ...idle, agents: ["working"], notices: true })).toEqual({ kind: "notice" });
    // A reminder or an event waiting shows as one (its bell, its calendar).
    expect(notchActivity({ ...idle, notices: true, noticeOf: "reminder" })).toEqual({ kind: "notice", of: "reminder" });
    expect(notchActivity({ ...idle, notices: true, noticeOf: null })).toEqual({ kind: "notice" });
    expect(DEFAULT_NOTCH.find((i) => i.id === "clock")?.visible).toBe(false);
  });

  it("a call ringing comes before the call going on, and a missed one shows last, in red", () => {
    const onCall = { name: "Teams", elapsed: "03:12", video: false };
    expect(notchActivity({ ...idle, ring: { name: "Marta", video: true }, call: onCall })).toEqual({ kind: "call", name: "Marta", elapsed: "", video: true, state: "ringing" });
    expect(notchActivity({ ...idle, call: onCall, missedCall: { name: "Pare" } })).toEqual({ kind: "call", ...onCall });
    expect(notchActivity({ ...idle, missedCall: { name: "Pare" } })).toEqual({ kind: "call", name: "Pare", elapsed: "", video: false, state: "missed" });
    // It takes the music's place in the middle (calls come first by default), with its name.
    const both = notchActivities({ ...idle, media: playing, ring: { name: "Marta", video: false } });
    expect(both.primary?.kind).toBe("call");
    expect(both.others.map((o) => o.kind)).toEqual(["media"]);
    expect(pillWidthOf(both.primary)).toBe("label");
  });
  it("steam shows its game with how far it is and takes the label width", () => {
    const st = { name: "Hades II", cover: null, done: 0.37, text: "38 MB/s" };
    const a = notchActivity({ ...idle, steam: st });
    expect(a).toEqual({ kind: "steam", ...st });
    expect(pillWidthOf(a)).toBe("label");
    expect(notchSideOf(a!)).toBe("value");
  });
  it("printing shows the document, its pages and a ring; a problem shows the printer", () => {
    const pr = { state: "printing" as const, label: "factura.pdf", text: "3/12", done: 0.25 };
    const a = notchActivity({ ...idle, printer: pr });
    expect(a).toEqual({ kind: "printer", ...pr });
    expect(pillWidthOf(a)).toBe("label");
    expect(notchSideOf(a!)).toBe("value");
    const hidden: NotchItemSetting[] = DEFAULT_NOTCH.map((n) => (n.id === "printer" ? { ...n, visible: false } : n));
    expect(notchActivity({ ...idle, printer: pr }, hidden)).toBeNull();
  });
  it("follows the user's order, hidden items never show, the clock fills in", () => {
    const mine: NotchItemSetting[] = [
      { id: "media", visible: true },
      { id: "clock", visible: true },
      { id: "agents", visible: false },
      { id: "notices", visible: true },
    ];
    expect(notchActivity({ ...idle, media: playing, notices: true }, mine)?.kind).toBe("media");
    // Nothing playing: the clock (above notes in this order).
    expect(notchActivity({ ...idle, notices: true }, mine)).toEqual({ kind: "clock", time: "17:42" });
    // Agents hidden: a working agent shows nothing of its own.
    expect(notchActivity({ ...idle, agents: ["working"] }, mine)).toEqual({ kind: "clock", time: "17:42" });
  });

  it("an agent waiting for an answer always shows, whatever is hidden", () => {
    const nothing = DEFAULT_NOTCH.map((i) => ({ ...i, visible: false }));
    expect(notchActivity({ ...idle, attention: true }, nothing)).toEqual({ kind: "agent", state: "attention" });
    expect(notchActivity({ ...idle, agents: ["question"] }, nothing)).toEqual({ kind: "agent", state: "attention" });
    expect(notchActivity({ ...idle, media: playing }, nothing)).toBeNull();
  });

  it("the weather and the battery are off by default and show only with something to say", () => {
    const weather = { code: 61, day: true, temp: "14°" };
    const battery = { percent: 64, text: "64 %", charging: false, onBattery: true };
    expect(DEFAULT_NOTCH.filter((i) => i.id === "weather" || i.id === "battery").every((i) => !i.visible)).toBe(true);
    expect(notchActivity({ ...idle, weather, battery })).toBeNull();
    const on = DEFAULT_NOTCH.map((i) => ({ ...i, visible: true }));
    // Something happening still comes first; the weather before the battery, both before the clock.
    expect(notchActivity({ ...idle, weather, battery, media: playing }, on)?.kind).toBe("media");
    expect(notchActivity({ ...idle, weather, battery }, on)).toEqual({ kind: "weather", code: 61, day: true, temp: "14°" });
    expect(notchActivity({ ...idle, battery }, on)).toEqual({ kind: "battery", percent: 64, text: "64 %", charging: false, low: false });
    expect(notchActivity({ ...idle, battery: { ...battery, percent: 12 } }, on)).toMatchObject({ kind: "battery", low: true });
    // Charging counts (not low); plugged in and full says nothing: the clock takes over.
    expect(notchActivity({ ...idle, battery: { ...battery, percent: 12, charging: true, onBattery: false } }, on)).toMatchObject({ kind: "battery", charging: true, low: false });
    expect(notchActivity({ ...idle, battery: { ...battery, percent: 100, onBattery: false } }, on)).toEqual({ kind: "clock", time: "17:42" });
    expect(batteryShows(null)).toBe(false);
    expect(batteryShows({ percent: 100, charging: true, onBattery: false })).toBe(false);
  });

  it("the island splits: the second thing going on gets the side bubble, never the clock, never a twin", () => {
    const timer = { left: "12:04", done: 0.3, paused: false };
    // Music first (the default order puts the timer before it, but a timer is a second thing too).
    const both = notchActivities({ ...idle, media: playing, timer });
    expect(both.primary?.kind).toBe("timer");
    expect(both.others[0]?.kind).toBe("media");
    // One thing: no bubble.
    expect(notchActivities({ ...idle, media: playing }).others).toEqual([]);
    // The clock (on) never rides in the bubble.
    const withClock = DEFAULT_NOTCH.map((i) => (i.id === "clock" ? { ...i, visible: true } : i));
    expect(notchActivities({ ...idle, media: playing }, withClock)).toEqual({ primary: expect.objectContaining({ kind: "media" }), others: [] });
    // Clock first in the user's order, the weather beside it.
    const mine: NotchItemSetting[] = [
      { id: "clock", visible: true },
      { id: "weather", visible: true },
    ];
    const w = notchActivities({ ...idle, weather: { code: 0, day: true, temp: "21°" } }, mine);
    expect(w.primary?.kind).toBe("clock");
    expect(w.others.map((a) => a.kind)).toEqual(["weather"]);
    // An agent waiting for an answer is first; a working agent is not a second agent beside it.
    const a = notchActivities({ ...idle, attention: true, agents: ["working"], media: playing });
    expect(a.primary).toEqual({ kind: "agent", state: "attention" });
    expect(a.others.map((x) => x.kind)).toEqual(["media"]);
    // The old single answer is the first of the two.
    expect(notchActivity({ ...idle, media: playing, timer })).toEqual(both.primary);
  });

  it("shows up to N things at once (Settings, 1–3): the first in the pill, the rest in bubbles", () => {
    const timer = { left: "12:04", done: 0.3, paused: false };
    const busy: NotchState = { ...idle, media: playing, timer, agents: ["working"], notices: true };
    // Notices, agents, timer, music: four things going on.
    expect(notchActivities(busy, DEFAULT_NOTCH, 1)).toEqual({ primary: { kind: "notice" }, others: [] });
    expect(notchActivities(busy, DEFAULT_NOTCH, 2).others.map((a) => a.kind)).toEqual(["agent"]);
    expect(notchActivities(busy, DEFAULT_NOTCH, 3).others.map((a) => a.kind)).toEqual(["agent", "timer"]);
    // The default is two; out of range is brought back in.
    expect(notchActivities(busy).others).toHaveLength(1);
    expect(notchActivities(busy, DEFAULT_NOTCH, 9).others).toHaveLength(2);
    expect(notchActivities(busy, DEFAULT_NOTCH, 0).others).toHaveLength(0);
    expect(notchActivities(busy, DEFAULT_NOTCH, Number.NaN).others).toHaveLength(1);
    // Fewer things than room: only those.
    expect(notchActivities({ ...idle, media: playing, timer }, DEFAULT_NOTCH, 3).others.map((a) => a.kind)).toEqual(["media"]);
    // The clock never takes a bubble, even with room for it.
    const withClock = DEFAULT_NOTCH.map((i) => ({ ...i, visible: true }));
    expect(notchActivities({ ...idle, timer }, withClock, 3).others).toEqual([]);
  });

  it("a call, a meeting and the stopwatch are on by default, in Rust's order", () => {
    expect(DEFAULT_NOTCH.map((i) => i.id)).toEqual([
      "notices",
      "recording",
      "agents",
      "call",
      "timer",
      "stopwatch",
      "meeting",
      "event",
      "phone",
      "download",
      "packages",
      "steam",
      "printer",
      "builds",
      "servers",
      "integrations",
      "media",
      "deviceBattery",
      "weather",
      "battery",
      "countdown",
      "clock",
    ]);
    for (const id of ["call", "meeting", "stopwatch"]) expect(DEFAULT_NOTCH.find((i) => i.id === id)?.visible).toBe(true);
    const call = { name: "Discord", elapsed: "12:34", video: false };
    const meeting = { title: "Daily", text: "en 5 min", live: false };
    const stopwatch = { elapsed: "03:12" };
    expect(notchActivity({ ...idle, call })).toEqual({ kind: "call", name: "Discord", elapsed: "12:34", video: false });
    expect(notchActivity({ ...idle, meeting })).toEqual({ kind: "meeting", title: "Daily", text: "en 5 min", live: false });
    expect(notchActivity({ ...idle, stopwatch })).toEqual({ kind: "stopwatch", elapsed: "03:12" });
    // A call comes before the music and the stopwatch; three at once on the island.
    const all = notchActivities({ ...idle, call, stopwatch, media: playing }, DEFAULT_NOTCH, 3);
    expect([all.primary?.kind, ...all.others.map((a) => a.kind)]).toEqual(["call", "stopwatch", "media"]);
    // Hidden, they never show.
    const off = DEFAULT_NOTCH.map((i) => (i.id === "call" ? { ...i, visible: false } : i));
    expect(notchActivity({ ...idle, call }, off)).toBeNull();
  });

  it("the meeting and the event soon are one thing: the first of them in the user's order", () => {
    const meeting = { title: "Daily", text: "en 5 min", live: false };
    const event = { soon: "5 min" };
    const both = notchActivities({ ...idle, meeting, event }, DEFAULT_NOTCH, 3);
    expect(both.primary?.kind).toBe("meeting");
    expect(both.others).toEqual([]);
    const eventFirst: NotchItemSetting[] = [
      { id: "event", visible: true },
      { id: "meeting", visible: true },
    ];
    expect(notchActivities({ ...idle, meeting, event }, eventFirst, 3)).toEqual({ primary: { kind: "event", soon: "5 min" }, others: [] });
    // With the event soon hidden, the meeting alone.
    const noEvent = DEFAULT_NOTCH.map((i) => (i.id === "event" ? { ...i, visible: false } : i));
    expect(notchActivity({ ...idle, event }, noEvent)).toBeNull();
  });
});

describe("what goes on", () => {
  it("the pill rests wider for a label (a call, a meeting) or a sung line", () => {
    expect(pillWidthOf(null)).toBe("rest");
    expect(pillWidthOf({ kind: "timer", left: "1:00", done: 0, paused: false })).toBe("activity");
    expect(pillWidthOf({ kind: "media", artwork: null, playing: true, accent: "#fff" })).toBe("activity");
    expect(pillWidthOf({ kind: "media", artwork: null, playing: true, accent: "#fff", lyric: "la la" })).toBe("lyric");
    expect(pillWidthOf({ kind: "call", name: "Discord", elapsed: "00:10", video: false })).toBe("label");
    expect(pillWidthOf({ kind: "meeting", title: "Daily", text: "en 5 min", live: false })).toBe("label");
    expect(pillWidthOf({ kind: "stopwatch", elapsed: "00:10" })).toBe("activity");
  });

  it("counts up in minutes and seconds, hours past an hour", () => {
    expect(countUp(0)).toBe("00:00");
    expect(countUp(999)).toBe("00:00");
    expect(countUp(75_000)).toBe("01:15");
    expect(countUp(3_600_000 + 61_000)).toBe("1:01:01");
    expect(countUp(-5_000)).toBe("00:00");
  });

  const app = (name: string, o: Partial<InUse["camera"][number]> = {}) => ({ name, exe: null, package: null, ...o });
  it("a call is an app using the microphone or the camera, never ASTRA's own dictation", () => {
    const at = 1_000_000;
    const none = () => undefined;
    expect(callOf({ camera: [], microphone: [] }, none, at)).toBeNull();
    // Only ASTRA dictating: no call.
    expect(callOf({ camera: [], microphone: [app("ASTRA", { own: true, sinceMs: 1 })] }, none, at)).toBeNull();
    // Windows says when it started.
    expect(callOf({ camera: [], microphone: [app("Discord", { sinceMs: at - 60_000 })] }, none, at)).toEqual({ name: "Discord", since: at - 60_000, video: false });
    // With the camera too: a video call, one entry.
    expect(callOf({ camera: [app("Teams", { sinceMs: at - 5_000 })], microphone: [app("Teams", { sinceMs: at - 9_000 })] }, none, at)).toEqual({
      name: "Teams",
      since: at - 9_000,
      video: true,
    });
    // Two apps: the one at it longest.
    const two: InUse = { camera: [], microphone: [app("Chrome", { sinceMs: at - 1_000 }), app("Zoom", { sinceMs: at - 90_000 })] };
    expect(callOf(two, none, at)?.name).toBe("Zoom");
    // Linux (no start): from when the drop first saw it, else now.
    const seen = (n: string) => (n === "firefox" ? at - 30_000 : undefined);
    expect(callOf({ camera: [], microphone: [app("firefox")] }, seen, at)?.since).toBe(at - 30_000);
    expect(callOf({ camera: [], microphone: [app("obs")] }, seen, at)?.since).toBe(at);
    // A start in the future (a clock set back) is now.
    expect(callOf({ camera: [], microphone: [app("Discord", { sinceMs: at + 10_000 })] }, none, at)?.since).toBe(at);
  });

  const ev = (uid: string, start: number, end: number, allDay = false): DayEvent => ({ uid, title: uid, location: null, start, end, allDay, calendar: "Trabajo" });
  it("the meeting: from 15 minutes before it, then the time left in it", () => {
    const MIN = 60_000;
    const t = 100 * MIN;
    const daily = ev("Daily", t + 10 * MIN, t + 25 * MIN);
    // Too far ahead: nothing.
    expect(meetingOf([daily], t - 10 * MIN)).toBeNull();
    // 15 minutes before: counting down, rounded up.
    expect(meetingOf([daily], daily.start - MEETING_SOON_MS)).toEqual({ event: daily, live: false, minutes: 15 });
    expect(meetingOf([daily], daily.start - 30_000)).toEqual({ event: daily, live: false, minutes: 1 });
    // Going on: the time left.
    expect(meetingOf([daily], daily.start)).toEqual({ event: daily, live: true, minutes: 15 });
    expect(meetingOf([daily], daily.end - 1)).toEqual({ event: daily, live: true, minutes: 1 });
    expect(meetingOf([daily], daily.end)).toBeNull();
    // All-day events never.
    expect(meetingOf([ev("Holiday", t, t + 1440 * MIN, true)], t + MIN)).toBeNull();
    // One going on and the next soon: the one going on, until the next is 5 minutes away.
    const next = ev("Review", daily.end + 2 * MIN, daily.end + 60 * MIN);
    expect(meetingOf([daily, next], next.start - 10 * MIN)?.event.uid).toBe("Daily");
    expect(meetingOf([daily, next], next.start - 5 * MIN)).toEqual({ event: next, live: false, minutes: 5 });
    // Two going on: the one ending first.
    const long = ev("Workshop", t, t + 120 * MIN);
    expect(meetingOf([long, daily], daily.start + MIN)?.event.uid).toBe("Daily");
  });
});

describe("in progress (M-5)", () => {
  const download = { name: "ubuntu.iso", size: "340 MB", done: false };
  const phone = { label: "Recibiendo del móvil", done: 0.45, text: "45 %", sending: false };
  const deviceBattery = { name: "Mando", percent: 15, text: "15 %" };

  it("a download, the phone and a device low on battery are on by default and show only while going on", () => {
    for (const id of ["download", "phone", "deviceBattery"]) expect(DEFAULT_NOTCH.find((i) => i.id === id)?.visible).toBe(true);
    expect(notchActivity(idle)).toBeNull();
    expect(notchActivity({ ...idle, download })).toEqual({ kind: "download", name: "ubuntu.iso", size: "340 MB", done: false });
    expect(notchActivity({ ...idle, phone })).toEqual({ kind: "phone", label: "Recibiendo del móvil", done: 0.45, text: "45 %", sending: false });
    expect(notchActivity({ ...idle, deviceBattery })).toEqual({ kind: "device", name: "Mando", percent: 15, text: "15 %" });
    // A finished download keeps its place for its check.
    expect(notchActivity({ ...idle, download: { ...download, done: true } })).toMatchObject({ kind: "download", done: true });
  });

  it("they come after the meeting and before the music; the device's battery after the music", () => {
    const all = notchActivities({ ...idle, download, phone, deviceBattery, media: playing }, DEFAULT_NOTCH, 3);
    expect([all.primary?.kind, ...all.others.map((a) => a.kind)]).toEqual(["phone", "download", "media"]);
    const two = notchActivities({ ...idle, deviceBattery, media: playing }, DEFAULT_NOTCH, 2);
    expect([two.primary?.kind, ...two.others.map((a) => a.kind)]).toEqual(["media", "device"]);
    // Hidden, never.
    const off = DEFAULT_NOTCH.map((i) => (["download", "phone", "deviceBattery"].includes(i.id) ? { ...i, visible: false } : i));
    expect(notchActivity({ ...idle, download, phone, deviceBattery }, off)).toBeNull();
  });

  it("a live integration shows after a download and before the music, while there is something", () => {
    const live = { id: "ci:1", source: "ci" as const, tone: "running" as const, label: "Astra · CI", value: null, news: false };
    expect(DEFAULT_NOTCH.find((i) => i.id === "integrations")?.visible).toBe(true);
    expect(notchActivity({ ...idle, live })).toEqual({ kind: "live", ...live });
    const all = notchActivities({ ...idle, download, live, media: playing }, DEFAULT_NOTCH, 3);
    expect([all.primary?.kind, ...all.others.map((a) => a.kind)]).toEqual(["download", "live", "media"]);
    expect(pillWidthOf({ kind: "live", ...live })).toBe("label");
    const off = DEFAULT_NOTCH.map((i) => (i.id === "integrations" ? { ...i, visible: false } : i));
    expect(notchActivity({ ...idle, live }, off)).toBeNull();
  });

  it("each has a label: the pill rests wider", () => {
    expect(pillWidthOf({ kind: "download", ...download })).toBe("label");
    expect(pillWidthOf({ kind: "phone", ...phone })).toBe("label");
    expect(pillWidthOf({ kind: "device", ...deviceBattery })).toBe("label");
  });

  it("the phone's progress: only once the phone is moving bytes", () => {
    expect(phoneProgressOf(null)).toBeNull();
    expect(phoneProgressOf({ state: "offer" })).toBeNull();
    expect(phoneProgressOf({ state: "received" })).toBeNull();
    // Waiting for the phone to accept: not yet.
    expect(phoneProgressOf({ state: "sending", bytes: 0, total: 9, waiting: true })).toBeNull();
    expect(phoneProgressOf({ state: "receiving", bytes: 45, total: 100 })).toEqual({ sending: false, done: 0.45 });
    expect(phoneProgressOf({ state: "sending", bytes: 9, total: 9, waiting: false })).toEqual({ sending: true, done: 1 });
    // No size known (empty files): zero, never NaN.
    expect(phoneProgressOf({ state: "receiving", bytes: 0, total: 0 })).toEqual({ sending: false, done: 0 });
  });
});

describe("notch segments and the notice's logo", () => {
  it("a segment carries a short value only where one fits", () => {
    expect(notchSideOf({ kind: "stopwatch", elapsed: "03:12" })).toBe("value");
    expect(notchSideOf({ kind: "timer", left: "12:04", done: 0.3, paused: false })).toBe("value");
    expect(notchSideOf({ kind: "call", name: "Teams", elapsed: "12:34", video: false })).toBe("value");
    expect(notchSideOf({ kind: "media", artwork: null, playing: true, accent: "#fff" })).toBe("glyph");
    expect(notchSideOf({ kind: "meeting", title: "Diseño", text: "quedan 20 min", live: true })).toBe("glyph");
    expect(notchSideOf({ kind: "notice" })).toBe("glyph");
  });

  it("the notice wears the app's logo for unread notifications, never for a note of ASTRA's", () => {
    const icon = (id: string) => (id === "WhatsApp" ? "data:image/png;base64,AA" : null);
    expect(noticeLogoOf(0, 2, { appId: "WhatsApp" }, icon)).toBe("data:image/png;base64,AA");
    // No logo known: the generic glyph.
    expect(noticeLogoOf(0, 1, { appId: "Teams" }, icon)).toBeNull();
    // A note of ASTRA's own is what the notice is: no app logo.
    expect(noticeLogoOf(1, 2, { appId: "WhatsApp" }, icon)).toBeNull();
    // Nothing unread, or nothing in the list.
    expect(noticeLogoOf(0, 0, { appId: "WhatsApp" }, icon)).toBeNull();
    expect(noticeLogoOf(0, 1, undefined, icon)).toBeNull();

    expect(notchActivity({ ...idle, notices: true, noticeLogo: "data:x" })).toEqual({ kind: "notice", logo: "data:x" });
    expect(notchActivity({ ...idle, notices: true, noticeLogo: null })).toEqual({ kind: "notice" });
    // A reminder's or an event's own drawing wins.
    expect(notchActivity({ ...idle, notices: true, noticeOf: "reminder", noticeLogo: "data:x" })).toEqual({ kind: "notice", of: "reminder" });
  });
});

describe("the screen being recorded", () => {
  it("shows first after the notes, with how long, and its value fits a segment", () => {
    const recording = { elapsed: "00:42" };
    expect(notchActivity({ ...idle, recording, media: playing })).toEqual({ kind: "recording", elapsed: "00:42", saving: false });
    expect(notchActivity({ ...idle, recording: { elapsed: "01:03", saving: true } })).toEqual({ kind: "recording", elapsed: "01:03", saving: true });
    // A note waiting comes first; the recording beside it.
    const both = notchActivities({ ...idle, notices: true, recording }, DEFAULT_NOTCH, 2);
    expect([both.primary?.kind, ...both.others.map((a) => a.kind)]).toEqual(["notice", "recording"]);
    expect(notchSideOf({ kind: "recording", elapsed: "00:42", saving: false })).toBe("value");
    expect(pillWidthOf({ kind: "recording", elapsed: "00:42", saving: false })).toBe("activity");
    // Hidden by the user: never.
    const off = DEFAULT_NOTCH.map((i) => (i.id === "recording" ? { ...i, visible: false } : i));
    expect(notchActivity({ ...idle, recording }, off)).toBeNull();
  });
});

describe("what the closed pill says of the agents", () => {
  const step = (detail: string, kind = "tool") => ({ kind, detail });
  it("names the busy project and what it is at", () => {
    const sessions = [
      { project: "web", state: "finished" as const, updatedAtMs: 50, steps: [step("index.html")] },
      { project: "astra", state: "working" as const, updatedAtMs: 10, steps: [step("arregla el bug", "prompt"), step("notch.ts")] },
    ];
    expect(agentLabelOf(sessions)).toBe("astra · notch.ts");
    // Thinking (its last step is the prompt): the project alone.
    expect(agentLabelOf([{ project: "astra", state: "thinking", updatedAtMs: 1, steps: [step("hola", "prompt")] }])).toBe("astra");
    // Finished or failed: the project, without the old step.
    expect(agentLabelOf([sessions[0]])).toBe("web");
    // Nothing going on, or no project name: no label (the glyph alone).
    expect(agentLabelOf([{ project: "astra", state: "idle", updatedAtMs: 1, steps: [] }])).toBeNull();
    expect(agentLabelOf([{ project: " ", state: "working", updatedAtMs: 1, steps: [] }])).toBeNull();
  });

  it("widens the pill for it", () => {
    const a = notchActivity({ ...idle, agents: ["working"], agentLabel: "astra · notch.ts" });
    expect(a).toEqual({ kind: "agent", state: "working", label: "astra · notch.ts" });
    expect(pillWidthOf(a)).toBe("label");
    expect(pillWidthOf({ kind: "agent", state: "working" })).toBe("activity");
  });
});

describe("parcels in the notch", () => {
  it("shows the carrier and the status, with a label's room, only when on", () => {
    const parcel = { id: 7, carrier: "correos" as const, status: "out" as const, label: "Correos", text: "En reparto" };
    const s = { attention: false, agents: [], notices: false, media: null, time: "10:00", parcel };
    const a = notchActivity(s);
    expect(a).toEqual({ kind: "parcel", ...parcel });
    expect(pillWidthOf(a)).toBe("label");
    expect(notchActivity(s, DEFAULT_NOTCH.map((i) => (i.id === "packages" ? { ...i, visible: false } : i)))).toBeNull();
  });
});

describe("the most recent in the middle", () => {
  const timer = { left: "12:00", done: 0.1, paused: false };
  const download = { name: "foto.zip", size: "3 MB", done: false };
  const weather = { code: 0, day: true, temp: "21°" };
  const all = DEFAULT_NOTCH.map((i) => ({ ...i, visible: true }));
  /** One island over time: each call is a moment, with its own tracker. */
  const island = (items: NotchItemSetting[] = DEFAULT_NOTCH, max = 3) => {
    const tracker = createStartTracker();
    return (s: NotchState, now: number) => notchActivities(s, items, max, { tracker, now });
  };
  const kinds = (r: { primary: { kind: string } | null; others: { kind: string }[] }) => [r.primary?.kind ?? null, ...r.others.map((o) => o.kind)];

  it("the tracker: first seen is the start, kept while it stays, forgotten when it goes", () => {
    let t = trackStarts(new Map(), ["media"], 1000);
    expect(t.get("media")).toEqual({ start: 1000, last: 1000 });
    t = trackStarts(t, ["media", "timer"], 5000);
    expect(t.get("media")!.start).toBe(1000);
    expect(t.get("timer")!.start).toBe(5000);
    // Gone for a moment: kept (a song changing), then forgotten.
    t = trackStarts(t, ["timer"], 6000);
    expect(t.get("media")!.start).toBe(1000);
    t = trackStarts(t, ["timer"], 5000 + START_GRACE_MS + 1);
    expect(t.has("media")).toBe(false);
    // Back after that: a new start.
    t = trackStarts(t, ["timer", "media"], 20_000);
    expect(t.get("media")!.start).toBe(20_000);
    expect(t.get("timer")!.start).toBe(5000);
  });

  it("the tracker answers the same for the same moment (no jump when asked twice)", () => {
    const tr = createStartTracker();
    const a = tr.seen(["media"], 100);
    const b = tr.seen(["media"], 100);
    expect([...a]).toEqual([...b]);
    expect(tr.seen(["media", "timer"], 200).get("media")).toBe(100);
    // Only what is there now is answered.
    expect([...tr.seen(["timer"], 300).keys()]).toEqual(["timer"]);
  });

  it("what started last takes the middle; the rest keep the user's order beside it", () => {
    const at = island();
    expect(at({ ...idle, media: playing }, 0).primary?.kind).toBe("media");
    // A timer starts after the music: it goes in the middle, the music to the side.
    expect(kinds(at({ ...idle, media: playing, timer }, 1000))).toEqual(["timer", "media"]);
    // A download starts later still.
    expect(kinds(at({ ...idle, media: playing, timer, download }, 2000))).toEqual(["download", "timer", "media"]);
    // It finishes and goes: the timer (the most recent of what is left) comes back.
    expect(kinds(at({ ...idle, media: playing, timer }, 2000 + START_GRACE_MS + 10))).toEqual(["timer", "media"]);
  });

  it("without it, the user's order decides (as before)", () => {
    // The default order puts the timer before the music: the timer wins
    // even when the music started after it…
    expect(kinds(notchActivities({ ...idle, media: playing, timer }, DEFAULT_NOTCH, 3, null))).toEqual(["timer", "media"]);
    // …unless the most recent goes in the middle.
    const tracker = createStartTracker();
    notchActivities({ ...idle, timer }, DEFAULT_NOTCH, 3, { tracker, now: 0 });
    expect(kinds(notchActivities({ ...idle, media: playing, timer }, DEFAULT_NOTCH, 3, { tracker, now: 500 }))).toEqual(["media", "timer"]);
  });

  it("two that start in the same moment go in the user's order, every time", () => {
    for (let i = 0; i < 3; i++) {
      const at = island();
      const r = at({ ...idle, media: playing, timer, download }, 42);
      // Default order: timer, download, then the music.
      expect(kinds(r)).toEqual(["timer", "download", "media"]);
      // Asked again a second later with nothing new: the same.
      expect(kinds(at({ ...idle, media: playing, timer, download }, 1042))).toEqual(["timer", "download", "media"]);
    }
    // In the user's own order.
    const mine: NotchItemSetting[] = [
      { id: "media", visible: true },
      { id: "download", visible: true },
      { id: "timer", visible: true },
    ];
    expect(kinds(island(mine)({ ...idle, media: playing, timer, download }, 0))).toEqual(["media", "download", "timer"]);
  });

  it("what cannot wait still wins: an agent asking, a call ringing, a reminder", () => {
    const at = island(all);
    at({ ...idle, agents: ["working"] }, 0);
    expect(at({ ...idle, attention: true, media: playing }, 1000).primary).toEqual({ kind: "agent", state: "attention" });
    const ringing = at({ ...idle, media: playing, timer, ring: { name: "Marta", video: false } }, 2000);
    expect(ringing.primary).toMatchObject({ kind: "call", state: "ringing" });
    // Something starting after the ring does not take its place.
    expect(at({ ...idle, media: playing, timer, download, ring: { name: "Marta", video: false } }, 3000).primary?.kind).toBe("call");
    // Answered: the call going on keeps its start (when it rang), so the download, newer, goes first.
    const answered = at({ ...idle, media: playing, timer, download, call: { name: "Teams", elapsed: "00:03", video: false } }, 4000);
    expect(answered.primary?.kind).toBe("download");
    // A reminder is an alert; unread notifications are not.
    const tr = createStartTracker();
    notchActivities({ ...idle, timer }, all, 3, { tracker: tr, now: 0 });
    expect(notchActivities({ ...idle, timer, notices: true, noticeOf: "reminder" }, all, 3, { tracker: tr, now: 10 }).primary).toEqual({ kind: "notice", of: "reminder" });
    const tr2 = createStartTracker();
    notchActivities({ ...idle, timer }, all, 3, { tracker: tr2, now: 0 });
    expect(notchActivities({ ...idle, timer, notices: true }, all, 3, { tracker: tr2, now: 10 }).primary).toEqual({ kind: "notice" });
    expect(urgentActivity({ kind: "notice" })).toBe(false);
    expect(urgentActivity({ kind: "call", name: "x", elapsed: "", video: false, state: "missed" })).toBe(false);
  });

  it("the clock, the weather, the battery and a countdown never start: they fill in last", () => {
    expect([...AMBIENT].sort()).toEqual(["battery", "clock", "countdown", "weather"]);
    const mine: NotchItemSetting[] = [
      { id: "weather", visible: true },
      { id: "clock", visible: true },
      { id: "media", visible: true },
      { id: "timer", visible: true },
    ];
    const at = island(mine);
    // Alone, the weather (first in the user's order) is in the middle.
    expect(at({ ...idle, weather }, 0).primary?.kind).toBe("weather");
    // Music starts: the music in the middle; the weather beside it, never the clock.
    expect(kinds(at({ ...idle, weather, media: playing }, 1000))).toEqual(["media", "weather"]);
    // The weather coming later (it was loading) does not count as a start.
    const at2 = island(mine);
    at2({ ...idle, media: playing }, 0);
    expect(at2({ ...idle, media: playing, weather }, 5000).primary?.kind).toBe("media");
    // The sides put what is going on before what is always there.
    expect(kinds(at({ ...idle, weather, media: playing, timer }, 2000))).toEqual(["timer", "media", "weather"]);
  });

  it("a new run of a live integration is a new start", () => {
    const run = (id: string) => ({ id, source: "ci" as const, tone: "running" as const, label: "CI", value: null, news: false });
    expect(activityKey("integrations", { kind: "live", ...run("a") })).toBe("integrations:a");
    expect(activityKey("timer", { kind: "timer", left: "1", done: 0, paused: false })).toBe("timer");
    const at = island(all);
    at({ ...idle, live: run("a") }, 0);
    expect(at({ ...idle, live: run("a"), timer }, 1000).primary?.kind).toBe("timer");
    expect(at({ ...idle, live: run("b"), timer }, 2000).primary?.kind).toBe("live");
  });

  it("with one at a time, the most recent is the only thing shown", () => {
    const at = island(DEFAULT_NOTCH, 1);
    at({ ...idle, timer }, 0);
    expect(kinds(at({ ...idle, timer, media: playing }, 100))).toEqual(["media"]);
    expect(kinds(at(idle, 200))).toEqual([null]);
  });
});
