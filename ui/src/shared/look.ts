// How a window looks, from Settings › Accessibility and › Appearance: the
// text size (CSS zoom on the root), contrast, opaque surfaces and the accent
// colour. Settings and the setup apply it to their root; the drop applies the
// same values to its stage (bodies/bubble/Bubble.tsx), where the text size
// zooms only the panel's content.

import { effectiveLook, type SettingsSnapshot } from "./bridge";

/** ASTRA's own accent (Settings › Appearance › "ASTRA blue"; also when the system has none). */
export const ASTRA_BLUE = "#0a84ff";

/** The accent to use: Windows' (when wanted and known) or ASTRA's. */
export function accentOf(snap: SettingsSnapshot | null): string {
  if (!snap || snap.appearance.accent === "astra") return ASTRA_BLUE;
  return snap.systemLook?.accent ?? ASTRA_BLUE;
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
export function windowLook(snap: SettingsSnapshot | null): { scale: number; contrast: boolean; opaque: boolean; accent: string } {
  const base = snap?.accessibility && snap.systemLook ? effectiveLook(snap.accessibility, snap.systemLook) : { contrast: false, opaque: false, scale: 1 };
  return { ...base, accent: accentOf(snap) };
}

/** Settings and the setup: the whole page follows (zoomed as one, so nothing
 *  overflows at 150 %; Mica is painted over when surfaces must be opaque). */
export function applyWindowLook(snap: SettingsSnapshot | null): void {
  const root = document.documentElement;
  const look = windowLook(snap);
  root.style.setProperty("zoom", String(look.scale));
  root.toggleAttribute("data-contrast", look.contrast);
  root.toggleAttribute("data-opaque", look.opaque);
  // Reduced motion as the drop resolves it: the user's preset, or Windows'
  // animation effects off while following the system.
  root.toggleAttribute("data-reduced", !!snap && (snap.motion.preset === "reduced" || (snap.motion.followSystem && snap.systemReducedMotion)));
  root.style.setProperty("--accent", look.accent);
  root.style.setProperty("--on-accent", onAccent(look.accent));
}
