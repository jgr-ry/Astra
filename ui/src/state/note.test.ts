import { beforeEach, describe, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";

const set = vi.fn();
vi.mock("../shared/bridge", () => ({
  IS_TAURI: true,
  noteBridge: { get: async () => null, set: (t: string) => set(t), copy: async () => true },
  personalityBridge: { bump: async () => null },
}));

import { createNoteStore } from "./note";

describe("the quick note", () => {
  beforeEach(() => {
    set.mockReset();
    (globalThis as { window?: unknown }).window = globalThis;
  });

  it("a write that fails keeps the text to save and says so, and the next try saves it", async () => {
    await createRoot(async (dispose) => {
      const note = createNoteStore();
      set.mockResolvedValueOnce({ ok: false, error: "disk" });
      note.edit("llamar a Ana");
      await note.flush();
      expect(note.failed()).toBe(true);
      expect(note.updatedAt()).toBe(0);

      // Closing the page tries again with the same text.
      set.mockResolvedValueOnce({ ok: true, value: { text: "llamar a Ana", updatedAtMs: 42 } });
      await note.flush();
      expect(set).toHaveBeenCalledTimes(2);
      expect(set).toHaveBeenLastCalledWith("llamar a Ana");
      expect(note.failed()).toBe(false);
      expect(note.updatedAt()).toBe(42);

      // Saved: nothing left to write.
      await note.flush();
      expect(set).toHaveBeenCalledTimes(2);
      dispose();
    });
  });
});
