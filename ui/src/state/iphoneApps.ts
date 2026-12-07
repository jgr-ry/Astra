// The iPhone's apps behind Phone Link's notifications (crates/astra-core/src/
// phone_link.rs finds them; Settings › iPhone, «Avisos del iPhone con su
// app»). Rust sends, per notification, the iPhone app and the text without
// its name; here each one becomes a notification of that app — its own group
// in the drop, its logo, an «iPhone» badge — while opening it still opens
// Phone Link (the app Windows knows) and muting it mutes that iPhone app only.
//
// The logos are simple drawings of ASTRA's own on each app's colour (a
// bubble, a plane, a handset…), not the apps' trademarks; an app outside this
// set shows its initial on its colour, as every app without a logo does.

import type { PhoneApp, WinNotification } from "../shared/bridge";

/** ASTRA's ids for iPhone apps start so (never a Windows app id). */
export const IPHONE_PREFIX = "iphone:";

export function isIphoneApp(appId: string): boolean {
  return appId.startsWith(IPHONE_PREFIX);
}

/** The apps with a drawing (Rust's `phone_link` keys). */
export const IPHONE_KEYS = [
  "messages",
  "phone",
  "facetime",
  "mail",
  "calendar",
  "reminders",
  "findmy",
  "whatsapp",
  "telegram",
  "instagram",
  "signal",
  "messenger",
  "gmail",
  "outlook",
] as const;
export type IphoneKey = (typeof IPHONE_KEYS)[number];

const W = "#fff";
/** Each app's tile: its colour (or a gradient's two) and a drawing on a 32 × 32 grid. */
const DRAWINGS: Record<IphoneKey, { bg: string | [string, string]; art: string }> = {
  // A speech bubble.
  messages: { bg: "#34c759", art: `<path d="M16 8c-5 0-9 3.1-9 7.1 0 2.3 1.3 4.3 3.4 5.6-.2 1.3-.9 2.5-1.9 3.4 2 0 3.7-.7 4.9-1.9.8.2 1.7.3 2.6.3 5 0 9-3.2 9-7.2S21 8 16 8Z" fill="${W}"/>` },
  // A handset.
  phone: { bg: "#34c759", art: `<path d="M11.4 8.5c.5-.4 1.2-.3 1.6.2l1.9 2.7c.3.5.3 1.1-.1 1.5l-1.2 1.2c.9 1.8 2.3 3.2 4.1 4.1l1.2-1.2c.4-.4 1-.5 1.5-.1l2.7 1.9c.5.4.6 1.1.2 1.6l-1.2 1.6c-.6.8-1.7 1.1-2.6.7-4.2-1.7-7.6-5.1-9.3-9.3-.4-.9-.1-2 .7-2.6Z" fill="${W}"/>` },
  // A video camera.
  facetime: { bg: "#34c759", art: `<rect x="7" y="11" width="12.5" height="10" rx="2.4" fill="${W}"/><path d="m20.5 14.6 4.5-2.8v8.4l-4.5-2.8Z" fill="${W}"/>` },
  // An envelope.
  mail: { bg: "#0a84ff", art: `<rect x="7" y="10" width="18" height="12.5" rx="2" fill="${W}"/><path d="m7.8 11 8.2 6.4 8.2-6.4" stroke="#0a84ff" stroke-width="1.6" fill="none" stroke-linejoin="round"/>` },
  // A page with a red band and its days.
  calendar: {
    bg: "#f2f2f7",
    art: `<rect x="7" y="8" width="18" height="16" rx="2.6" fill="${W}" stroke="#d1d1d6"/><path d="M7 10.6A2.6 2.6 0 0 1 9.6 8h12.8A2.6 2.6 0 0 1 25 10.6V12H7Z" fill="#ff3b30"/><g fill="#3a3a3c"><rect x="10" y="14.5" width="2.4" height="2.4" rx=".6"/><rect x="14.8" y="14.5" width="2.4" height="2.4" rx=".6"/><rect x="19.6" y="14.5" width="2.4" height="2.4" rx=".6"/><rect x="10" y="19" width="2.4" height="2.4" rx=".6"/><rect x="14.8" y="19" width="2.4" height="2.4" rx=".6"/></g>`,
  },
  // Three coloured rings and their lines.
  reminders: {
    bg: "#f2f2f7",
    art: `<g fill="none" stroke-width="1.8"><circle cx="10" cy="10.5" r="2" stroke="#0a84ff"/><circle cx="10" cy="16" r="2" stroke="#ff3b30"/><circle cx="10" cy="21.5" r="2" stroke="#ff9f0a"/></g><g stroke="#8e8e93" stroke-width="1.6" stroke-linecap="round"><path d="M14.5 10.5H24M14.5 16H24M14.5 21.5H22"/></g>`,
  },
  // Rings around a dot (something being found).
  findmy: { bg: "#34c759", art: `<g fill="none" stroke="${W}" stroke-width="1.8"><circle cx="16" cy="16" r="8.5" opacity=".55"/><circle cx="16" cy="16" r="5"/></g><circle cx="16" cy="16" r="2" fill="${W}"/>` },
  // A round bubble, drawn as a ring with its tail.
  whatsapp: { bg: "#25d366", art: `<path d="M16 7.8a8.2 8.2 0 0 0-7.1 12.3L7.8 24.2l4.2-1.1A8.2 8.2 0 1 0 16 7.8Z" fill="none" stroke="${W}" stroke-width="2"/><circle cx="16" cy="16" r="2.4" fill="${W}"/>` },
  // A paper plane.
  telegram: { bg: "#2aabee", art: `<path d="m7.5 15.6 16-6.4c.7-.3 1.4.3 1.2 1.1l-2.7 12.8c-.2.8-1.1 1.1-1.8.6l-4.2-3.1-2.1 2c-.3.3-.8.1-.8-.3v-3.2l7.2-6.6-9 5.6-3.7-1.2c-.8-.3-.8-1.1-.1-1.3Z" fill="${W}"/>` },
  // A camera outline on a warm gradient.
  instagram: {
    bg: ["#f9a334", "#c2307d"],
    art: `<rect x="8.5" y="8.5" width="15" height="15" rx="4.4" fill="none" stroke="${W}" stroke-width="2"/><circle cx="16" cy="16" r="3.6" fill="none" stroke="${W}" stroke-width="2"/><circle cx="20.6" cy="11.4" r="1.1" fill="${W}"/>`,
  },
  // A bubble inside a dotted ring.
  signal: {
    bg: "#3a76f0",
    art: `<circle cx="16" cy="16" r="9" fill="none" stroke="${W}" stroke-width="1.6" stroke-dasharray="2.6 1.6"/><path d="M16 10.4a5.6 5.6 0 0 0-4.8 8.5l-.7 2.6 2.6-.7A5.6 5.6 0 1 0 16 10.4Z" fill="${W}"/>`,
  },
  // A bubble with a zigzag.
  messenger: {
    bg: ["#2a7bff", "#a23bff"],
    art: `<path d="M16 7.5c-4.9 0-8.5 3.5-8.5 8 0 2.5 1.1 4.6 3 6.1v3l2.8-1.5c.8.2 1.7.4 2.7.4 4.9 0 8.5-3.5 8.5-8s-3.6-8-8.5-8Z" fill="${W}"/><path d="m10.8 18.2 3.4-3.6 2.2 1.8 3-1.8-3.4 3.6-2.2-1.8Z" fill="#6a5bff"/>`,
  },
  // An envelope whose flap is a red V.
  gmail: { bg: "#f2f2f7", art: `<rect x="7" y="10" width="18" height="12.5" rx="2" fill="${W}" stroke="#d1d1d6"/><path d="M8 11.2 16 17.4l8-6.2" stroke="#ea4335" stroke-width="2.2" fill="none" stroke-linejoin="round"/>` },
  // A blue envelope with a ring.
  outlook: { bg: "#0a64c8", art: `<rect x="12" y="10" width="13" height="12" rx="1.8" fill="${W}" opacity=".75"/><rect x="7" y="9.5" width="11" height="13" rx="2" fill="${W}"/><circle cx="12.5" cy="16" r="3" fill="none" stroke="#0a64c8" stroke-width="1.8"/>` },
};

