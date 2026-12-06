import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Sounds } from "./sound";

// Just enough of Web Audio for the struck notes.
class FakeParam {
  value = 0;
  setValueAtTime() {}
  exponentialRampToValueAtTime() {}
}
class FakeNode {
  frequency = new FakeParam();
  gain = new FakeParam();
  Q = new FakeParam();
  type = "";
  buffer: unknown = null;
  connect() {}
  start() {}
  stop() {}
}
class FakeContext {
  static made = 0;
  state: "running" | "suspended" = "running";
  currentTime = 0;
  sampleRate = 48000;
  destination = new FakeNode();
  suspends = 0;
  resumes = 0;
  constructor() {
    FakeContext.made++;
  }
  createBiquadFilter = () => new FakeNode();
  createGain = () => new FakeNode();
  createOscillator = () => new FakeNode();
  createBufferSource = () => new FakeNode();
  createBuffer = (_c: number, n: number) => ({ getChannelData: () => new Float32Array(n) });
  suspend() {
    this.suspends++;
    this.state = "suspended";
    return Promise.resolve();
  }
  resume() {
    this.resumes++;
    this.state = "running";
    return Promise.resolve();
  }
}

describe("the audio device", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    FakeContext.made = 0;
    vi.stubGlobal("AudioContext", FakeContext);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("is let go a few seconds after the last sound and taken again for the next", () => {
    const s = new Sounds();
    s.play("notice");
    const ctx = (s as unknown as { ctx: FakeContext }).ctx;
    expect(ctx.state).toBe("running");
    vi.advanceTimersByTime(2000);
    expect(ctx.suspends).toBe(0);
    vi.advanceTimersByTime(10_000);
    expect(ctx.suspends).toBe(1);
    expect(ctx.state).toBe("suspended");
    // A second later (not the same cue within a second): the same context, resumed.
    s.play("success");
    expect(ctx.resumes).toBe(1);
    expect(ctx.state).toBe("running");
    expect(FakeContext.made).toBe(1);
  });

  it("a sound coming while it rests resumes it even before the suspend landed", () => {
    const s = new Sounds();
    s.play("notice");
    const ctx = (s as unknown as { ctx: FakeContext }).ctx;
    vi.advanceTimersByTime(10_000);
    // The suspend is on its way (the state still says running).
    ctx.state = "running";
    s.play("success");
    expect(ctx.resumes).toBe(1);
  });

  it("each new sound pushes the rest back", () => {
    const s = new Sounds();
    s.play("notice");
    const ctx = (s as unknown as { ctx: FakeContext }).ctx;
    vi.advanceTimersByTime(3000);
    s.play("success");
    vi.advanceTimersByTime(3000);
    expect(ctx.suspends).toBe(0);
    vi.advanceTimersByTime(10_000);
    expect(ctx.suspends).toBe(1);
  });
});
