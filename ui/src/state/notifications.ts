// Windows notifications shown in the drop, fed by Rust (`astra://notifications`).
// `?notifications` in a plain browser fakes a few; `?ring` a WhatsApp call;
// `?otp` an SMS with a verification code (`?otp=alnum`: letters and digits).

import { createMemo, createSignal, type Accessor } from "solid-js";
import { IS_TAURI, notificationsBridge, on, personalityBridge, type CallNote, type NotificationAccess, type NotificationsPayload, type WinNotification } from "../shared/bridge";
import type { Catalog } from "../shared/i18n";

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
  /** The notification's app is in the Start menu: tapping it opens the app. */
  openable(appId: string): boolean;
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
  dispose(): void;
}

/** A logo for the fake notifications of a plain browser: a rounded tile with a drawing. */
function fakeLogo(bg: string, inner: string): string {
  return `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${bg}"/>${inner}</svg>`)}`;
}

export function createNotificationsStore(_catalog: Catalog, onArrival: () => void, onRing: () => void = () => {}): NotificationsStore {
  const [access, setAccess] = createSignal<NotificationAccess>("unspecified");
  const [items, setItems] = createSignal<WinNotification[]>([]);
  const [icons, setIcons] = createSignal<Record<string, string>>({});
  const [openable, setOpenable] = createSignal<Set<string>>(new Set());
  const [unread, setUnread] = createSignal(0);
  const [arrived, setArrived] = createSignal<Arrived | null>(null);
  const [calls, setCalls] = createSignal<Record<string, CallNote>>({});
  const [otps, setOtps] = createSignal<Record<string, string>>({});
  const [rungId, setRungId] = createSignal<number | null>(null);
  /** Missed calls the user saw to (ids). */
  const [seenTo, setSeenTo] = createSignal<Set<number>>(new Set());

  const apply = (p: NotificationsPayload) => {
    setAccess(p.access);
    setItems(p.items);
    setCalls(p.calls ?? {});
    setOtps(p.otps ?? {});
    if (Object.keys(p.icons).length) setIcons((m) => ({ ...m, ...p.icons }));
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

  const latest = () => {
    const a = arrived();
    return a ? (items().find((n) => n.id === a.id) ?? null) : null;
  };
  const dismissMany = (ids: number[]) => {
    if (!ids.length) return;
    setItems((l) => l.filter((n) => !ids.includes(n.id)));
    setUnread((n) => Math.min(n, items().length));
    void notificationsBridge.dismiss(ids);
  };

  return {
    access,
    items,
    icon: (appId) => icons()[appId] ?? null,
    openable: (appId) => openable().has(appId.toLowerCase()),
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
      if (r.ok) setItems((l) => l.filter((n) => n.appId !== appId));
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
    dispose: () => void unlisten.then((f) => f()),
  };
}
