import { describe, expect, it, vi } from "vitest";

vi.mock("../../shared/bridge", () => ({ IS_TAURI: false, systemBridge: {} }));

import { keptHistory, KEEP_HISTORY_MS } from "./System";

describe("the CPU line across visits to the page", () => {
  it("goes on when the page comes back soon, and starts again after a long while", () => {
    const h = [12, 30, 18];
    expect(keptHistory(h, 1_000, 1_000 + 5_000)).toEqual(h);
    expect(keptHistory(h, 1_000, 1_000 + KEEP_HISTORY_MS)).toEqual(h);
    expect(keptHistory(h, 1_000, 1_000 + KEEP_HISTORY_MS + 1)).toEqual([]);
  });
});
