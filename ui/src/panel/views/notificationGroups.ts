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
