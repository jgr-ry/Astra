import { describe, expect, it } from "vitest";
import { effectiveLook, textScale } from "./bridge";
import type { SettingsSnapshot } from "./bridge";
import { accentOf, ASTRA_BLUE, onAccent } from "./look";

/** Only what `accentOf` reads. */
const snapWith = (accent: "windows" | "astra", system: string | null): SettingsSnapshot =>
  ({ appearance: { theme: "system", dropTone: "dark", accent }, systemLook: { textScale: 1, highContrast: false, transparency: true, accent: system, lightTheme: false } }) as SettingsSnapshot;

describe("accessibility look", () => {
  it("text sizes scale, and the system one stays within the panel's bounds", () => {
    expect(textScale("normal", 2)).toBe(1);
    expect(textScale("largest", 1)).toBe(1.5);
    expect(textScale("system", 1.25)).toBe(1.25);
    expect(textScale("system", 2.25)).toBe(1.5);
    expect(textScale("system", Number.NaN)).toBe(1);
  });

  it("contrast and opacity follow Windows only while asked to", () => {
    const own = { textSize: "system" as const, increaseContrast: false, followSystemContrast: true, reduceTransparency: false, followSystemTransparency: true };
    expect(effectiveLook(own, { textScale: 1, highContrast: true, transparency: false, accent: null, lightTheme: false })).toEqual({ contrast: true, opaque: true, scale: 1 });
    expect(effectiveLook({ ...own, followSystemContrast: false, followSystemTransparency: false }, { textScale: 1.3, highContrast: true, transparency: false, accent: null, lightTheme: false })).toEqual({
      contrast: false,
      opaque: false,
      scale: 1.3,
    });
    expect(effectiveLook({ ...own, increaseContrast: true }, { textScale: 1, highContrast: false, transparency: true, accent: null, lightTheme: false }).contrast).toBe(true);
  });

  it("the accent is Windows' when wanted and known, else ASTRA's; text on it reads", () => {
    expect(accentOf(snapWith("windows", "#0078d4"))).toBe("#0078d4");
    expect(accentOf(snapWith("astra", "#0078d4"))).toBe(ASTRA_BLUE);
    expect(accentOf(snapWith("windows", null))).toBe(ASTRA_BLUE);
    expect(accentOf(null)).toBe(ASTRA_BLUE);
    expect(onAccent("#0078d4")).toBe("#fff");
    expect(onAccent("#ffb900")).toBe("#000");
    expect(onAccent("#e3008c")).toBe("#fff");
    expect(onAccent("nonsense")).toBe("#fff");
  });
});
