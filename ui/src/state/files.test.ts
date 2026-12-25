import { describe, expect, it } from "vitest";
import { keepThumbs } from "./files";

describe("file thumbnails", () => {
  it("adds the new ones and takes the newer picture of the same file", () => {
    expect(keepThumbs({ a: "old-a", b: "old-b" }, { a: "new-a", c: "c" })).toEqual({ a: "new-a", b: "old-b", c: "c" });
  });
  it("lets go of the ones seen longest ago past the limit", () => {
    const had = { a: "1", b: "2", c: "3" };
    // "a" is seen again: "b" is now the oldest.
    expect(keepThumbs(had, { a: "1", d: "4" }, 3)).toEqual({ c: "3", a: "1", d: "4" });
    expect(had).toEqual({ a: "1", b: "2", c: "3" });
  });
});
