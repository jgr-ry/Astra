import { describe, expect, it } from "vitest";
import { isCapture, KEEP_CHAT_MINUTES, keepLabel } from "./ai";

const t = (k: string, a?: Record<string, string>) => `${k}${a?.n ? `:${a.n}` : ""}`;

describe("chat helpers", () => {
  it("keep times read in minutes, hours or days, and 0 is never", () => {
    expect(KEEP_CHAT_MINUTES.map((m) => keepLabel(t, m))).toEqual([
      "settings.ai.keepMinutes:5",
      "settings.ai.keepMinutes:15",
      "settings.ai.keepMinutes:30",
      "settings.ai.keepHours:1",
      "settings.ai.keepHours:4",
      "settings.ai.keepDay:1",
      "settings.ai.keepNever",
    ]);
    expect(keepLabel(t, 2880)).toBe("settings.ai.keepDays:2");
    expect(keepLabel(t, 90)).toBe("settings.ai.keepMinutes:90");
  });

  it("ASTRA's own screenshots are told apart from the user's files", () => {
    expect(isCapture("screenshot 2026-10-05 14.32.10.png")).toBe(true);
    expect(isCapture("screenshot.png")).toBe(false);
    expect(isCapture("notes.md")).toBe(false);
  });
});
