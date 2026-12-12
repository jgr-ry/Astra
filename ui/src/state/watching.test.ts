import { describe, expect, it } from "vitest";
import { Catalog } from "../shared/i18n";
import { episodeLabel, episodeShort, progressOf, sampleWatching, serviceName, shownItems, tileLine, timeLeft } from "./watching";

const es = new Catalog("es-ES");
const en = new Catalog("en-US");
const ca = new Catalog("ca-ES");

describe("«Te quedaste en…» tiles", () => {
  it("names the episode as each language does", () => {
    expect(episodeLabel(es, 2, 5)).toBe("T2 · E5");
    expect(episodeLabel(en, 2, 5)).toBe("S2 · E5");
    expect(episodeLabel(ca, 2, 5)).toBe("T2 · E5");
    expect(episodeShort(es, 2, 5)).toBe("T2E5");
    expect(episodeShort(en, 2, 5)).toBe("S2E5");
    expect(episodeLabel(es, 4, null)).toBe("Temporada 4");
    expect(episodeLabel(en, null, 7)).toBe("Episode 7");
    expect(episodeLabel(es, null, null)).toBeNull();
  });

  it("says how much is left", () => {
    expect(timeLeft(es, 18 * 60_000)).toBe("18 min");
    expect(timeLeft(es, 65 * 60_000)).toBe("1 h 05 min");
    expect(timeLeft(es, 10_000)).toBe("1 min");
  });

  it("writes the second line for a series, a film, what comes next", () => {
    const [st, andor, dune] = sampleWatching(0);
    expect(tileLine(es, st)).toBe("T2 · E5 · quedan 18 min");
    expect(tileLine(en, st)).toBe("S2 · E5 · 18 min left");
    expect(tileLine(es, andor)).toBe("Siguiente: T2 · E4");
    expect(tileLine(es, dune)).toBe("Película · quedan 1 h 45 min");
    expect(tileLine(ca, dune)).toBe("Pel·lícula · en queden 1 h 45 min");
  });

  it("fills the bar, full once seen", () => {
    const [st, andor] = sampleWatching(0);
    expect(progressOf(st)).toBeCloseTo((31 * 60 + 20) / (49 * 60));
    expect(progressOf(andor)).toBe(1);
    expect(progressOf({ ...st, durationMs: 0 })).toBe(0);
  });

  it("names the service, or the player for a file", () => {
    const items = sampleWatching(0);
    expect(items.map(serviceName)).toEqual(["Netflix", "Disney+", "Prime Video", "VLC"]);
  });

  it("leaves out what plays right now", () => {
    const items = sampleWatching(0);
    expect(shownItems({ items, current: "andor" }).map((i) => i.key)).toEqual(["stranger things", "dune part two", "the bear"]);
    expect(shownItems({ items, current: null })).toHaveLength(4);
  });
});
