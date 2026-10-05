// Windows notifications shown in the drop, fed by Rust (`astra://notifications`).
// `?notifications` in a plain browser fakes a few.

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, notificationsBridge, on, type NotificationAccess, type NotificationsPayload, type WinNotification } from "../shared/bridge";
import type { Catalog } from "../shared/i18n";

export interface NotificationsStore {
  access: Accessor<NotificationAccess>;
  items: Accessor<WinNotification[]>;
  icon(appId: string): string | null;
  /** Arrived since the panel last showed them. */
  unread: Accessor<number>;
  markRead(): void;
  dismiss(id: number): void;
  clear(): void;
  dispose(): void;
}

export function createNotificationsStore(_catalog: Catalog, onArrival: () => void): NotificationsStore {
  const [access, setAccess] = createSignal<NotificationAccess>("unspecified");
  const [items, setItems] = createSignal<WinNotification[]>([]);
  const [icons, setIcons] = createSignal<Record<string, string>>({});
  const [unread, setUnread] = createSignal(0);

  const apply = (p: NotificationsPayload) => {
    setAccess(p.access);
    setItems(p.items);
    if (Object.keys(p.icons).length) setIcons((m) => ({ ...m, ...p.icons }));
    if (p.fresh.length) {
      setUnread((n) => n + p.fresh.length);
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
        { id: 3, appId: "Outlook", app: "Outlook", title: "Lucía Martín", body: "¿Movemos la reunión de mañana a las 10?", createdAtMs: now - 60_000 },
        { id: 2, appId: "Teams", app: "Microsoft Teams", title: "Equipo de diseño", body: "Nuevo mensaje en #lanzamiento", createdAtMs: now - 1_200_000 },
        { id: 1, appId: "Outlook", app: "Outlook", title: "Factura de octubre", body: "Tu factura ya está disponible.", createdAtMs: now - 7_200_000 },
      ],
      icons: {},
      fresh: [3],
      apps: { Outlook: "Outlook", Teams: "Microsoft Teams" },
    });
  }

  return {
    access,
    items,
    icon: (appId) => icons()[appId] ?? null,
    unread,
    markRead: () => setUnread(0),
    dismiss(id) {
      setItems((l) => l.filter((n) => n.id !== id));
      void notificationsBridge.dismiss([id]);
    },
    clear() {
      const ids = items().map((n) => n.id);
      setItems([]);
      setUnread(0);
      void notificationsBridge.dismiss(ids);
    },
    dispose: () => void unlisten.then((f) => f()),
  };
}
