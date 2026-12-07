// Windows notifications shown in the drop, fed by Rust (`astra://notifications`).
// `?notifications` in a plain browser fakes a few; `?ring` a WhatsApp call;
// `?otp` an SMS with a verification code (`?otp=alnum`: letters and digits);
// `?reply` a WhatsApp message just arrived;
// `?package=out|delivered|today|pickup` a parcel's news from Amazon or Correos;
// `?iphone` the iPhone's notifications through Phone Link, each as its app
// (`?iphone=ring` a call ringing, `=missed` one missed, `=otp` a code by SMS);
// `&faces` adds the photos «Fotos de los contactos» finds (Marta, Lucía Martín).

import { createMemo, createSignal, type Accessor } from "solid-js";
import { IS_TAURI, notificationsBridge, on, personalityBridge, type CallNote, type Face, type NotificationAccess, type NotificationsPayload, type Parcel, type PhoneApp, type WinNotification } from "../shared/bridge";
import type { Catalog } from "../shared/i18n";
import { asIphoneApps, iphoneLogo, isIphoneApp, type Via } from "./iphoneApps";

/** What just arrived, for the drop to show alone (ADR 0015). */
export interface Arrived {
  /** The newest of what arrived. */
  id: number;
  /** How many arrived since the drop last showed one (this one included). */
  count: number;
}

/** A notification that is a call, with what the drop needs of it. */
export interface Call {
  id: number;
  appId: string;
  app: string;
  who: string;
  video: boolean;
}

/** The newest call of `items` (newest first) that `pick` wants. */
export function callIn(items: WinNotification[], calls: Record<string, CallNote>, pick: (c: CallNote, id: number) => boolean): Call | null {
  for (const n of items) {
    const c = calls[String(n.id)];
    if (c && pick(c, n.id)) return { id: n.id, appId: n.appId, app: n.app, who: c.who, video: c.video };
  }
  return null;
}

export interface NotificationsStore {
  access: Accessor<NotificationAccess>;
  items: Accessor<WinNotification[]>;
  icon(appId: string): string | null;
  /** The notification's app is in the Start menu: tapping it opens the app
   *  (an iPhone app's: Phone Link). */
  openable(appId: string): boolean;
  /** The app is one of the iPhone's, through Phone Link (its «iPhone» badge). */
  iphone(appId: string): boolean;
  /** The Windows app an iPhone app's notifications came through (Phone Link). */
  via(appId: string): Via | null;
  /** Arrived since the panel last showed them. */
  unread: Accessor<number>;
  markRead(): void;
  /** What just arrived (cleared when the drop closes or it is gone). */
  arrived: Accessor<Arrived | null>;
  /** The notification `arrived` points at, while it is still there. */
  latest: Accessor<WinNotification | null>;
  clearArrived(): void;
  dismiss(id: number): void;
  dismissMany(ids: number[]): void;
  clear(): void;
  /** A call ringing now (the newest), while Windows still shows it. */
  ringing: Accessor<Call | null>;
  /** The ringing call the drop opened big for (Rust said: not in quiet, not
   *  over a full-screen app); null once it stops. */
  rung: Accessor<Call | null>;
  /** The newest call missed while ASTRA watched, until the user deals with it. */
  missed: Accessor<Call | null>;
  /** The missed call was seen to (its app opened, its pill tapped). */
  clearMissed(): void;
  /** The call ringing becomes the one the drop shows big (its pill tapped);
   *  false when none rings. */
  showRinging(): boolean;
  /** Opens the app it came from; resolves false when that cannot be done.
   *  A call still ringing stays (its Windows banner answers it). */
  open(id: number): Promise<boolean>;
  /** ASTRA stops showing this app. */
  mute(appId: string): Promise<boolean>;
  /** The one-time code notification `id` carries (Rust found it), if any. */
  code(id: number): string | null;
  /** Copies that code (Rust puts it on the clipboard, out of every history);
   *  false when it could not. */
  copyCode(id: number): Promise<boolean>;
  /** The parcel's news notification `id` carries (Rust read it), if any. */
  parcel(id: number): Parcel | null;
  /** Who notification `id` is from, as the iCloud contacts know them
   *  («Fotos de los contactos»): their name and photo; null otherwise. */
  face(id: number): Face | null;
  /** The newest parcel news worth the island now (parcelNow). */
  parcelNow: Accessor<{ n: WinNotification; parcel: Parcel } | null>;
  dispose(): void;
}

