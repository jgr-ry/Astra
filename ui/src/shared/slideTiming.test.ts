import { describe, expect, it } from "vitest";
import { slideBy, slideMs, SLIDE_END_ROOM, SLIDE_MAX, SLIDE_MIN, SLIDE_SPEED } from "./slideTiming";

describe("a line too long to fit", () => {
  it("glides only by what does not fit", () => {
    expect(slideBy(300, 300)).toBe(0);
    expect(slideBy(302, 300)).toBe(0);
    expect(slideBy(380.4, 300)).toBe(81 + SLIDE_END_ROOM);
  });
  it("glides at a reading pace, never in a blink", () => {
    expect(slideMs(0)).toBe(0);
    expect(slideMs(10)).toBe(SLIDE_MIN);
    expect(slideMs(SLIDE_SPEED * 2)).toBe(2000);
  });
  it("is done before the line goes", () => {
    expect(slideMs(SLIDE_SPEED * 10)).toBe(SLIDE_MAX);
    // A line sung for 2.5 s: done 0.4 s before it goes, after the 0.6 s wait.
    expect(slideMs(SLIDE_SPEED * 10, 2_500)).toBe(1_500);
    // A very short line still glides, quickly.
    expect(slideMs(SLIDE_SPEED * 10, 900)).toBe(700);
  });
});
