import { describe, expect, it } from "vitest";
import type { MediaInfo } from "../shared/bridge";
import { accentFromPixels, formatTime, keepSeek, positionAt, seekFraction } from "./mediaTime";

const track = (o: Partial<MediaInfo>): MediaInfo => ({
  appId: "Spotify.exe",
  app: "Spotify",
  title: "Song",
  artist: "Artist",
  album: "",
  playing: true,
  canToggle: true,
  canNext: true,
  canPrevious: true,
  canSeek: true,
  positionMs: 10_000,
  durationMs: 200_000,
  updatedAtMs: 1_000_000,
  artworkId: 0,
  ...o,
});

describe("positionAt", () => {
  it("runs forward from the last report while playing", () => {
    expect(positionAt(track({}), 0, 1_005_000)).toBe(15_000);
  });
  it("stands still while paused", () => {
    expect(positionAt(track({ playing: false }), 0, 1_005_000)).toBe(10_000);
  });
  it("never passes the end, nor goes back on a skewed clock", () => {
    expect(positionAt(track({}), 0, 9_000_000)).toBe(200_000);
    expect(positionAt(track({}), 0, 900_000)).toBe(10_000);
  });
  it("uses the arrival time when the player gives none", () => {
    expect(positionAt(track({ updatedAtMs: null }), 2_000, 3_000)).toBe(11_000);
  });
  it("is unknown without a position", () => {
    expect(positionAt(track({ positionMs: null }), 0, 1)).toBeNull();
  });
});

describe("formatTime", () => {
  it("writes minutes and hours", () => {
    expect(formatTime(7_400)).toBe("0:07");
    expect(formatTime(225_000)).toBe("3:45");
    expect(formatTime(3_723_000)).toBe("1:02:03");
    expect(formatTime(-5)).toBe("0:00");
  });
});

describe("accentFromPixels", () => {
  it("takes the colour of a colourful cover, readable on black", () => {
    const red = new Uint8ClampedArray([200, 20, 30, 255, 210, 30, 20, 255]);
    const c = accentFromPixels(red);
    expect(c).toMatch(/^hsl\((35[0-9]|[0-9]|1[0-9]) /);
    const light = Number(c.match(/(\d+)%\)$/)![1]);
    expect(light).toBeGreaterThanOrEqual(60);
  });
  it("stays neutral for a grey cover", () => {
    expect(accentFromPixels(new Uint8ClampedArray([90, 90, 90, 255]))).toMatch(/^hsl\(0 0% /);
  });
});

describe("seeking from the bar", () => {
  const seek = { positionMs: 120_000, atMs: 2_000_000 };
  it("keeps the jump over a report from before it", () => {
    const stale = track({ positionMs: 30_000, updatedAtMs: 1_990_000 });
    const kept = keepSeek(stale, seek, 2_000_500);
    expect(kept.positionMs).toBe(120_500);
    expect(kept.updatedAtMs).toBe(2_000_500);
  });
  it("believes a report made after the jump, or once the grace is over", () => {
    const fresh = track({ positionMs: 119_000, updatedAtMs: 2_000_100 });
    expect(keepSeek(fresh, seek, 2_000_500)).toBe(fresh);
    const late = track({ positionMs: 30_000, updatedAtMs: 1_990_000 });
    expect(keepSeek(late, seek, 2_004_000)).toBe(late);
    expect(keepSeek(late, null, 2_000_500)).toBe(late);
  });
  it("a paused track stays where it was put; a close report is left alone", () => {
    const paused = track({ playing: false, positionMs: 30_000, updatedAtMs: 1_990_000 });
    expect(keepSeek(paused, seek, 2_001_000).positionMs).toBe(120_000);
    const close = track({ positionMs: 121_000, updatedAtMs: 1_999_000 });
    expect(keepSeek(close, seek, 2_000_500)).toBe(close);
  });
  it("turns a pointer into a point of the bar, clamped to its ends", () => {
    expect(seekFraction(150, 100, 200)).toBe(0.25);
    expect(seekFraction(50, 100, 200)).toBe(0);
    expect(seekFraction(400, 100, 200)).toBe(1);
    expect(seekFraction(150, 100, 0)).toBe(0);
  });
});
