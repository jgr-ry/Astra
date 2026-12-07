import { describe, expect, it } from "vitest";
import { DEFAULT_FOCUS_RULES, DEFAULT_IPHONE, DEFAULT_SIRI_ACTIONS, SIRI_ACTIONS, type IphoneBattery, type IphoneReminder } from "../shared/bridge";
import { ISLAND_FRESH_MS, iphoneLow, lowest, MAX_RULES, openReminders, reminderWhen, sameFocus, sampleReminders, todayReminders, withRule } from "./iphone";
import { hudWidth, sampleHud } from "./hud";
import { samplePush } from "./shortcut";

const NOW = 1_800_000_000_000;
const at = (percent: number, charging = false, ago = 60_000): IphoneBattery => ({ percent, charging, at: NOW - ago });

describe("the iPhone's battery in the island", () => {
  it("shows only low, not charging and recent", () => {
    expect(iphoneLow(at(15), 20, NOW)).toEqual({ name: "iPhone", percent: 15 });
    expect(iphoneLow(at(20), 20, NOW)).toEqual({ name: "iPhone", percent: 20 });
    expect(iphoneLow(at(21), 20, NOW)).toBeNull();
    expect(iphoneLow(at(10, true), 20, NOW)).toBeNull();
    expect(iphoneLow(at(10, false, ISLAND_FRESH_MS + 1), 20, NOW)).toBeNull();
    expect(iphoneLow(null, 20, NOW)).toBeNull();
    expect(iphoneLow(at(28), 30, NOW)?.percent).toBe(28);
  });

  it("is the lowest of the devices low on battery", () => {
    expect(lowest([{ name: "Mando", percent: 15 }, { name: "iPhone", percent: 9 }])?.name).toBe("iPhone");
    expect(lowest([{ name: "Mando", percent: 5 }, null])?.name).toBe("Mando");
    expect(lowest([undefined, null])).toBeNull();
  });
});

describe("the Focus table in Settings", () => {
  it("matches names as Rust does", () => {
    expect(sameFocus(" Trabajo ", "trabajo")).toBe(true);
    expect(sameFocus("Atención  plena", "atencion plena")).toBe(true);
    expect(sameFocus("Trabajo", "Dormir")).toBe(false);
  });

  it("adds a new name once, never an empty one, up to the limit", () => {
    const more = withRule(DEFAULT_FOCUS_RULES, { name: " Gimnasio ", action: "night" });
    expect(more.at(-1)).toEqual({ name: "Gimnasio", action: "night" });
    expect(withRule(DEFAULT_FOCUS_RULES, { name: "trabajo", action: "dnd" })).toBe(DEFAULT_FOCUS_RULES);
    expect(withRule(DEFAULT_FOCUS_RULES, { name: "   ", action: "dnd" })).toBe(DEFAULT_FOCUS_RULES);
    const full = Array.from({ length: MAX_RULES }, (_, i) => ({ name: `F${i}`, action: "nothing" as const }));
    expect(withRule(full, { name: "Otro", action: "dnd" })).toBe(full);
    expect(withRule([], { name: "x".repeat(60), action: "dnd" })[0].name).toHaveLength(40);
  });
});

describe("the iPhone's alerts and cards", () => {
  it("have previews and room for their words", () => {
    const focus = sampleHud("focus");
    expect(focus).toEqual({ kind: "iphoneFocus", focus: "Trabajo", on: true, did: "work" });
    expect(hudWidth(focus!)).toBe("lyric");
    expect(hudWidth({ kind: "iphoneFocus", focus: "Personal", on: true, did: "nothing" })).toBe("label");
    expect(sampleHud("iphonelow")).toMatchObject({ kind: "iphoneBattery", low: true, charging: false });
    expect(sampleHud("iphonecharging")).toMatchObject({ kind: "iphoneBattery", low: false, charging: true });
    expect(samplePush("handoff")).toMatchObject({ kind: "link", handoff: true });
    expect(samplePush("handofftext")).toMatchObject({ kind: "text", handoff: true, cut: true });
  });
});

describe("the iPhone's reminders", () => {
  // A fixed local noon, so "today" and "tomorrow" do not depend on when the test runs.
  const noon = new Date(2026, 11, 7, 12, 0).getTime();
  const day = (d: number, h = 0) => new Date(2026, 11, d, h, 0).getTime();
  const r = (title: string, due: number | null, allDay = false, done = false): IphoneReminder => ({ title, due, allDay, list: null, done });

  it("says when each is due", () => {
    expect(reminderWhen(r("a", day(7, 9)), noon)).toBe("overdue");
    expect(reminderWhen(r("a", day(7), true), noon)).toBe("today");
    expect(reminderWhen(r("a", day(6), true), noon)).toBe("overdue");
    expect(reminderWhen(r("a", day(7, 18)), noon)).toBe("today");
    expect(reminderWhen(r("a", day(8, 9)), noon)).toBe("tomorrow");
    expect(reminderWhen(r("a", day(12)), noon)).toBe("later");
    expect(reminderWhen(r("a", null), noon)).toBe("none");
  });

  it("Today lists the open ones due by tonight, then those without a date", () => {
    const list = [r("late", day(6, 9)), r("done", day(7), true, true), r("bread", day(7), true), r("evening", day(7, 20)), r("tomorrow", day(8, 9)), r("whenever", null)];
    expect(todayReminders(list, noon).map((x) => x.title)).toEqual(["late", "bread", "evening", "whenever"]);
    expect(todayReminders(list, noon, 2).map((x) => x.title)).toEqual(["late", "bread"]);
    expect(openReminders(list).map((x) => x.title)).not.toContain("done");
    expect(todayReminders([], noon)).toEqual([]);
  });

  it("has a sample for the preview with one done and one without a date", () => {
    const s = sampleReminders(noon);
    expect(s.some((x) => x.done)).toBe(true);
    expect(s.some((x) => x.due === null)).toBe(true);
  });
});

describe("Siri, the clipboard and notes in the island", () => {
  it("each has a sample and a width", () => {
    for (const name of ["siri", "sirivolume", "iphoneclip", "iphoneclipimage", "iphonenote"]) {
      const h = sampleHud(name);
      expect(h, name).not.toBeNull();
      expect(["label", "lyric", "activity"]).toContain(hudWidth(h!));
    }
    expect(sampleHud("sirivolume")).toEqual({ kind: "siri", action: "volumeSet", value: 40 });
  });

  it("the actions Settings lists are Rust's, recording off by default", () => {
    expect(SIRI_ACTIONS.length).toBe(22);
    expect(new Set(SIRI_ACTIONS).size).toBe(SIRI_ACTIONS.length);
    expect(DEFAULT_SIRI_ACTIONS).not.toContain("recordStart");
    expect(DEFAULT_SIRI_ACTIONS).toContain("lock");
    expect(DEFAULT_IPHONE.siri || DEFAULT_IPHONE.clipboard || DEFAULT_IPHONE.reminders || DEFAULT_IPHONE.notes).toBe(false);
  });
});