/** The app's logo as a `data:` URL (an SVG tile), for a known key. */
export function iphoneLogo(key: string | null | undefined): string | null {
  if (!key || !(IPHONE_KEYS as readonly string[]).includes(key)) return null;
  const d = DRAWINGS[key as IphoneKey];
  const [fill, defs] = Array.isArray(d.bg)
    ? [`url(#g)`, `<defs><linearGradient id="g" x1="0" y1="1" x2="1" y2="0"><stop offset="0" stop-color="${d.bg[0]}"/><stop offset="1" stop-color="${d.bg[1]}"/></linearGradient></defs>`]
    : [d.bg, ""];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">${defs}<rect width="32" height="32" rx="8" fill="${fill}"/>${d.art}</svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

/** Where an iPhone app's notifications came from in Windows (Phone Link). */
export interface Via {
  appId: string;
  app: string;
}

/** The notifications as the drop shows them: each Phone Link one Rust named
 *  an iPhone app for becomes that app's (its id of ASTRA's, its name, its text
 *  without the app's name); `via` says which Windows app each iPhone app
 *  stands for (to open it, to tell whether it can be). `nameOf`: the app's
 *  name in the UI's language for a known key, else the name Rust read. */
export function asIphoneApps(
  items: WinNotification[],
  iphone: Record<string, PhoneApp>,
  nameOf: (p: PhoneApp) => string,
): { items: WinNotification[]; via: Record<string, Via> } {
  const via: Record<string, Via> = {};
  const out = items.map((n) => {
    const p = iphone[String(n.id)];
    if (!p) return n;
    via[p.appId] ??= { appId: n.appId, app: n.app };
    return { ...n, appId: p.appId, app: nameOf(p), title: p.title, body: p.body };
  });
  return { items: out, via };
}
