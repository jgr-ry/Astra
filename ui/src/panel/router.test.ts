import { describe, expect, it } from "vitest";
import { availableViews, chooseView, stepView } from "./router";

describe("view router", () => {
  it("puts what is playing first and always keeps the clock", () => {
    expect(availableViews({ media: true })).toEqual(["media", "clock"]);
    expect(availableViews({ media: false })).toEqual(["clock"]);
  });
  it("keeps the user's pick only while it exists", () => {
    const both = availableViews({ media: true });
    expect(chooseView(both, null)).toBe("media");
    expect(chooseView(both, "clock")).toBe("clock");
    expect(chooseView(availableViews({ media: false }), "media")).toBe("clock");
  });
  it("pages within the ends", () => {
    const both = availableViews({ media: true });
    expect(stepView(both, "media", 1)).toBe("clock");
    expect(stepView(both, "clock", 1)).toBe("clock");
    expect(stepView(both, "clock", -1)).toBe("media");
  });
});
