import { describe, expect, it } from "vitest";
import { batteryShows, DEFAULT_NOTCH, notchActivity, type NotchItemSetting, type NotchState } from "./notch";

const idle: NotchState = { attention: false, agents: [], notices: false, media: null, time: "17:42" };
const playing = { artwork: null, accent: "#fff" };

describe("closed notch", () => {
  it("by default: notes, then agents, then music; the clock is off", () => {
    expect(notchActivity(idle)).toBeNull();
    expect(notchActivity({ ...idle, media: playing })?.kind).toBe("media");
    expect(notchActivity({ ...idle, media: playing, agents: ["working"] })).toEqual({ kind: "agent", state: "working" });
    expect(notchActivity({ ...idle, agents: ["working"], notices: true })).toEqual({ kind: "notice" });
    expect(DEFAULT_NOTCH.find((i) => i.id === "clock")?.visible).toBe(false);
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
});
