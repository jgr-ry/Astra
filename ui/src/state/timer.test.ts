import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";
import type { TimerEvent } from "../shared/bridge";

const handlers = new Map<string, (p: unknown) => void>();
vi.mock("../shared/bridge", () => ({
  IS_TAURI: true,
  on: async (name: string, f: (p: unknown) => void) => {
    handlers.set(name, f);
    return () => {};
  },
  timerBridge: { get: async () => null },
}));

import { createTimerStore, UP_FOR } from "./timer";

describe("time's up", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    (globalThis as { window?: unknown }).window = globalThis;
  });
  afterEach(() => vi.useRealTimers());

  it("goes by itself after a while, even with nothing else changing", () => {
    createRoot((dispose) => {
      const timer = createTimerStore(() => {});
      const ended: TimerEvent = { view: { state: "idle", left: 0, total: 300_000, endsAt: null }, ended: { total: 300_000 } };
      handlers.get("astra://timer")!(ended);
      expect(timer.ended()?.total).toBe(300_000);
      vi.advanceTimersByTime(UP_FOR - 1);
      expect(timer.ended()).not.toBeNull();
      vi.advanceTimersByTime(1);
      expect(timer.ended()).toBeNull();
      dispose();
    });
  });
});
