// The notifications list's shape, pure (tested): one group per app and the
// height the panel takes for it.

import type { WinNotification } from "../../shared/bridge";

/** A card with its two lines of text, its gap, a group's header, a "more" row (notifications.css). */
const CARD = 58;
const GAP = 6;
const HEADER = 30;
const MORE = 30;
const MAX_HEIGHT = 440;
/** A long group shows this many until it is expanded. */
export const FOLDED = 2;

export interface Group {
  appId: string;
  app: string;
  items: WinNotification[];
}

/** One group per app, the app with the newest notification first. */
export function groups(items: WinNotification[]): Group[] {
  const out: Group[] = [];
  for (const n of items) {
    const g = out.find((x) => x.appId === n.appId);
    if (g) g.items.push(n);
    else out.push({ appId: n.appId, app: n.app, items: [n] });
  }
  return out;
}

/** The list's height for these groups (the panel takes the view's size). */
export function listHeight(gs: Group[], expanded: (appId: string) => boolean): number {
  let h = 58 + 22;
  for (const g of gs) {
    const shown = expanded(g.appId) ? g.items.length : Math.min(FOLDED, g.items.length);
    h += HEADER + shown * (CARD + GAP) + (g.items.length > FOLDED ? MORE : 0) + GAP;
  }
  return Math.min(MAX_HEIGHT, Math.max(150, h));
}

/** The letter an app without a logo shows: its name's first letter or digit
 *  ("Microsoft Teams" → "M", "7-Zip" → "7"), skipping marks and symbols. */
export function initialOf(name: string): string {
  const m = /[\p{L}\p{N}]/u.exec(name);
  return m ? m[0].toLocaleUpperCase() : "?";
}

/** A steady colour for an app without a logo: the same app, the same colour,
 *  always (chosen from its name), so apps tell apart at a glance. */
export function tileColour(name: string): string {
  const palette = ["#5e5ce6", "#0a84ff", "#30b0c7", "#34c759", "#ff9f0a", "#ff6b3d", "#ff375f", "#bf5af2", "#8e8e93", "#a2845e"];
  let h = 0;
  for (const c of name.toLowerCase()) h = (h * 31 + c.codePointAt(0)!) >>> 0;
  return palette[h % palette.length];
}

/** A one-time code in groups to read it by (shown, never copied so): six
 *  digits as 3 + 3, eight as 4 + 4; other lengths whole. */
export function codeGroups(code: string): string[] {
  if (code.length === 6) return [code.slice(0, 3), code.slice(3)];
  if (code.length === 8) return [code.slice(0, 4), code.slice(4)];
  return [code];
}

/** The chat apps a reply can be written to (Rust decides for real: notif_ai.rs). */
export function replyAppOf(n: { appId: string; app: string }): "whatsapp" | "discord" | null {
  const id = n.appId.toLowerCase();
  const name = n.app.toLowerCase();
  if (id.includes("whatsapp") || name === "whatsapp" || name.startsWith("whatsapp ")) return "whatsapp";
  if (id.includes("discord") || name === "discord") return "discord";
  return null;
}

/** The summary's text as shown: plain lines (any Markdown marks dropped). */
export function plainSummary(text: string): string {
  return text
    .replace(/\*\*|__|`/g, "")
    .replace(/^\s*#+\s*/gm, "")
    .replace(/^\s*[-*•]\s+/gm, "· ")
    .trim();
}
