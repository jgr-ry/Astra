import { describe, expect, it } from "vitest";
import { Spring, springs } from "./spring";

describe("Spring", () => {
  it("critically damped never overshoots", () => {
    const s = new Spring(0, { response: 0.3, damping: 1 }).to(100);
    let max = 0;
    for (let i = 0; i < 120; i++) {
      s.step(1 / 60);
      max = Math.max(max, s.value);
    }
    expect(max).toBeLessThanOrEqual(100 + 1e-6);
    expect(s.settled(0.5)).toBe(true);
  });

  it("an underdamped token (swing) overshoots and settles", () => {
    const s = new Spring(0, springs.swing).to(100);
    let max = 0;
    for (let i = 0; i < 180; i++) {
      s.step(1 / 60);
      max = Math.max(max, s.value);
    }
    expect(max).toBeGreaterThan(100);
    expect(max).toBeLessThan(130);
    expect(s.settled(0.5)).toBe(true);
  });

  it("reduced token is critically damped", () => {
    expect(springs.reduced.damping).toBeGreaterThanOrEqual(1);
  });

  it("advance reports when done", () => {
    const s = new Spring(0, springs.snappy).to(1);
    let frames = 0;
    while (s.advance(1 / 60, 0.001) && frames < 600) frames++;
    expect(s.value).toBe(1);
    expect(frames).toBeLessThan(120);
  });
});
