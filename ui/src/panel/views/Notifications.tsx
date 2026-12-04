// Windows notifications in the drop (ADR 0006, ADR 0015).
//
// - The list: grouped by app (newest group first), each group with its app's
//   icon, how many, "silence this app" and "clear"; long groups show their two
//   newest until expanded. Tapping a notification opens its app (when the app
//   is in the Start menu) and takes it away, as Windows does.
// - What just arrived: the drop opens on that one notification alone, with
//   Open, See all and ×.
// Dismissing here dismisses in Windows' notification centre too.

import { createEffect, createMemo, createSignal, For, on, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import type { WinNotification } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { NotificationsStore } from "../../state/notifications";
import type { ViewSpec } from "../Panel";
import { FOLDED, groups, initialOf, listHeight, tileColour, type Group } from "./notificationGroups";
import "./notifications.css";

const WIDTH = 440;

export function notificationsView(catalog: Catalog, store: NotificationsStore, open: Accessor<boolean>): ViewSpec {
  const [expanded, setExpanded] = createSignal<Set<string>>(new Set());
  const isExpanded = (appId: string) => expanded().has(appId);
  const toggle = (appId: string) =>
    setExpanded((s) => {
      const next = new Set(s);
      if (next.has(appId)) next.delete(appId);
      else next.add(appId);
      return next;
    });
  return {
    id: "notifications",
    get size() {
      return { width: WIDTH, height: listHeight(groups(store.items()), isExpanded) };
    },
    render: () => <NotificationsPanel catalog={catalog} store={store} open={open} expanded={isExpanded} toggle={toggle} />,
  };
}

/** What just arrived, alone. `seeAll` shows the list. */
export function arrivedView(catalog: Catalog, store: NotificationsStore, seeAll: () => void, close: () => void): ViewSpec {
  return {
    id: "arrived",
    size: { width: WIDTH, height: 132 },
    render: () => <Arrived catalog={catalog} store={store} seeAll={seeAll} close={close} />,
  };
}

export function Icon(props: { store: NotificationsStore; appId: string; app: string; size?: "small" }): JSX.Element {
  // A logo the WebView cannot draw (damaged, a format it lacks) falls back
  // to the initial instead of a broken picture; a new logo gets a new chance.
  const [broken, setBroken] = createSignal<string | null>(null);
  const src = () => {
    const s = props.store.icon(props.appId);
    return s && s !== broken() ? s : null;
  };
  return (
    <span class="nf-icon" classList={{ "nf-icon-small": props.size === "small", "nf-icon-plain": !src() }} style={src() ? undefined : { "--tile": tileColour(props.app || props.appId) }} aria-hidden="true">
      <Show when={src()} fallback={<span class="nf-initial">{initialOf(props.app || props.appId)}</span>}>
        {(url) => <img src={url()} alt="" draggable={false} onError={() => setBroken(url())} />}
      </Show>
    </span>
  );
}

const X_PATH = "M7.4 6 6 7.4 10.6 12 6 16.6 7.4 18l4.6-4.6 4.6 4.6 1.4-1.4-4.6-4.6L18 7.4 16.6 6 12 10.6Z";
const MUTE_PATH =
  "M12 3a5 5 0 0 0-5 5v3.2L5.3 14.6a1 1 0 0 0 .9 1.4h11.6l2.6 2.6 1.4-1.4L4.4 3.8 3 5.2l4.1 4.1M12 21a2.5 2.5 0 0 0 2.4-2H9.6A2.5 2.5 0 0 0 12 21Zm5-10V8a5 5 0 0 0-7.4-4.4L17 11Z";

/** "3 min ago" labels: a clock that ticks every half minute while the view is open. */
function useNow(): Accessor<number> {
  const [now, setNow] = createSignal(Date.now());
  const tick = window.setInterval(() => setNow(Date.now()), 30_000);
  onCleanup(() => window.clearInterval(tick));
  return now;
}

function NotificationsPanel(props: {
  catalog: Catalog;
  store: NotificationsStore;
  open: Accessor<boolean>;
  expanded: (appId: string) => boolean;
  toggle: (appId: string) => void;
}): JSX.Element {
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string | number>) => c.t(`notifications.${k}`, a);
  const now = useNow();
  const grouped = createMemo(() => groups(props.store.items()));
  // A line under the header for what just went wrong or right (an app that
  // cannot be opened, an app silenced).
  const [note, setNote] = createSignal<string | null>(null);
  let noteTimer = 0;
  const say = (text: string) => {
    setNote(text);
    window.clearTimeout(noteTimer);
    noteTimer = window.setTimeout(() => setNote(null), 4000);
  };
  const openOne = async (n: WinNotification) => {
    if (!props.store.openable(n.appId)) return;
    if (!(await props.store.open(n.id))) say(t("cantOpen", { app: n.app || t("unknownApp") }));
  };
  const mute = async (g: Group) => {
    if (await props.store.mute(g.appId)) say(t("muted", { app: g.app || t("unknownApp") }));
  };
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
      <Show when={note()}>
        <div class="nf-note" role="status">
          {note()}
        </div>
      </Show>
      <div class="nf-list scrolls" role="list" aria-live="polite">
        <For each={grouped()}>
          {(g, gi) => {
            const shown = () => (props.expanded(g.appId) ? g.items : g.items.slice(0, FOLDED));
            return (
              <div class="nf-group" role="group" aria-label={g.app || t("unknownApp")}>
                <div class="nf-group-head">
                  <Icon store={props.store} appId={g.appId} app={g.app} size="small" />
                  <span class="nf-app">{g.app || t("unknownApp")}</span>
                  <Show when={g.items.length > 1}>
                    <span class="nf-group-count">{g.items.length}</span>
                  </Show>
                  <span class="nf-grow" />
                  <button class="nf-tool" aria-label={t("mute")} title={t("muteHint")} onClick={() => void mute(g)}>
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d={MUTE_PATH} />
                    </svg>
                  </button>
                  <button class="nf-tool" aria-label={t("clearApp")} title={t("clearApp")} onClick={() => props.store.dismissMany(g.items.map((n) => n.id))}>
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d={X_PATH} />
                    </svg>
                  </button>
                </div>
                <For each={shown()}>
                  {(n, i) => {
                    const can = () => props.store.openable(n.appId);
                    return (
                      <div
                        class="nf-card"
                        classList={{ "nf-can-open": can() }}
                        style={{ "--i": gi() * 2 + i() }}
                        role="listitem"
                        tabIndex={can() ? 0 : undefined}
                        title={can() ? t("openHint", { app: n.app || t("unknownApp") }) : undefined}
                        onClick={() => void openOne(n)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") void openOne(n);
                        }}
                      >
                        <div class="nf-body">
                          <div class="nf-line">
                            <strong class="nf-head-text">{n.title || n.app}</strong>
                            <span class="nf-when">{c.ago(n.createdAtMs, now(), "short")}</span>
                          </div>
                          <Show when={n.body}>
                            <div class="nf-text">{n.body}</div>
                          </Show>
                        </div>
                        <button
                          class="nf-x"
                          aria-label={t("dismiss")}
                          title={t("dismiss")}
                          onClick={(e) => {
                            e.stopPropagation();
                            props.store.dismiss(n.id);
                          }}
                        >
                          <svg viewBox="0 0 24 24" aria-hidden="true">
                            <path d={X_PATH} />
                          </svg>
                        </button>
                      </div>
                    );
                  }}
                </For>
                <Show when={g.items.length > FOLDED}>
                  <button class="nf-more" onClick={() => props.toggle(g.appId)}>
                    {props.expanded(g.appId) ? t("less") : t("more", { count: g.items.length - FOLDED })}
                  </button>
                </Show>
              </div>
            );
          }}
        </For>
      </div>
    </div>
  );
}

