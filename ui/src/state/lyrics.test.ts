import { describe, expect, it } from "vitest";
import type { LyricLine } from "../shared/bridge";
import { LEAD_MS, lineAt, nextChange, shownText } from "./lyrics";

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
