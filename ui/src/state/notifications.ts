// Windows notifications shown in the drop, fed by Rust (`astra://notifications`).
// `?notifications` in a plain browser fakes a few.

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, notificationsBridge, on, type NotificationAccess, type NotificationsPayload, type WinNotification } from "../shared/bridge";
import type { Catalog } from "../shared/i18n";

/** What just arrived, for the drop to show alone (ADR 0015). */
export interface Arrived {
  /** The newest of what arrived. */
  id: number;
  /** How many arrived since the drop last showed one (this one included). */
  count: number;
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
  /** Opens the app it came from; resolves false when that cannot be done. */
  open(id: number): Promise<boolean>;
  /** ASTRA stops showing this app. */
  mute(appId: string): Promise<boolean>;
  dispose(): void;
}

/** A logo for the fake notifications of a plain browser: a rounded tile with a drawing. */
function fakeLogo(bg: string, inner: string): string {
  return `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="${bg}"/>${inner}</svg>`)}`;
}

export function createNotificationsStore(_catalog: Catalog, onArrival: () => void): NotificationsStore {
  const [access, setAccess] = createSignal<NotificationAccess>("unspecified");
  const [items, setItems] = createSignal<WinNotification[]>([]);
  const [icons, setIcons] = createSignal<Record<string, string>>({});
  const [openable, setOpenable] = createSignal<Set<string>>(new Set());
  const [unread, setUnread] = createSignal(0);
  const [arrived, setArrived] = createSignal<Arrived | null>(null);

  const apply = (p: NotificationsPayload) => {
    setAccess(p.access);
    setItems(p.items);
    if (Object.keys(p.icons).length) setIcons((m) => ({ ...m, ...p.icons }));
    setOpenable(new Set((p.openable ?? []).map((a) => a.toLowerCase())));
    if (p.fresh.length) {
      setUnread((n) => n + p.fresh.length);
      // The newest of what just came (the list is newest first).
      const newest = p.items.find((n) => p.fresh.includes(n.id));
      if (newest) setArrived((a) => ({ id: newest.id, count: (a?.count ?? 0) + p.fresh.length }));
      onArrival();
    }
    // Something dismissed in Windows: never count more unread than there are.
    setUnread((n) => Math.min(n, p.items.length));
  };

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
      if (r.ok) setItems((l) => l.filter((n) => n.id !== id));
      return r.ok;
    },
    async mute(appId) {
      const r = await notificationsBridge.mute(appId);
      if (r.ok) setItems((l) => l.filter((n) => n.appId !== appId));
      return r.ok;
    },
    dispose: () => void unlisten.then((f) => f()),
  };
}
