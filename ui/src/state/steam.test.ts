import { describe, expect, it } from "vitest";
import { Catalog } from "../shared/i18n";
import { playedFor, withCover } from "./steam";
import type { SteamNow } from "../shared/bridge";

describe("time played", () => {
  it("says it in hours and minutes, in each language", () => {
    const es = new Catalog("es-ES");
    const t = (k: string, a?: Record<string, string | number>) => es.t(k, a);
    expect(playedFor(45, t)).toBe("45 min");
    expect(playedFor(60, t)).toBe("1 h");
    expect(playedFor(83, t)).toBe("1 h 23 min");
    expect(es.t("steam.played", { time: playedFor(83, t) })).toBe("Has jugado 1 h 23 min");
    const ca = new Catalog("ca-ES");
    expect(ca.t("steam.played", { time: "2 h" })).toBe("Hi has jugat 2 h");
  });
});

describe("the cover of a download", () => {
  const at = (appId: number, progress: number, cover: string | null): SteamNow => ({
    appId,
    name: "Game",
    progress,
    speed: 0,
    bytesDone: 0,
    bytesTotal: 0,
    update: false,
    more: 0,
    cover,
  });

  it("comes once and stays with the same game's later updates", () => {
    const first = at(1, 0.1, "data:image/jpeg;base64,AAA");
    expect(withCover(at(1, 0.2, null), first)?.cover).toBe("data:image/jpeg;base64,AAA");
    expect(withCover(at(1, 0.2, null), first)?.progress).toBe(0.2);
  });

  it("is not carried to another game, and nothing stays nothing", () => {
    const first = at(1, 0.1, "data:image/jpeg;base64,AAA");
    expect(withCover(at(2, 0.1, null), first)?.cover).toBeNull();
    expect(withCover(null, first)).toBeNull();
    expect(withCover(at(1, 0.3, "data:new"), first)?.cover).toBe("data:new");
  });
});
