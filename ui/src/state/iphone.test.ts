import { describe, expect, it } from "vitest";
import { DEFAULT_FOCUS_RULES, type IphoneBattery } from "../shared/bridge";
import { ISLAND_FRESH_MS, iphoneLow, lowest, MAX_RULES, sameFocus, withRule } from "./iphone";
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
