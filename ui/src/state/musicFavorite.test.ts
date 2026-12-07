import { describe, expect, it } from "vitest";
import { heartOf, isAppleMusic } from "./musicFavorite";

describe("Apple Music's favourite", () => {
  it("tells Apple Music for Windows' session apart", () => {
    expect(isAppleMusic("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App")).toBe(true);
    expect(isAppleMusic("appleinc.applemusicwin_nzyj5cx40ttqa!App")).toBe(true);
    expect(isAppleMusic("C:\\Program Files\\WindowsApps\\AppleInc.AppleMusicWin_1\\AppleMusic.exe")).toBe(true);
    expect(isAppleMusic("iTunes.exe")).toBe(false);
    expect(isAppleMusic("Spotify.exe")).toBe(false);
    // music.apple.com in a browser is the browser's session.
    expect(isAppleMusic("MSEdge")).toBe(false);
    expect(isAppleMusic(undefined)).toBe(false);
  });

  it("maps the button's state to the heart", () => {
    expect(heartOf(null)).toBe("hidden");
    expect(heartOf({ available: false, on: null })).toBe("hidden");
    expect(heartOf({ available: false, on: true })).toBe("hidden");
    expect(heartOf({ available: true, on: true })).toBe("on");
    expect(heartOf({ available: true, on: false })).toBe("off");
    expect(heartOf({ available: true, on: null })).toBe("unknown");
  });
});
