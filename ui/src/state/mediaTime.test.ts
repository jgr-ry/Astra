import { describe, expect, it } from "vitest";
import type { MediaInfo } from "../shared/bridge";
import { accentFromPixels, formatTime, positionAt } from "./mediaTime";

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
