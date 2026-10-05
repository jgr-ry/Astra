// Windows notifications in the drop: newest first, grouped by app, each one a
// small card with the app's icon. Dismissing one here dismisses it in Windows'
// notification centre too.

import { createMemo, For, Show, type Accessor, type JSX } from "solid-js";
import type { WinNotification } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { NotificationsStore } from "../../state/notifications";
import type { ViewSpec } from "../Panel";
import "./notifications.css";

const WIDTH = 440;
/** A card with its two lines of text (notifications.css). */
const CARD = 74;
const MAX_HEIGHT = 420;

export function notificationsView(catalog: Catalog, store: NotificationsStore, open: Accessor<boolean>): ViewSpec {
  return {
    id: "notifications",
    get size() {
      const n = Math.max(1, store.items().length);
      return { width: WIDTH, height: Math.min(MAX_HEIGHT, 58 + n * (CARD + 6) + 26) };
    },
    render: () => <NotificationsPanel catalog={catalog} store={store} open={open} />,
  };
}

/** Consecutive notifications from the same app sit together. */
function groups(items: WinNotification[]): { appId: string; app: string; items: WinNotification[] }[] {
  const out: { appId: string; app: string; items: WinNotification[] }[] = [];
  for (const n of items) {
    const last = out[out.length - 1];
    if (last && last.appId === n.appId) last.items.push(n);
    else out.push({ appId: n.appId, app: n.app, items: [n] });
  }
  return out;
}

function NotificationsPanel(props: { catalog: Catalog; store: NotificationsStore; open: Accessor<boolean> }): JSX.Element {
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string | number>) => c.t(`notifications.${k}`, a);
  const grouped = createMemo(() => groups(props.store.items()));
  return (
    <div class="nf">
      <div class="nf-head">
        <span class="nf-title">{t("title")}</span>
        <span class="nf-count">{t("count", { count: props.store.items().length })}</span>
        <span class="nf-grow" />
        <Show when={props.store.items().length > 1}>
          <button class="nf-clear" onClick={() => props.store.clear()}>
            {t("clearAll")}
          </button>
        </Show>
      </div>
      <div class="nf-list scrolls" role="list" aria-live="polite">
        <For each={grouped()}>
          {(g) => (
            <div class="nf-group" role="group" aria-label={g.app || t("unknownApp")}>
              <For each={g.items}>
                {(n) => (
                  <div class="nf-card" role="listitem">
                    <span class="nf-icon" aria-hidden="true">
                      <Show when={props.store.icon(n.appId)} fallback={<span class="nf-initial">{(n.app || "?").slice(0, 1).toUpperCase()}</span>}>
                        {(src) => <img src={src()} alt="" draggable={false} />}
                      </Show>
                    </span>
                    <div class="nf-body">
                      <div class="nf-meta">
                        <span class="nf-app">{n.app || t("unknownApp")}</span>
                        <span class="nf-when">{c.ago(n.createdAtMs, Date.now(), "short")}</span>
                      </div>
                      <div class="nf-text">
                        <strong>{n.title}</strong>
                        <Show when={n.body}>
                          <span> {n.body}</span>
                        </Show>
                      </div>
                    </div>
                    <button class="nf-x" aria-label={t("dismiss")} title={t("dismiss")} onClick={() => props.store.dismiss(n.id)}>
                      <svg viewBox="0 0 24 24" aria-hidden="true">
                        <path d="M7.4 6 6 7.4 10.6 12 6 16.6 7.4 18l4.6-4.6 4.6 4.6 1.4-1.4-4.6-4.6L18 7.4 16.6 6 12 10.6Z" />
                      </svg>
                    </button>
                  </div>
                )}
              </For>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
