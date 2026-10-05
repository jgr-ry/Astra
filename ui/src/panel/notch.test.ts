import { describe, expect, it } from "vitest";
import { DEFAULT_NOTCH, notchActivity, type NotchItemSetting, type NotchState } from "./notch";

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
});
