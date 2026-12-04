import { describe, expect, it } from "vitest";
import { isNewShot, previewShot, shotActions, shotSize } from "./shots";
import { recordElapsed, recordError } from "./recording";

describe("a new capture's thumbnail", () => {
  const clip = previewShot("clip")!;
  const file = previewShot("file")!;
  const video = previewShot("video")!;

  it("offers Save only while it is only on the clipboard", () => {
    const all = { ask: true, send: true };
    expect(shotActions(clip, all)).toEqual(["copy", "edit", "send", "ask", "save"]);
    expect(shotActions(file, all)).toEqual(["copy", "edit", "send", "ask"]);
  });

  it("leaves out what is switched off, and a recording opens instead", () => {
    expect(shotActions(file, { ask: false, send: false })).toEqual(["copy", "edit"]);
    // Where it cannot be put on the clipboard (Linux, a saved file): no Copy.
    expect(shotActions({ ...file, copy: false }, { ask: false, send: false })).toEqual(["edit"]);
    expect(shotActions(video, { ask: true, send: true })).toEqual(["open", "reveal", "send"]);
    expect(shotActions(video, { ask: true, send: false })).toEqual(["open", "reveal"]);
  });

  it("is new only when it is another capture", () => {
    expect(isNewShot(null, clip)).toBe(true);
    // The same one, saved by Snipping Tool a moment later: updated in place.
    expect(isNewShot(clip, { ...clip, path: "C:/x.png" })).toBe(false);
    expect(isNewShot(clip, { ...clip, id: 2 })).toBe(true);
  });

  it("says its size when known", () => {
    expect(shotSize({ width: 1920, height: 1080 })).toBe("1920 × 1080");
    expect(shotSize({ width: 0, height: 0 })).toBe("");
    expect(previewShot(null)).toBeNull();
  });
});

describe("recording the screen", () => {
  it("counts only while recording", () => {
    expect(recordElapsed({ state: "recording", since: 1_000, available: true, error: null, why: null }, 43_000)).toBe(42_000);
    expect(recordElapsed({ state: "saving", available: true, error: null, why: null }, 43_000)).toBe(0);
    // A clock that went back never shows a negative time.
    expect(recordElapsed({ state: "recording", since: 5_000, available: true, error: null, why: null }, 4_000)).toBe(0);
  });

  it("has words for every error, and the unknown ones fall back", () => {
    expect(recordError("disk")).toBe("disk");
    expect(recordError("weird")).toBe("other");
  });
});
