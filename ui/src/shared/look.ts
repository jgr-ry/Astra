// How a window looks, from Settings › Accessibility and › Appearance: the
// text size (CSS zoom on the root), contrast, opaque surfaces and the accent
// colour. Settings and the setup apply it to their root; the drop applies the
// same values to its stage (bodies/bubble/Bubble.tsx), where the text size
// zooms only the panel's content.

import { effectiveLook, IS_TAURI, type SettingsSnapshot } from "./bridge";

/** ASTRA's own accent (Settings › Appearance › "ASTRA blue"; also when the system has none). */
export const ASTRA_BLUE = "#0a84ff";

/** The accent to use: the wallpaper's or Windows' (when wanted and known), or ASTRA's.
 *  A wallpaper without colour (or not read yet, or Linux) leaves Windows'. */
export function accentOf(snap: SettingsSnapshot | null): string {
  if (!snap || snap.appearance.accent === "astra") return ASTRA_BLUE;
  if (snap.appearance.accent === "wallpaper" && snap.wallpaper?.accent) return snap.wallpaper.accent;
  return snap.systemLook?.accent ?? ASTRA_BLUE;
}

/** sRGB (0–1) of a relative luminance (0–1), for a grey that bright. */
const srgbOf = (y: number) => (y <= 0.0031308 ? 12.92 * y : 1.055 * y ** (1 / 2.4) - 0.055);

/**
 * How much the glass's own colour covers what is behind it (0–1): the scrim
 * that keeps text readable. The island's window cannot blur the desktop
 * (see bubble.css), so the tint alone has to: over the brightest part of
 * the wallpaper the dark glass stays at most 19 % grey (white text at 0.5
 * opacity still reads at 4.5:1 there), the light one at least 82 % white
 * (black text at 4.5:1 and more). How bright the wallpaper's top is comes
 * from Rust (wallpaper.rs); not known (Linux, the preview), the worst case:
 * white behind the dark glass, black behind the light one. More contrast
 * (Accessibility) adds 0.1. Never below 0.55: it still has to look tinted.
 */
export function glassTint(tone: "dark" | "light", topLuminance: number | null | undefined, contrast = false): number {
  let k: number;
  if (tone === "dark") {
    const w = Math.min(1, srgbOf(topLuminance ?? 1) + 0.08);
    k = w <= 0.19 ? 0 : 1 - 0.19 / w;
  } else {
    const w = Math.max(0, srgbOf(topLuminance ?? 0) - 0.08);
    k = w >= 0.82 ? 0 : (0.82 - w) / (1 - w);
  }
  const t = Math.min(0.92, Math.max(0.55, k) + (contrast ? 0.1 : 0));
  return Math.round(t * 100) / 100;
}

/** The glass as it applies: asked for, and surfaces may be see-through
 *  (Accessibility › Reduce transparency, or Windows' transparency effects
 *  off while following them, turn it solid). */
export function glassOn(snap: SettingsSnapshot | null): boolean {
  if (!snap) return !IS_TAURI && new URLSearchParams(location.search).has("glass");
  if (!snap.appearance.glass) return false;
  const base = snap.accessibility && snap.systemLook ? effectiveLook(snap.accessibility, snap.systemLook) : { opaque: false };
  return !base.opaque;
}

/** Black or white, whichever reads on `hex` (a light Windows accent, like a
 *  yellow, takes black text; most take white). */
export function onAccent(hex: string): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return "#fff";
  const n = parseInt(m[1], 16);
  const lin = (c: number) => {
    const v = c / 255;
    return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  const y = 0.2126 * lin(n >> 16) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255);
  return y > 0.4 ? "#000" : "#fff";
}

/** What applies to a window now (defaults when the snapshot is older or missing). */
export function windowLook(snap: SettingsSnapshot | null): { scale: number; contrast: boolean; opaque: boolean; accent: string; glass: boolean } {
  const base = snap?.accessibility && snap.systemLook ? effectiveLook(snap.accessibility, snap.systemLook) : { contrast: false, opaque: false, scale: 1 };
  return { ...base, accent: accentOf(snap), glass: glassOn(snap) };
}

/** A look that changes (the glass on or off) cross-fades: the old page fades
 *  into the new one (a view transition) instead of jumping; at once with
 *  reduced motion, or where the browser cannot. */
