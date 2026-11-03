import { createRoot } from "solid-js";
import { afterEach, describe, expect, it, vi } from "vitest";

const handlers: Record<string, (p: unknown) => void> = {};
vi.mock("../shared/bridge", () => ({
  IS_TAURI: true,
  on: (event: string, f: (p: unknown) => void) => {
    handlers[event] = f;
    return Promise.resolve(() => {});
  },
}));

const { createDownloadingStore, DONE_MS } = await import("./downloading");

afterEach(() => vi.useRealTimers());

describe("a download going on", () => {
  it("follows Rust, shows a finished one's check for a moment, then lets go", () => {
    vi.useFakeTimers();
    createRoot((dispose) => {
      const s = createDownloadingStore();
      expect(s.now()).toBeNull();
      const going = { name: "a.iso", bytes: 10, speed: 5, count: 1, done: false };
      handlers["astra://downloading"](going);
      expect(s.now()).toEqual(going);
      handlers["astra://downloading"]({ ...going, done: true });
      expect(s.now()?.done).toBe(true);
      vi.advanceTimersByTime(DONE_MS - 1);
      expect(s.now()?.done).toBe(true);
      vi.advanceTimersByTime(1);
      expect(s.now()).toBeNull();
      // A new one right after a finished one is not cleared by its check.
      handlers["astra://downloading"]({ ...going, done: true });
      handlers["astra://downloading"](going);
      vi.advanceTimersByTime(DONE_MS * 2);
      expect(s.now()).toEqual(going);
      handlers["astra://downloading"](null);
      expect(s.now()).toBeNull();
      dispose();
    });
  });
});
