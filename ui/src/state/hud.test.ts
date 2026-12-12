import { describe, expect, it } from "vitest";
import { HUD_LEAVE_MS, HUD_MS, hudOf, hudWidth, nextHud, ROUTE_MS, sampleHud, undoableRoute } from "./hud";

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

  it("the latest replaces the one on show; a lock key or an output switched again updates in place", () => {
    const caps = nextHud(null, { kind: "lockKey", key: "caps", on: true }, 0);
    expect(caps.until).toBe(HUD_MS.lockKey);
    expect(HUD_MS.lockKey).toBeLessThanOrEqual(1600);
    // Caps Lock off again while on show: the same alert, its time starting again.
    const off = nextHud(caps, { kind: "lockKey", key: "caps", on: false }, 500);
    expect(off.seq).toBe(caps.seq);
    expect(off.hud).toEqual({ kind: "lockKey", key: "caps", on: false });
    // Num Lock now: another alert, replacing it.
    const num = nextHud(off, { kind: "lockKey", key: "num", on: true }, 600);
    expect(num.seq).toBe(caps.seq + 1);
    // Do not disturb, then another output: each replaces the last.
    const dnd = nextHud(num, { kind: "doNotDisturb", on: true }, 700);
    expect(dnd.seq).toBe(num.seq + 1);
    const out = nextHud(dnd, { kind: "output", name: "AirPods Pro" }, 800);
    expect(out.seq).toBe(dnd.seq + 1);
    expect(nextHud(out, { kind: "output", name: "Altavoces (Realtek(R) Audio)" }, 900).seq).toBe(out.seq + 1);
  });

  it("each takes its width, and a screenshot gets its thumbnail", () => {
    expect(hudWidth({ kind: "output", name: "AirPods" })).toBe("lyric");
    expect(hudWidth({ kind: "lockKey", key: "caps", on: true })).toBe("label");
    expect(hudWidth({ kind: "doNotDisturb", on: false })).toBe("label");
    expect(hudWidth({ kind: "copied" })).toBe("activity");
    expect(hudWidth({ kind: "volume", volume: 1, muted: false })).toBe("label");
    expect(hudOf({ kind: "screenshot", path: "a.png" }, (p) => (p === "a.png" ? "data:x" : null))).toEqual({ kind: "screenshot", thumb: "data:x" });
    expect(hudOf({ kind: "mic", muted: true }, () => null)).toEqual({ kind: "mic", muted: true });
  });

  it("the internet gone, back and the VPN: each its own alert, as wide as its name needs", () => {
    const off = nextHud(null, { kind: "offline" }, 0);
    expect(off.until).toBe(HUD_MS.offline);
    // Back while "gone" is still on show: a new alert springs in over it.
    const back = nextHud(off, { kind: "online", wifi: "Casa" }, 500);
    expect(back.seq).toBe(off.seq + 1);
    const vpn = nextHud(back, { kind: "vpn", on: true, name: "Trabajo" }, 600);
    expect(vpn.seq).toBe(back.seq + 1);
    // Off right after on: the same alert, in place.
    expect(nextHud(vpn, { kind: "vpn", on: false, name: "Trabajo" }, 700).seq).toBe(vpn.seq);
    expect(hudWidth({ kind: "offline" })).toBe("lyric");
    expect(hudWidth({ kind: "online", wifi: "MOVISTAR_8C21" })).toBe("lyric");
    expect(hudWidth({ kind: "online", wifi: null })).toBe("label");
    expect(hudWidth({ kind: "vpn", on: true, name: null })).toBe("label");
    expect(hudOf({ kind: "online", wifi: null }, () => null)).toEqual({ kind: "online", wifi: null });
  });

  it("every preview flag has a sample", () => {
    for (const n of ["volume", "mute", "mic", "bt", "output", "caps", "num", "dnd", "shot", "copied", "offline", "online", "vpn", "vpnoff"]) expect(sampleHud(n)).not.toBeNull();
    // Every flag the hand-merged list documents (the iPhone's, the AirPods', «Hola de nuevo»).
    for (const n of ["airpods", "airpods-max", "airpods-old", "airpods-low", "focus", "focusdnd", "focusoff", "iphonelow", "iphonecharging", "siri", "sirivolume", "iphoneclip", "iphoneclipimage", "iphonenote", "route", "routeback", "loud", "loudlow", "left", "welcome", "welcome-quiet", "welcome-noname"]) {
      const h = sampleHud(n);
      expect(h, n).not.toBeNull();
      expect(HUD_MS[h!.kind], n).toBeGreaterThan(0);
    }
    expect(sampleHud("nope")).toBeNull();
    expect(sampleHud(null)).toBeNull();
  });

  it("«Sonido en tus AirPods» is undoable while it shows; the way back is not", () => {
    const route = sampleHud("route")!;
    const shown = nextHud(null, route, 1000);
    expect(shown.until).toBe(1000 + ROUTE_MS);
    expect(undoableRoute(shown, 1000 + ROUTE_MS - 1)).toBe(true);
    expect(undoableRoute(shown, 1000 + ROUTE_MS)).toBe(false);
    expect(undoableRoute(null, 0)).toBe(false);
    // Undone: «Sonido de vuelta en …» replaces it (a new alert), not undoable.
    const back = nextHud(shown, sampleHud("routeback")!, 3000);
    expect(back.seq).toBe(shown.seq + 1);
    expect(undoableRoute(back, 3001)).toBe(false);
    // Another alert on show (the volume): a tap opens as usual.
    expect(undoableRoute(nextHud(shown, { kind: "volume", volume: 30, muted: false }, 2000), 2001)).toBe(false);
  });

  it("the smarter AirPods' alerts are wide and stay long enough to read", () => {
    for (const k of ["route", "routeback", "loud", "loudlow", "left"]) {
      const h = sampleHud(k)!;
      expect(h.kind.startsWith("airpods")).toBe(true);
      expect(hudWidth(h)).toBe("lyric");
      expect(HUD_MS[h.kind]).toBeGreaterThanOrEqual(4000);
    }
    expect(sampleHud("loudlow")).toEqual({ kind: "airpodsLoud", percent: 104, lowered: 38 });
  });

  it("an update while a pill is already leaving comes in again, instead of snapping back", () => {
    // «AirPods conectados» (and «Hola de nuevo», the smarter AirPods') leave
    // the way they came HUD_LEAVE_MS before their time: an update in that
    // moment would drop `data-leaving` and pop the half-gone pill back.
    const pods = sampleHud("airpods")!;
    const a = nextHud(null, pods, 0);
    expect(nextHud(a, pods, a.until - HUD_LEAVE_MS - 1).seq).toBe(a.seq);
    expect(nextHud(a, pods, a.until - HUD_LEAVE_MS).seq).toBe(a.seq + 1);
    const route = nextHud(null, sampleHud("route")!, 0);
    expect(nextHud(route, sampleHud("route")!, route.until - 10).seq).toBe(route.seq + 1);
    // The volume has no leave of its own: still the same alert to the end.
    const v = nextHud(null, { kind: "volume", volume: 10, muted: false }, 0);
    expect(nextHud(v, { kind: "volume", volume: 12, muted: false }, v.until - 10).seq).toBe(v.seq);
  });

  it("«Te quedaste en» is wide, stays long enough to read, and has samples", () => {
    const w = sampleHud("watching")!;
    expect(w.kind).toBe("watching");
    expect(hudWidth(w)).toBe("lyric");
    expect(HUD_MS.watching).toBeGreaterThanOrEqual(3500);
    const film = sampleHud("watching-film")!;
    expect(film.kind === "watching" && film.season).toBeNull();
  });
});
