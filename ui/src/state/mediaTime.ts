// Pure helpers for the Now Playing view: where the track is now, how to write a
// time, and which colour to tint the controls with.

import type { MediaInfo } from "../shared/bridge";

/**
 * The position right now. Players only report it on a change (play, pause,
 * seek, new track), so while playing we run the clock forward from that report.
 * `receivedAtMs` stands in for players that never say when they reported.
 */
export function positionAt(info: MediaInfo, receivedAtMs: number, nowMs: number): number | null {
  if (info.positionMs === null) return null;
  const since = info.updatedAtMs ?? receivedAtMs;
  const elapsed = info.playing ? Math.max(0, nowMs - since) : 0;
  const pos = info.positionMs + elapsed;
  return info.durationMs !== null ? Math.min(pos, info.durationMs) : pos;
}

/** 0:07 · 3:45 · 1:02:03 */
export function formatTime(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  const ss = String(s).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/**
 * A tint taken from the cover art, readable on black: the average of its more
 * colourful pixels, with saturation and lightness pulled into a pleasant band.
 * `rgba` is raw canvas data (4 bytes per pixel).
 */
export function accentFromPixels(rgba: ArrayLike<number>): string {
  let r = 0;
  let g = 0;
  let b = 0;
  let weight = 0;
  for (let i = 0; i + 3 < rgba.length; i += 4) {
    const pr = rgba[i];
    const pg = rgba[i + 1];
    const pb = rgba[i + 2];
    const max = Math.max(pr, pg, pb);
    const min = Math.min(pr, pg, pb);
    // Colourful, not-too-dark pixels count most; greys barely at all.
    const w = 0.05 + ((max - min) / 255) * (max / 255);
    r += pr * w;
    g += pg * w;
    b += pb * w;
    weight += w;
  }
  if (weight === 0) return "hsl(0 0% 85%)";
  const [h, s, l] = rgbToHsl(r / weight, g / weight, b / weight);
  const sat = s < 0.08 ? 0 : Math.min(0.85, Math.max(0.45, s));
  const light = Math.min(0.78, Math.max(0.6, l));
  return `hsl(${Math.round(h)} ${Math.round(sat * 100)}% ${Math.round(light * 100)}%)`;
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  r /= 255;
  g /= 255;
  b /= 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h: number;
  if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return [h * 60, s, l];
}
