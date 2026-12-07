import { describe, expect, it } from "vitest";
import { effectiveLook, textScale } from "./bridge";
import type { SettingsSnapshot } from "./bridge";
import { accentOf, ASTRA_BLUE, glassOn, glassTint, onAccent } from "./look";

/** Only what `accentOf` and `glassOn` read. */
const snapWith = (accent: "windows" | "astra" | "wallpaper", system: string | null, more: Partial<SettingsSnapshot> = {}, glass = false): SettingsSnapshot =>
  ({
    appearance: { theme: "system", dropTone: "dark", accent, glass },
    accessibility: { textSize: "system", increaseContrast: false, followSystemContrast: true, reduceTransparency: false, followSystemTransparency: true },
    systemLook: { textScale: 1, highContrast: false, transparency: true, accent: system, lightTheme: false },
    ...more,
  }) as SettingsSnapshot;

/** WCAG contrast of white (alpha `a`) over a grey of sRGB value `c` (0–1). */
const lin = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
const whiteOver = (a: number, c: number) => (lin(a + (1 - a) * c) + 0.05) / (lin(c) + 0.05);
const blackOver = (a: number, c: number) => (lin(c) + 0.05) / (lin((1 - a) * c) + 0.05);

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

  it("the wallpaper's accent when it has one, Windows' when it has none", () => {
    expect(accentOf(snapWith("wallpaper", "#0078d4", { wallpaper: { accent: "#b649b4", topLuminance: 0.4 } }))).toBe("#b649b4");
    expect(accentOf(snapWith("wallpaper", "#0078d4", { wallpaper: { accent: null, topLuminance: 0.4 } }))).toBe("#0078d4");
    expect(accentOf(snapWith("wallpaper", "#0078d4"))).toBe("#0078d4");
    expect(accentOf(snapWith("wallpaper", null))).toBe(ASTRA_BLUE);
  });

  it("the glass is off by default and solid with less transparency", () => {
    expect(glassOn(snapWith("windows", null))).toBe(false);
    expect(glassOn(snapWith("windows", null, {}, true))).toBe(true);
    const opaque = snapWith("windows", null, { accessibility: { textSize: "system", increaseContrast: false, followSystemContrast: true, reduceTransparency: true, followSystemTransparency: true } }, true);
    expect(glassOn(opaque)).toBe(false);
    const windowsOpaque = snapWith("windows", null, { systemLook: { textScale: 1, highContrast: false, transparency: false, accent: null, lightTheme: false } }, true);
    expect(glassOn(windowsOpaque)).toBe(false);
  });

  it("the glass's tint keeps text at 4.5:1 over the brightest wallpaper behind it", () => {
    for (const y of [0, 0.05, 0.2, 0.4, 0.7, 1]) {
      // The wallpaper's top as an sRGB grey, a little brighter than its mean.
      const w = Math.min(1, (y <= 0.0031308 ? 12.92 * y : 1.055 * y ** (1 / 2.4) - 0.055) + 0.08);
      const dark = glassTint("dark", y);
      const c = (1 - dark) * w;
      expect(whiteOver(0.5, c), `dark glass over ${y}`).toBeGreaterThanOrEqual(4.45);
      expect(whiteOver(0.96, c)).toBeGreaterThanOrEqual(7);
      const light = glassTint("light", y);
      const wl = Math.max(0, w - 0.16);
      expect(blackOver(0.86, light + (1 - light) * wl), `light glass over ${y}`).toBeGreaterThanOrEqual(4.5);
    }
    // Unknown (the preview, Linux): the worst case.
    expect(glassTint("dark", null)).toBe(glassTint("dark", 1));
    expect(glassTint("light", null)).toBe(glassTint("light", 0));
    // Over a dark wallpaper it stays glass (some see-through), never solid.
    expect(glassTint("dark", 0.02)).toBeLessThanOrEqual(0.6);
    expect(glassTint("dark", 1, true)).toBeGreaterThan(glassTint("dark", 1));
    expect(glassTint("dark", 1, true)).toBeLessThanOrEqual(0.92);
  });
});
