import { describe, expect, it } from "vitest";
import { keepThumbs } from "./files";

describe("file thumbnails", () => {
  it("keeps the ones already had for files still listed, and takes the new ones", () => {
    const had = { a: "old-a", b: "old-b" };
    expect(keepThumbs(had, { a: "new-a" }, [{ path: "a" }, { path: "b" }])).toEqual({ a: "new-a", b: "old-b" });
  });
  it("lets go of the ones of files no longer listed", () => {
    expect(keepThumbs({ gone: "x", a: "y" }, {}, [{ path: "a" }])).toEqual({ a: "y" });
  });
});