/** How long each parcel news stays in the island: what arrives today until
 *  the day is over (or it is delivered), a delivery for two hours, a parcel
 *  waiting to be picked up or a failed attempt for a day. Shipped: never
 *  (it is not news for today). */
export function parcelNow(items: WinNotification[], parcels: Record<string, Parcel>, now: number): { n: WinNotification; parcel: Parcel } | null {
  for (const n of items) {
    const p = parcels[String(n.id)];
    if (!p) continue;
    const age = now - n.createdAtMs;
    const today = new Date(n.createdAtMs).toDateString() === new Date(now).toDateString();
    const fresh =
      p.status === "arriving" || p.status === "out" ? today : p.status === "delivered" ? age < 2 * 3_600_000 : p.status === "pickup" || p.status === "failed" ? age < 24 * 3_600_000 : false;
    if (fresh) return { n, parcel: p };
  }
  return null;
}

/** The apps' logos after a reading: new ones replace the old (a better logo
 *  that came later), and an empty one takes the app's logo back (it was
 *  Windows' generic picture): the app shows its initial. */
export function mergeIcons(known: Record<string, string>, incoming: Record<string, string>): Record<string, string> {
  const out = { ...known };
  for (const [app, url] of Object.entries(incoming)) {
    if (url) out[app] = url;
    else delete out[app];
  }
  return out;
}

