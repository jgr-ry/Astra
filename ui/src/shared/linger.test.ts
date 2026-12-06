import { describe, expect, it, vi } from "vitest";
import { createRoot, createSignal } from "solid-js";
import { linger } from "./linger";

describe("linger", () => {
  it("keeps the last value while it leaves, then lets it go", () => {
    vi.useFakeTimers();
    createRoot((dispose) => {
      const [v, setV] = createSignal<string | null>("music");
      const l = linger(v, () => 240);
      expect(l.shown()).toBe("music");
      setV(null);
      expect(l.shown()).toBe("music");
      expect(l.leaving()).toBe(true);
      vi.advanceTimersByTime(240);
      expect(l.shown()).toBe(null);
      expect(l.leaving()).toBe(false);
      dispose();
    });
    vi.useRealTimers();
  });
  it("a new value cancels the exit; reduced motion goes at once", () => {
    vi.useFakeTimers();
    createRoot((dispose) => {
      const [v, setV] = createSignal<string | null>("a");
      const l = linger(v, () => 240);
      setV(null);
      setV("b");
      expect(l.shown()).toBe("b");
      expect(l.leaving()).toBe(false);
      vi.advanceTimersByTime(500);
      expect(l.shown()).toBe("b");
      const [w, setW] = createSignal<string | null>("x");
      const r = linger(w, () => 0);
      setW(null);
      expect(r.shown()).toBe(null);
      dispose();
    });
    vi.useRealTimers();
  });
});
