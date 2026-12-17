import { describe, expect, it, vi } from "vitest";
import type { Activity } from "../bodies/bubble/Activity";
import { isNowKind, nowDetailOf, nowKeyOf, timeLeft, type NowSources } from "./nowDetails";

const t = (k: string, a?: Record<string, string | number>) => (a ? `${k}${JSON.stringify(a)}` : k);
const sources = (over: Partial<NowSources> = {}): NowSources => ({
  t,
  bytes: (n) => `${Math.round(n / 1024 ** 2)} MB`,
  percent: (n) => `${n} %`,
  steam: null,
  download: null,
  live: [],
  liveWords: (n) => ({ label: n.title, value: n.detail }),
  parcel: null,
  activityOf: () => null,
  act: { steamDownloads: vi.fn(), files: vi.fn(), openLive: vi.fn(), openParcel: vi.fn(), notifications: vi.fn(), stopRecording: vi.fn(), system: vi.fn() },
  ...over,
});

describe("«En curso»", () => {
  it("opens for what has no page of its own; a live item by its id", () => {
    expect(isNowKind("steam") && isNowKind("recording") && !isNowKind("call")).toBe(true);
    const live: Activity = { kind: "live", id: "gh:1", source: "ci", tone: "running", label: "CI", value: null, news: false };
    expect(nowKeyOf(live)).toBe("live:gh:1");
    expect(nowKeyOf({ kind: "timer", left: "1:00", done: 0.5, paused: false })).toBeNull();
  });

  it("Steam: the bar, what is downloaded, the speed and what is left, and «Ver en Steam»", () => {
    const s = sources({
      steam: { appId: 1, name: "Hades II", progress: 0.5, speed: 10 * 1024 ** 2, bytesDone: 600 * 1024 ** 2, bytesTotal: 1200 * 1024 ** 2, update: false, more: 0, cover: "data:x" },
    });
    const d = nowDetailOf("steam", s)!;
    expect(d.title).toBe("Hades II");
    expect(d.progress).toBe(0.5);
    expect(d.image).toBe("data:x");
    expect(d.facts.map((f) => f.label)).toEqual(["now.steam.done", "now.speed", "now.left"]);
    expect(d.facts[2].value).toBe('steam.minutes{"m":1}');
    d.actions[0].run();
    expect(s.act.steamDownloads).toHaveBeenCalled();
    expect(nowDetailOf("steam", sources())).toBeNull();
  });

  it("a browser download sweeps (no size is known) until it is done", () => {
    const going = nowDetailOf("download", sources({ download: { name: "a.iso", bytes: 1024 ** 2, speed: 1024, count: 1, done: false } }))!;
    expect(going.progress).toBeNull();
    const done = nowDetailOf("download", sources({ download: { name: "a.iso", bytes: 1024 ** 2, speed: 0, count: 1, done: true } }))!;
    expect(done.progress).toBe(1);
    expect(done.ended).toBe(true);
  });

  it("the recording can be stopped there, not while it saves", () => {
    const rec = (saving: boolean): Activity => ({ kind: "recording", elapsed: "0:12", saving });
    expect(nowDetailOf("recording", sources({ activityOf: () => rec(false) }))!.actions[0].tone).toBe("danger");
    expect(nowDetailOf("recording", sources({ activityOf: () => rec(true) }))!.actions).toEqual([]);
  });

  it("says time left like a person", () => {
    expect(timeLeft(20, t)).toBe("now.lessThanMinute");
    expect(timeLeft(3 * 3600 + 20 * 60, t)).toBe('steam.hoursMinutes{"h":3,"m":20}');
    expect(timeLeft(7200, t)).toBe('steam.hours{"h":2}');
  });
});