/** A logo for the fake notifications of a plain browser: a rounded tile with a drawing. */
function fakeLogo(bg: string, inner: string): string {
  return `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${bg}"/>${inner}</svg>`)}`;
}

/** A stand-in photo for the preview's contacts: a soft gradient with a
 *  head and shoulders (no real person's face). */
function fakeFace(hue: number): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue} 70% 72%)"/><stop offset="1" stop-color="hsl(${hue + 40} 60% 46%)"/></linearGradient></defs><rect width="96" height="96" fill="url(#g)"/><circle cx="48" cy="38" r="17" fill="hsl(${hue} 40% 92%)" opacity=".92"/><path d="M14 96c3-20 17-31 34-31s31 11 34 31Z" fill="hsl(${hue} 40% 92%)" opacity=".92"/></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

/** The preview's contacts (`&faces`): who Rust would find, by the sender. */
const PREVIEW_FACES: Record<string, Face> = {
  Marta: { name: "Marta García López", photo: fakeFace(330) },
  "Lucía Martín": { name: "Lucía Martín", photo: fakeFace(200) },
  "+34 600 11 22 33": { name: "Marta García López", photo: fakeFace(330) },
};

/** What Rust adds with «Fotos de los contactos» on: the faces of the calls'
 *  callers and the iPhone messages' senders it knows. */
export function previewFaces(p: NotificationsPayload): NotificationsPayload {
  const faces: Record<string, Face> = {};
  for (const [id, c] of Object.entries(p.calls ?? {})) if (PREVIEW_FACES[c.who]) faces[id] = PREVIEW_FACES[c.who];
  for (const [id, a] of Object.entries(p.iphone ?? {})) if (!faces[id] && PREVIEW_FACES[a.title]) faces[id] = PREVIEW_FACES[a.title];
  return { ...p, faces };
}

/** A Phone Link notification as Rust reads it from the iPhone (preview). */
const PL = "Microsoft.YourPhone_8wekyb3d8bbwe!App";
const PL_WHATSAPP = "Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_net.whatsapp.WhatsApp";
const PL_LOGO = fakeLogo("#2d63d8", '<rect x="11" y="7" width="10" height="18" rx="2.2" fill="none" stroke="#fff" stroke-width="2"/><circle cx="16" cy="21.5" r="1.1" fill="#fff"/>');

/** The browser preview of the iPhone's notifications (`?iphone=…`): what
 *  Rust would send with «Avisos del iPhone con su app» on. */
function iphonePreview(kind: string, now: number): NotificationsPayload {
  const raw = (id: number, appId: string, title: string, body: string, ago: number): WinNotification => ({ id, appId, app: "Enlace Móvil", title, body, createdAtMs: now - ago });
  const app = (appId: string, key: string | null, name: string, title: string, body: string): PhoneApp => ({ appId, key, name, title, body });
  const base = { access: "allowed" as const, icons: { [PL]: PL_LOGO, [PL_WHATSAPP]: PL_LOGO }, apps: { [PL]: "Enlace Móvil", [PL_WHATSAPP]: "Enlace Móvil" }, openable: [PL, PL_WHATSAPP] };
  if (kind === "ring")
    return {
      ...base,
      items: [raw(60, PL, "Marta", "Llamada entrante", 2_000)],
      fresh: [60],
      calls: { "60": { ringing: true, who: "Marta", video: false, news: true } },
      ring: 60,
      iphone: { "60": app("iphone:phone", "phone", "Phone", "Marta", "Llamada entrante") },
    };
  if (kind === "missed")
    return {
      ...base,
      items: [raw(61, PL, "Teléfono", "Lucía Martín\nLlamada perdida", 30_000)],
      fresh: [],
      calls: { "61": { ringing: false, who: "Lucía Martín", video: false, news: true } },
      iphone: { "61": app("iphone:phone", "phone", "Teléfono", "Lucía Martín", "Llamada perdida") },
    };
  if (kind === "otp")
    return {
      ...base,
      items: [raw(62, PL, "Mensajes", "BBVA\nTu código de verificación es 482913. No lo compartas.", 3_000)],
      fresh: [62],
      otps: { "62": "482913" },
      iphone: { "62": app("iphone:messages", "messages", "Mensajes", "BBVA", "Tu código de verificación es 482913. No lo compartas.") },
    };
  return {
    ...base,
    items: [
      raw(57, PL_WHATSAPP, "Marta", "¿Bajas a cenar? Ya está la mesa puesta 🍝", 20_000),
      raw(56, PL, "Mensajes", "BBVA\nTu código de verificación es 482913", 90_000),
      raw(55, PL_WHATSAPP, "Familia", "Papá: Llego en 10 minutos", 300_000),
      raw(54, PL, "Teléfono", "Lucía Martín\nLlamada perdida", 600_000),
      { id: 53, appId: "Outlook", app: "Outlook", title: "Factura de octubre", body: "Tu factura ya está disponible.", createdAtMs: now - 900_000 },
      raw(52, PL, "Instagram", "sofia.rb\nHa indicado que le gusta tu foto.", 1_500_000),
      raw(51, PL, "Calendario", "Dentista\nHoy a las 17:00", 2_400_000),
      { ...raw(50, "Microsoft.YourPhone_8wekyb3d8bbwe!YourPhoneNotifications_com.revolut.revolut", "Pago con tarjeta", "12,50 € en Mercadona", 3_600_000), app: "Revolut" },
    ],
    icons: { ...base.icons, Outlook: fakeLogo("#0a64c8", '<rect x="8" y="10" width="16" height="12" rx="2" fill="#fff"/><path d="m8.5 11 7.5 6 7.5-6" stroke="#0a64c8" stroke-width="1.6" fill="none"/>') },
    apps: { ...base.apps, Outlook: "Outlook" },
    openable: [...base.openable, "Outlook"],
    fresh: [],
    calls: { "54": { ringing: false, who: "Lucía Martín", video: false, news: false } },
    otps: { "56": "482913" },
    iphone: {
      "57": app("iphone:whatsapp", "whatsapp", "WhatsApp", "Marta", "¿Bajas a cenar? Ya está la mesa puesta 🍝"),
      "56": app("iphone:messages", "messages", "Mensajes", "BBVA", "Tu código de verificación es 482913"),
      "55": app("iphone:whatsapp", "whatsapp", "WhatsApp", "Familia", "Papá: Llego en 10 minutos"),
      "54": app("iphone:phone", "phone", "Teléfono", "Lucía Martín", "Llamada perdida"),
      "52": app("iphone:instagram", "instagram", "Instagram", "sofia.rb", "Ha indicado que le gusta tu foto."),
      "51": app("iphone:calendar", "calendar", "Calendario", "Dentista", "Hoy a las 17:00"),
      "50": app("iphone:revolut", null, "Revolut", "Pago con tarjeta", "12,50 € en Mercadona"),
    },
  };
}

export function createNotificationsStore(catalog: Catalog, onArrival: () => void, onRing: () => void = () => {}): NotificationsStore {
  const [access, setAccess] = createSignal<NotificationAccess>("unspecified");
  /** Windows' notifications as Rust sends them. */
  const [raw, setItems] = createSignal<WinNotification[]>([]);
  /** The iPhone apps Rust named among them (the option on). */
  const [iphone, setIphone] = createSignal<Record<string, PhoneApp>>({});
  const nameOf = (p: PhoneApp) => {
    const key = `notifications.iphoneApp.${p.key}`;
    return p.key && catalog.has(key) ? catalog.t(key) : p.name;
  };
  // What the drop shows: each iPhone notification as its app's.
  const shown = createMemo(() => asIphoneApps(raw(), iphone(), nameOf));
  const items = () => shown().items;
  const keyOf = createMemo(() => {
    const m: Record<string, string | null> = {};
    for (const p of Object.values(iphone())) m[p.appId] = p.key;
    return m;
  });
  const [icons, setIcons] = createSignal<Record<string, string>>({});
  const [openable, setOpenable] = createSignal<Set<string>>(new Set());
  const [unread, setUnread] = createSignal(0);
  const [arrived, setArrived] = createSignal<Arrived | null>(null);
  const [calls, setCalls] = createSignal<Record<string, CallNote>>({});
  const [otps, setOtps] = createSignal<Record<string, string>>({});
  const [parcels, setParcels] = createSignal<Record<string, Parcel>>({});
  const [faces, setFaces] = createSignal<Record<string, Face>>({});
  const withFaces = !IS_TAURI && new URLSearchParams(location.search).has("faces");
  // A clock for the parcels' freshness (a minute is enough).
  const [minute, setMinute] = createSignal(Date.now());
  const minuteTick = window.setInterval(() => setMinute(Date.now()), 60_000);
  const [rungId, setRungId] = createSignal<number | null>(null);
  /** Missed calls the user saw to (ids). */
  const [seenTo, setSeenTo] = createSignal<Set<number>>(new Set());

  const apply = (given: NotificationsPayload) => {
    const p = withFaces ? previewFaces(given) : given;
    setAccess(p.access);
    setFaces(p.faces ?? {});
    setItems(p.items);
    setIphone(p.iphone ?? {});
    setCalls(p.calls ?? {});
    setOtps(p.otps ?? {});
    setParcels(p.parcels ?? {});
    if (Object.keys(p.icons).length) setIcons((m) => mergeIcons(m, p.icons));
    setOpenable(new Set((p.openable ?? []).map((a) => a.toLowerCase())));
    const ring = p.ring ?? null;
    // A call ringing is not "what just arrived": it has a page of its own.
    const fresh = p.fresh.filter((id) => id !== ring);
    if (fresh.length) {
      setUnread((n) => n + fresh.length);
      // The newest of what just came (the list is newest first).
      const newest = p.items.find((n) => fresh.includes(n.id));
      if (newest) setArrived((a) => ({ id: newest.id, count: (a?.count ?? 0) + fresh.length }));
      onArrival();
    }
    // Last, so the call's page wins over what arrived with it.
    if (ring !== null && p.items.some((n) => n.id === ring)) {
      setRungId(ring);
      onRing();
    }
    // Something dismissed in Windows: never count more unread than there are.
    setUnread((n) => Math.min(n, p.items.length));
  };
  const ringing = createMemo(() => callIn(items(), calls(), (c) => c.ringing));
  const rung = createMemo(() => {
    const r = ringing();
    return r && r.id === rungId() ? r : null;
  });
  const missed = createMemo(() => callIn(items(), calls(), (c, id) => !c.ringing && c.news && !seenTo().has(id)));

  const unlisten = on<NotificationsPayload>("astra://notifications", apply);
  void notificationsBridge.snapshot().then((p) => p && apply(p));
  if (!IS_TAURI && new URLSearchParams(location.search).has("notifications")) {
    const now = Date.now();
    apply({
      access: "allowed",
      items: [
        { id: 4, appId: "WhatsApp", app: "WhatsApp", title: "Marta", body: "¿Bajas a cenar? Ya está la mesa puesta 🍝", createdAtMs: now - 20_000 },
        { id: 3, appId: "Outlook", app: "Outlook", title: "Lucía Martín", body: "¿Movemos la reunión de mañana a las 10?", createdAtMs: now - 60_000 },
        { id: 2, appId: "Teams", app: "Microsoft Teams", title: "Equipo de diseño", body: "Nuevo mensaje en #lanzamiento", createdAtMs: now - 1_200_000 },
        { id: 1, appId: "Outlook", app: "Outlook", title: "Factura de octubre", body: "Tu factura ya está disponible.", createdAtMs: now - 7_200_000 },
      ],
      // Stand-in logos (plain drawings), so the notch shows an app's logo here too.
      icons: {
        WhatsApp: fakeLogo("#25d366", '<path d="M16 7.5a8.5 8.5 0 0 0-7.3 12.8L7.5 24.5l4.3-1.1A8.5 8.5 0 1 0 16 7.5Z" fill="#fff"/>'),
        Outlook: fakeLogo("#0a64c8", '<rect x="8" y="10" width="16" height="12" rx="2" fill="#fff"/><path d="m8.5 11 7.5 6 7.5-6" stroke="#0a64c8" stroke-width="1.6" fill="none"/>'),
      },
      fresh: [4],
      apps: { Outlook: "Outlook", Teams: "Microsoft Teams", WhatsApp: "WhatsApp" },
      openable: ["Outlook", "WhatsApp"],
    });
  }

  // `?ring` (`=video`) or `?ring=missed` in a plain browser: a WhatsApp call.
  const fakeCall = !IS_TAURI ? new URLSearchParams(location.search).get("ring") : null;
  if (fakeCall !== null) {
    const now = Date.now();
    const ring = fakeCall !== "missed";
    apply({
      access: "allowed",
      items: [{ id: 9, appId: "WhatsApp", app: "WhatsApp", title: "Marta", body: ring ? (fakeCall === "video" ? "Videollamada entrante" : "Llamada de voz entrante") : "Llamada de voz perdida", createdAtMs: now - 2_000 }],
      icons: { WhatsApp: fakeLogo("#25d366", '<path d="M16 7.5a8.5 8.5 0 0 0-7.3 12.8L7.5 24.5l4.3-1.1A8.5 8.5 0 1 0 16 7.5Z" fill="#fff"/>') },
      fresh: ring ? [9] : [],
      apps: { WhatsApp: "WhatsApp" },
      openable: ["WhatsApp"],
      calls: { "9": { ringing: ring, who: "Marta", video: fakeCall === "video", news: true } },
      ring: ring ? 9 : null,
    });
  }

  // `?otp` in a plain browser: a code by SMS through Phone Link, just arrived.
  const fakeOtp = !IS_TAURI ? new URLSearchParams(location.search).get("otp") : null;
  if (fakeOtp !== null) {
    const now = Date.now();
    const alnum = fakeOtp === "alnum";
    const code = alnum ? "7Y2KQ9" : "482913";
    // A moment after start, as one arriving (the closed drop forgets what
    // arrived while it settles).
    window.setTimeout(() => apply({
      access: "allowed",
      items: [
        {
          id: 21,
          appId: "Microsoft.YourPhone",
          app: "Enlace Móvil",
          title: alnum ? "Steam" : "BBVA",
          body: alnum ? `Tu código de Steam Guard: ${code}` : `Tu clave de un solo uso para la operación de 49,90 EUR en AMAZON es ${code}. No la compartas.`,
          createdAtMs: now - 4_000,
        },
      ],
      icons: { "Microsoft.YourPhone": fakeLogo("#2d63d8", '<rect x="11" y="7" width="10" height="18" rx="2.2" fill="none" stroke="#fff" stroke-width="2"/><circle cx="16" cy="21.5" r="1.1" fill="#fff"/>') },
      fresh: [21],
      apps: { "Microsoft.YourPhone": "Enlace Móvil" },
      openable: ["Microsoft.YourPhone"],
      otps: { "21": code },
    }), 600);
  }

  // `?reply` in a plain browser: a WhatsApp message just arrived.
  if (!IS_TAURI && new URLSearchParams(location.search).has("reply")) {
    const now = Date.now();
    window.setTimeout(() => apply({
      access: "allowed",
      items: [
        { id: 31, appId: "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", app: "WhatsApp", title: "Marta", body: "¿Bajas a las 9 a cenar? Ya está la mesa puesta 🍝", createdAtMs: now - 3_000 },
        { id: 30, appId: "Outlook", app: "Outlook", title: "Lucía Martín", body: "¿Movemos la reunión de mañana a las 10?", createdAtMs: now - 600_000 },
      ],
      icons: { "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App": fakeLogo("#25d366", '<path d="M16 7.5a8.5 8.5 0 0 0-7.3 12.8L7.5 24.5l4.3-1.1A8.5 8.5 0 1 0 16 7.5Z" fill="#fff"/>') },
      fresh: [31],
      apps: { "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App": "WhatsApp", Outlook: "Outlook" },
      openable: ["5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", "Outlook"],
    }), 600);
  }

  // `?iphone` (`=ring|missed|otp`) in a plain browser: the iPhone's
  // notifications through Phone Link, each as its app.
  const fakeIphone = !IS_TAURI ? new URLSearchParams(location.search).get("iphone") : null;
  if (fakeIphone !== null) {
    const payload = iphonePreview(fakeIphone, Date.now());
    // One arriving comes a moment after start (the closed drop forgets what
    // arrived while it settles).
    if (payload.fresh.length) window.setTimeout(() => apply(payload), 600);
    else apply(payload);
  }

  // `?package=out|delivered|today|pickup` in a plain browser: a parcel's news.
  const fakeParcel = !IS_TAURI ? new URLSearchParams(location.search).get("package") : null;
  if (fakeParcel !== null) {
    const now = Date.now();
    const kind = (["out", "delivered", "arriving", "pickup"] as const).find((k) => k === fakeParcel) ?? (fakeParcel === "today" ? "arriving" : "out");
    const correos = kind === "pickup" || kind === "out";
    const text: Record<typeof kind, [string, string]> = {
      out: ["Tu envío está en reparto", "PQ4F6P0700012340128001P llegará hoy entre las 9:00 y las 14:00."],
      delivered: ["Entregado", "Tu paquete se ha entregado. Se dejó en el buzón."],
      arriving: ["Llega hoy", "Tu paquete con «Auriculares Sony WH-1000XM5» llega hoy."],
      pickup: ["Listo para recoger", "Tu envío está disponible para recoger en tu oficina."],
    };
    const appId = correos ? "Correos.App" : "com.amazon.shopping";
    apply({
      access: "allowed",
      items: [{ id: 41, appId, app: correos ? "Correos" : "Amazon", title: text[kind][0], body: text[kind][1], createdAtMs: now - 90_000 }],
      icons: correos
        ? { [appId]: fakeLogo("#ffcd00", '<path d="M8 12h16M8 16h16M8 20h10" stroke="#00256b" stroke-width="2.4" stroke-linecap="round"/>') }
        : { [appId]: fakeLogo("#232f3e", '<path d="M9 19c4 2.6 10 2.6 14 0" stroke="#ff9900" stroke-width="2" fill="none" stroke-linecap="round"/>') },
      fresh: [],
      apps: { [appId]: correos ? "Correos" : "Amazon" },
      openable: [appId],
      parcels: { "41": { carrier: correos ? "correos" : "amazon", status: kind } },
    });
  }

  const latest = () => {
    const a = arrived();
    return a ? (items().find((n) => n.id === a.id) ?? null) : null;
  };
  const via = (appId: string): Via | null => shown().via[appId] ?? null;
  const dismissMany = (ids: number[]) => {
    if (!ids.length) return;
    setItems((l) => l.filter((n) => !ids.includes(n.id)));
    setUnread((n) => Math.min(n, items().length));
    void notificationsBridge.dismiss(ids);
  };

  return {
    access,
    items,
    icon: (appId) => (isIphoneApp(appId) ? iphoneLogo(keyOf()[appId]) : icons()[appId] || null),
    openable: (appId) => openable().has((via(appId)?.appId ?? appId).toLowerCase()),
    iphone: isIphoneApp,
    via,
    unread,
    markRead: () => setUnread(0),
    arrived,
    latest,
    ringing,
    rung,
    missed,
    clearMissed() {
      const m = missed();
      if (m) setSeenTo((s) => new Set([...s, m.id]));
    },
    showRinging() {
      const r = ringing();
      if (r) setRungId(r.id);
      return r !== null;
    },
    clearArrived: () => setArrived(null),
    dismiss: (id) => dismissMany([id]),
    dismissMany,
    clear() {
      const ids = items().map((n) => n.id);
      setItems([]);
      setUnread(0);
      setArrived(null);
      void notificationsBridge.dismiss(ids);
    },
    async open(id) {
      const r = await notificationsBridge.open(id);
      if (r.ok && !calls()[String(id)]?.ringing) setItems((l) => l.filter((n) => n.id !== id));
      return r.ok;
    },
    async mute(appId) {
      const r = await notificationsBridge.mute(appId);
      // An iPhone app's go (those of its id of ASTRA's), not all of Phone Link's.
      const gone = new Set(items().filter((n) => n.appId === appId).map((n) => n.id));
      if (r.ok) setItems((l) => l.filter((n) => !gone.has(n.id)));
      return r.ok;
    },
    code: (id) => otps()[String(id)] ?? null,
    async copyCode(id) {
      // A plain browser has no clipboard of Rust's: the preview pretends.
      if (!IS_TAURI) return otps()[String(id)] !== undefined;
      const ok = (await notificationsBridge.copyCode(id).catch(() => false)) === true;
      // An achievement: the first code copied (Rust counts it, with them on).
      if (ok) void personalityBridge.bump("code");
      return ok;
    },
    parcel: (id) => parcels()[String(id)] ?? null,
    face: (id) => faces()[String(id)] ?? null,
    parcelNow: createMemo(() => parcelNow(items(), parcels(), minute())),
    dispose: () => {
      window.clearInterval(minuteTick);
      void unlisten.then((f) => f());
    },
  };
}
