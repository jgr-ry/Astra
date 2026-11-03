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

  it("moves the same however the frames fall (60, 144 Hz, a late frame)", () => {
    // The same half second on three frame cadences, compared every 1/12 s
    // (a whole number of frames for each): the springs sub-step at 240 Hz, so
    // the monitor's rate or an uneven frame does not change the motion.
    const run = (dts: number[]) => {
      const s = new Spring(0, springs.swing).to(100);
      const out: number[] = [];
      let t = 0;
      for (const dt of dts) {
        s.step(dt);
        t += dt;
        if (Math.abs(t * 12 - Math.round(t * 12)) < 1e-6) out.push(s.value);
      }
      return out;
    };
    const even = run(Array(30).fill(1 / 60));
    const fast = run(Array(72).fill(1 / 144));
    // A frame late (two frames' time at once), then two short ones.
    const uneven = run([...Array(7).fill(1 / 60), 1 / 30, ...Array(8).fill(1 / 60), 1 / 120, 1 / 120, ...Array(12).fill(1 / 60)]);
    expect(even.length).toBe(6);
    expect(fast.length).toBe(6);
    expect(uneven.length).toBe(6);
    for (let i = 0; i < even.length; i++) {
      expect(Math.abs(fast[i] - even[i])).toBeLessThan(0.5);
      expect(Math.abs(uneven[i] - even[i])).toBeLessThan(0.5);
    }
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
