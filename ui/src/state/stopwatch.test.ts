import { describe, expect, it, vi } from "vitest";

vi.mock("../shared/bridge", () => ({ IS_TAURI: true, on: async () => () => {}, stopwatchBridge: {} }));

import { openingFace, stopwatchElapsed } from "./stopwatch";

describe("stopwatch", () => {
  it("counts from when it started while running, and holds when paused", () => {
    expect(stopwatchElapsed({ state: "idle", elapsed: 0, startedAt: null }, 5_000)).toBe(0);
    expect(stopwatchElapsed({ state: "running", elapsed: 2_000, startedAt: 1_000 }, 61_000)).toBe(60_000);
    // Never behind what Rust last said (a clock set back).
    expect(stopwatchElapsed({ state: "running", elapsed: 9_000, startedAt: 1_000 }, 2_000)).toBe(9_000);
    expect(stopwatchElapsed({ state: "paused", elapsed: 42_000, startedAt: null }, 999_999)).toBe(42_000);
  });

  it("the timer page opens on whichever is going", () => {
    const idle = { state: "idle" };
    const on = { state: "running" };
    expect(openingFace("timer", idle, on)).toBe("stopwatch");
    expect(openingFace("stopwatch", on, idle)).toBe("timer");
    expect(openingFace("stopwatch", idle, { state: "paused" })).toBe("stopwatch");
    // Both or neither: the last one picked.
    expect(openingFace("stopwatch", on, on)).toBe("stopwatch");
    expect(openingFace("timer", idle, idle)).toBe("timer");
  });
});
