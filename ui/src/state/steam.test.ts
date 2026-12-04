import { describe, expect, it } from "vitest";
import { Catalog } from "../shared/i18n";
import { playedFor } from "./steam";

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