export function crossFade(change: () => void, reduced: boolean): void {
  const doc = document as Document & { startViewTransition?: (f: () => void) => unknown };
  if (reduced || typeof doc.startViewTransition !== "function") return change();
  doc.startViewTransition(change);
}

/** Browser preview only (`?glass`, `?wallpaper=vivid|light|dark`): a
 *  wallpaper-like picture behind the page, so the glass has something to
 *  show (in ASTRA the desktop is behind the window). */
export const PREVIEW_WALLPAPERS: Record<string, string> = {
  vivid:
    "radial-gradient(60% 80% at 15% 10%, #ff7a18 0%, transparent 60%), radial-gradient(50% 70% at 85% 20%, #ff2d95 0%, transparent 60%), radial-gradient(70% 90% at 50% 100%, #2b5cff 0%, transparent 70%), linear-gradient(135deg, #12c2e9, #c471ed 50%, #f64f59)",
  light:
    "radial-gradient(60% 70% at 20% 0%, #ffffff 0%, transparent 70%), radial-gradient(50% 60% at 80% 10%, #fff3c4 0%, transparent 70%), linear-gradient(180deg, #dff1ff 0%, #f7fbff 45%, #cfe8c8 100%)",
  dark: "radial-gradient(50% 60% at 25% 15%, #3b1d6e 0%, transparent 70%), radial-gradient(45% 55% at 80% 0%, #0f4c5c 0%, transparent 70%), linear-gradient(180deg, #0b0d1a, #1a1033 60%, #05060a)",
};

/** Stand-ins for what Rust would read from the preview's wallpapers: the top's brightness, a tamed colour. */
export const PREVIEW_WALLPAPER_INFO: Record<string, { accent: string; topLuminance: number }> = {
  vivid: { accent: "#b649b4", topLuminance: 0.36 },
  light: { accent: "#2f6fa3", topLuminance: 0.93 },
  dark: { accent: "#6b4fa8", topLuminance: 0.02 },
};

/** The preview's wallpaper, by `?wallpaper=` (`vivid` with `?glass` alone). */
export function previewWallpaper(): string | null {
  if (IS_TAURI) return null;
  const q = new URLSearchParams(location.search);
  const w = q.get("wallpaper") ?? (q.has("glass") ? "vivid" : null);
  return w && w in PREVIEW_WALLPAPERS ? w : null;
}

/** Paints the preview's wallpaper behind the page (nothing in ASTRA). */
export function paintPreviewWallpaper(): void {
  const w = previewWallpaper();
  if (!w) return;
  const root = document.documentElement;
  root.dataset.previewWallpaper = w;
  root.style.background = `${PREVIEW_WALLPAPERS[w]} fixed`;
  root.style.minHeight = "100%";
}

/** Settings and the setup: the whole page follows (zoomed as one, so nothing
 *  overflows at 150 %; Mica is painted over when surfaces must be opaque). */
export function applyWindowLook(snap: SettingsSnapshot | null): void {
  const root = document.documentElement;
  const look = windowLook(snap);
  // Reduced motion as the drop resolves it: the user's preset, or Windows'
  // animation effects off while following the system.
  const reduced = !!snap && (snap.motion.preset === "reduced" || (snap.motion.followSystem && snap.systemReducedMotion));
  const apply = () => {
    root.style.setProperty("zoom", String(look.scale));
    root.toggleAttribute("data-contrast", look.contrast);
    root.toggleAttribute("data-opaque", look.opaque);
    root.toggleAttribute("data-reduced", reduced);
    // The glass (Appearance): Acrylic behind it where Windows draws it.
    root.toggleAttribute("data-glass", look.glass);
    root.toggleAttribute("data-acrylic", !!snap?.platform?.acrylic);
    // The accent cross-fades by itself (settings.css registers it as a colour).
    root.style.setProperty("--accent", look.accent);
    root.style.setProperty("--on-accent", onAccent(look.accent));
  };
  // The glass switched on or off: the page cross-fades into its new look.
  const was = root.hasAttribute("data-glass");
  if (applied && was !== look.glass) crossFade(apply, reduced);
  else apply();
  applied = true;
}

let applied = false;