function Arrived(props: { catalog: Catalog; store: NotificationsStore; seeAll: () => void; close: () => void }): JSX.Element {
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string | number>) => c.t(`notifications.${k}`, a);
  const [failed, setFailed] = createSignal(false);
  // "Cannot open" is about the one it was tried on: another arriving in its
  // place starts without it (it named the new one's app).
  createEffect(on(() => props.store.latest()?.id, () => setFailed(false), { defer: true }));
  const now = useNow();
  const others = () => props.store.items().length - 1;
  return (
    <Show when={props.store.latest()}>
      {(n) => {
        const can = () => props.store.openable(n().appId);
        const open = async () => {
          if (!can()) return;
          if (await props.store.open(n().id)) props.close();
          else setFailed(true);
        };
        return (
          <div class="nf-one">
            <div
              class="nf-one-main"
              classList={{ "nf-can-open": can() }}
              role={can() ? "button" : undefined}
              tabIndex={can() ? 0 : undefined}
              onClick={() => void open()}
              onKeyDown={(e) => {
                if (e.key === "Enter") void open();
              }}
            >
              <Icon store={props.store} appId={n().appId} app={n().app} />
              <div class="nf-body">
                <div class="nf-meta">
                  <span class="nf-app">{n().app || t("unknownApp")}</span>
                  <span class="nf-when">{c.ago(n().createdAtMs, now(), "short")}</span>
                </div>
                <div class="nf-one-text">
                  <strong>{n().title}</strong>
                  <Show when={n().body}>
                    <span> {n().body}</span>
                  </Show>
                </div>
              </div>
            </div>
            <div class="nf-one-actions">
              <Show when={failed()}>
                <span class="nf-one-note">{t("cantOpen", { app: n().app || t("unknownApp") })}</span>
              </Show>
              <span class="nf-grow" />
              <Show when={others() > 0}>
                <button class="nf-clear" onClick={() => props.seeAll()}>
                  {t("seeAll", { count: props.store.items().length })}
                </button>
              </Show>
              <Show when={can()}>
                <button class="nf-clear nf-primary" onClick={() => void open()}>
                  {t("open")}
                </button>
              </Show>
              <button
                class="nf-tool"
                aria-label={t("dismiss")}
                title={t("dismiss")}
                onClick={() => {
                  props.store.dismiss(n().id);
                  props.store.clearArrived();
                  props.close();
                }}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d={X_PATH} />
                </svg>
              </button>
            </div>
          </div>
        );
      }}
    </Show>
  );
}
