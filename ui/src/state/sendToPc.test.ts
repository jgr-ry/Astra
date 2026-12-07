import { describe, expect, it } from "vitest";
import { CARD_CHIPS, chips, filesPush, filesTitleKey, samplePush } from "./shortcut";
import type { LandedFile } from "../shared/bridge";

const file = (n: number, extra: Partial<LandedFile> = {}): LandedFile => ({
  path: `C:/Users/me/Downloads/ASTRA del iPhone/IMG_${n}.HEIC`,
  name: `IMG_${n}.HEIC`,
  size: 1000 + n,
  kind: "image",
  program: false,
  thumb: null,
  ...extra,
});

describe("«Mandar al PC» card", () => {
  it("says one file or how many", () => {
    expect(filesTitleKey(1)).toBe("filesOne");
    expect(filesTitleKey(3)).toBe("filesMany");
  });

  it("shows the newest files as chips and counts the rest", () => {
    const files = [1, 2, 3, 4, 5, 6].map((n) => file(n));
    const v = chips(files, 9);
    expect(v.shown).toHaveLength(CARD_CHIPS);
    expect(v.shown[v.shown.length - 1].name).toBe("IMG_6.HEIC");
    expect(v.more).toBe(9 - CARD_CHIPS);
    expect(chips([file(1)], 1)).toEqual({ shown: [file(1)], more: 0 });
  });

  it("is a Shortcut card of kind files", () => {
    const p = filesPush({ id: "a", files: [file(1)], count: 1, drag: true });
    expect(p).toMatchObject({ id: "a", kind: "files", count: 1, drag: true });
    expect(samplePush("files3")?.files).toHaveLength(3);
    const prog = samplePush("program");
    expect(prog?.files?.[0].program).toBe(true);
    expect(prog?.files?.[0].kind).toBe("program");
  });
});
