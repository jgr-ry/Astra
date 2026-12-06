import { describe, expect, it } from "vitest";
import type { LyricLine, LyricsPayload } from "../shared/bridge";
import { LEAD_MS, lineAt, lyricsNote, newer, nextChange, shownText, statusOf } from "./lyrics";

const lines: LyricLine[] = [
  { t: 17_000, text: "Look up at the lights" },
  { t: 21_000, text: "" },
  { t: 30_000, text: "Count them one by one" },
  { t: 30_000, text: "(one by one)" },
  { t: 62_000, text: "Last words" },
];

describe("the line being sung", () => {
  it("is the last one that has started, a little ahead of the clock", () => {
    expect(lineAt(lines, 0)).toBe(-1);
    expect(lineAt(lines, 17_000 - LEAD_MS - 1)).toBe(-1);
    expect(lineAt(lines, 17_000 - LEAD_MS)).toBe(0);
    expect(lineAt(lines, 25_000)).toBe(1);
    // Two lines at the same time: the later one in the file is "current".
    expect(lineAt(lines, 30_500)).toBe(3);
    expect(lineAt(lines, 10 * 60_000)).toBe(4);
    expect(lineAt([], 5_000)).toBe(-1);
  });

  it("knows when it changes next, and that it will not after the last line", () => {
    expect(nextChange(lines, 0)).toBe(17_000 - LEAD_MS);
    expect(nextChange(lines, 17_000)).toBe(21_000 - LEAD_MS);
    expect(nextChange(lines, 30_500)).toBe(62_000 - LEAD_MS);
    expect(nextChange(lines, 62_000)).toBeNull();
    // Two lines at one time change together, once.
    expect(nextChange([{ t: 1_000, text: "a" }, { t: 1_000, text: "b" }], 500)).toBe(1_000 - LEAD_MS);
    expect(nextChange([{ t: 1_000, text: "a" }, { t: 1_000, text: "b" }], 1_000)).toBeNull();
  });

  it("shows a note while nothing is sung", () => {
    expect(shownText(lines[0])).toBe("Look up at the lights");
    expect(shownText(lines[1])).toBe("♪");
    expect(shownText(undefined)).toBe("♪");
    expect(shownText({ t: 0, text: "  " }, "…")).toBe("…");
  });
});

describe("where the words stand", () => {
  const p = (x: Partial<LyricsPayload>): LyricsPayload => ({ key: "k", lyrics: null, pending: false, ...x });

  it("tells looking, found, none and a failure apart", () => {
    expect(statusOf(p({ key: "" }))).toBe("idle");
    expect(statusOf(p({ pending: true }))).toBe("pending");
    expect(statusOf(p({ lyrics: { synced: true, lines } }))).toBe("found");
    expect(statusOf(p({ lyrics: { synced: false, lines: [] } }))).toBe("missing");
    expect(statusOf(p({}))).toBe("missing");
    expect(statusOf(p({ failed: true }))).toBe("failed");
  });

  it("says why there are no words instead of showing nothing", () => {
    expect(lyricsNote("missing", false)).toBe("media.lyricsNone");
    expect(lyricsNote("failed", false)).toBe("media.lyricsFailed");
    expect(lyricsNote("pending", false)).toBe("media.lyricsSearching");
    // The previous song's block is still up while the next is looked up: no note.
    expect(lyricsNote("pending", true)).toBeNull();
    expect(lyricsNote("found", true)).toBeNull();
    expect(lyricsNote("idle", false)).toBeNull();
  });

  it("keeps the newest payload when the snapshot and an event cross", () => {
    expect(newer(p({ seq: 5 }), p({ seq: 4 }))).toBe(true);
    expect(newer(p({ seq: 4 }), p({ seq: 5 })), "an older snapshot is dropped").toBe(false);
    expect(newer(p({ seq: 5 }), p({ seq: 5 }))).toBe(true);
    expect(newer(p({}), p({ seq: 5 })), "the browser preview has no numbers").toBe(true);
  });
});
