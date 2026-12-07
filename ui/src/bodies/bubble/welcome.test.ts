import { describe, expect, it } from "vitest";
import { Catalog } from "../../shared/i18n";
import { hudMs, hudWidth, nextHud, sampleHud, HUD_LEAVE_MS, HUD_MS, WELCOME_QUIET_MS } from "../../state/hud";
import { awayText, chipsOf, welcomeLabel } from "./WelcomePill";
import { welcomeMinutes } from "../../settings/meta";

const none = { notifications: 0, apps: [], missedCalls: 0, agentsWaiting: 0, agentsFinished: 0, downloads: 0 };

describe("«Hola de nuevo»", () => {
  it("shows the most pressing first, three chips at most", () => {
    expect(chipsOf({ ...none, notifications: 3, missedCalls: 1, agentsWaiting: 1, downloads: 2 }).map((c) => c.id)).toEqual(["missed", "agent", "bell"]);
    expect(chipsOf({ ...none, downloads: 2, agentsFinished: 1 }).map((c) => c.id)).toEqual(["download", "done"]);
    expect(chipsOf(none)).toEqual([]);
  });

  it("says how long the PC was locked", () => {
    const es = new Catalog("es-ES");
    expect(awayText(es, 42 * 60_000)).toBe("42 min");
    expect(awayText(es, 20_000)).toBe("1 min");
    expect(awayText(es, 65 * 60_000)).toBe("1 h 5 min");
    expect(awayText(es, 180 * 60_000)).toBe("3 h");
  });

  it("reads out whole, with or without a name, and quiet when nothing came", () => {
    const es = new Catalog("es-ES");
    const busy = sampleHud("welcome", null);
    if (busy?.kind !== "welcome") throw new Error("sample");
    expect(welcomeLabel(es, busy)).toBe("Hola de nuevo, Jose · 42 min fuera · 1 llamada perdida · 1 agente te espera · 3 notificaciones");
    const quiet = sampleHud("welcome-quiet", null);
    if (quiet?.kind !== "welcome") throw new Error("sample");
    expect(welcomeLabel(es, quiet)).toBe("Hola de nuevo, Jose · todo tranquilo");
    const anon = sampleHud("welcome-noname", null);
    if (anon?.kind !== "welcome") throw new Error("sample");
    expect(welcomeLabel(new Catalog("en-US"), anon).startsWith("Welcome back · away 42 min")).toBe(true);
  });

  it("stays a few seconds (less when quiet) and is wide enough for its chips", () => {
    const busy = sampleHud("welcome", null)!;
    const quiet = sampleHud("welcome-quiet", null)!;
    expect(hudMs(busy)).toBe(HUD_MS.welcome);
    expect(hudMs(quiet)).toBe(WELCOME_QUIET_MS);
    expect(nextHud(null, quiet, 1_000).until).toBe(1_000 + WELCOME_QUIET_MS);
    expect(HUD_LEAVE_MS).toBeLessThan(WELCOME_QUIET_MS / 4);
    expect(hudWidth(busy)).toBe("lyric");
    expect(hudWidth(quiet)).toBe("label");
  });

  it("offers the usual minimums and keeps a hand-edited one", () => {
    expect(welcomeMinutes(5)).toEqual([1, 2, 5, 10, 15, 30, 60]);
    expect(welcomeMinutes(45)).toEqual([1, 2, 5, 10, 15, 30, 45, 60]);
  });
});
