import { describe, expect, it } from "vitest";
import { HUD_MS, hudOf, hudWidth, nextHud, sampleHud } from "./hud";

describe("quick alerts", () => {
  it("a new one slides in; the same kind again updates in place and stays longer", () => {
    const a = nextHud(null, { kind: "volume", volume: 40, muted: false }, 1000);
    expect(a.seq).toBe(1);
    expect(a.until).toBe(1000 + HUD_MS.volume);
    const b = nextHud(a, { kind: "volume", volume: 44, muted: false }, 1500);
    expect(b.seq).toBe(1);
    expect(b.until).toBe(1500 + HUD_MS.volume);
    expect(b.hud).toEqual({ kind: "volume", volume: 44, muted: false });
    // Another kind: a new alert.
    const c = nextHud(b, { kind: "copied" }, 1600);
    expect(c.seq).toBe(2);
    // The same kind after the last one went: a new one too.
    const d = nextHud(c, { kind: "copied" }, 1600 + HUD_MS.copied + 1);
    expect(d.seq).toBe(3);
  });

  it("another Bluetooth device is another alert", () => {
    const a = nextHud(null, { kind: "bluetooth", name: "AirPods", connected: true }, 0);
    expect(nextHud(a, { kind: "bluetooth", name: "AirPods", connected: false }, 10).seq).toBe(a.seq);
    expect(nextHud(a, { kind: "bluetooth", name: "WH-1000XM4", connected: true }, 10).seq).toBe(a.seq + 1);
  });

  it("each takes its width, and a screenshot gets its thumbnail", () => {
    expect(hudWidth({ kind: "copied" })).toBe("activity");
    expect(hudWidth({ kind: "volume", volume: 1, muted: false })).toBe("label");
    expect(hudOf({ kind: "screenshot", path: "a.png" }, (p) => (p === "a.png" ? "data:x" : null))).toEqual({ kind: "screenshot", thumb: "data:x" });
    expect(hudOf({ kind: "mic", muted: true }, () => null)).toEqual({ kind: "mic", muted: true });
  });

  it("every preview flag has a sample", () => {
    for (const n of ["volume", "mute", "mic", "bt", "shot", "copied"]) expect(sampleHud(n)).not.toBeNull();
    expect(sampleHud("nope")).toBeNull();
    expect(sampleHud(null)).toBeNull();
  });
});
