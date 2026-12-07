// Windows notifications in the drop (ADR 0006, ADR 0015).
//
// - The list: grouped by app (newest group first), each group with its app's
//   icon, how many, "silence this app" and "clear"; long groups show their two
//   newest until expanded. Tapping a notification opens its app (when the app
//   is in the Start menu) and takes it away, as Windows does.
// - What just arrived: the drop opens on that one notification alone, with
//   Open, See all and ×. One carrying a one-time code (Rust found it:
//   astra-core otp.rs) shows the code big with Copy instead; Rust copies it,
//   out of every clipboard history.
// - «✦ Resumir» (with 4 or more): the AI's summary in a card above the list
//   (state/digest.ts); nothing goes to the AI before the click.
// Dismissing here dismisses in Windows' notification centre too.
// - The iPhone's apps (Settings › iPhone, state/iphoneApps.ts): a Phone Link
//   notification Rust named an iPhone app for shows as that app's, with an
//   «iPhone» badge; opening it opens Phone Link.
// - «Fotos de los contactos» (Settings › iPhone › iCloud): a message or a
//   call from someone in the iCloud contacts shows their photo (the app's
//   logo at its foot) and their name; anyone else, as before.

import { leave } from "../../shared/leave";
import { createEffect, createMemo, createSignal, For, on, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import type { Face, WinNotification } from "../../shared/bridge";
import type { DigestStore } from "../../state/digest";
import { DigestCard, SPARK_PATH } from "./DigestCard";
import type { Catalog } from "../../shared/i18n";
import type { NotificationsStore } from "../../state/notifications";
import type { ViewSpec } from "../Panel";
import { codeGroups, FOLDED, groups, initialOf, listHeight, tileColour, type Group } from "./notificationGroups";
import "./notifications.css";

const WIDTH = 440;
/** The summary card's room above the list. */
const DIGEST_HEIGHT = 152;
/** «Resumir» shows from this many notifications on. */
export const SUMMARY_FROM = 4;

/** What the AI may do here (Settings › Notifications). */
export interface NotificationsAi {
  digest: DigestStore;
  /** «Resumir» is on (and the chat's AI with it). */
  summary: () => boolean;
}

export function notificationsView(catalog: Catalog, store: NotificationsStore, open: Accessor<boolean>, ai?: NotificationsAi): ViewSpec {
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
      const card = ai && ai.digest.where() === "list" && ai.digest.state() !== "idle" ? DIGEST_HEIGHT : 0;
      return { width: WIDTH, height: Math.min(470, listHeight(groups(store.items()), isExpanded) + card) };
    },
    render: () => <NotificationsPanel catalog={catalog} store={store} open={open} expanded={isExpanded} toggle={toggle} ai={ai} />,
  };
}

/** What just arrived, alone. `seeAll` shows the list; `clears`: a copied
 *  code leaves the clipboard two minutes later (Settings, Windows). */
export function arrivedView(catalog: Catalog, store: NotificationsStore, seeAll: () => void, close: () => void, clears: () => boolean = () => false): ViewSpec {
  return {
    id: "arrived",
    size: { width: WIDTH, height: 132 },
    render: () => <Arrived catalog={catalog} store={store} seeAll={seeAll} close={close} clears={clears} />,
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

/** A contact's photo: it fades in once loaded; one that does not load is
 *  left out (the initial under it shows). */
export function Photo(props: { src: string | null; class?: string }): JSX.Element {
  const [loaded, setLoaded] = createSignal<string | null>(null);
  const [broken, setBroken] = createSignal<string | null>(null);
  const src = () => (props.src && props.src !== broken() ? props.src : null);
  return (
    <Show when={src()}>
      {(url) => (
        <img
          class={`nf-photo ${props.class ?? ""}`}
          data-in={loaded() === url() ? "" : undefined}
          src={url()}
          alt=""
          draggable={false}
          onLoad={() => setLoaded(url())}
          onError={() => setBroken(url())}
        />
      )}
    </Show>
  );
}

/** Who a notification is from, round: their photo over their initial, and
 *  (`badge`) the app's logo at its foot. */
export function FaceAvatar(props: { store: NotificationsStore; face: Face; appId: string; app: string; badge?: boolean; size?: "small" }): JSX.Element {
  return (
    <span class="nf-face" classList={{ "nf-face-small": props.size === "small" }} style={{ "--tile": tileColour(props.face.name) }} aria-hidden="true">
      <span class="nf-face-initial">{initialOf(props.face.name)}</span>
      <Photo src={props.face.photo} />
      <Show when={props.badge}>
        <span class="nf-face-badge">
          <Icon store={props.store} appId={props.appId} app={props.app} size="small" />
        </span>
      </Show>
    </span>
  );
}

/** The «iPhone» badge beside an iPhone app's name: it came through Phone Link. */
export function IphoneBadge(props: { catalog: Catalog; via?: string }): JSX.Element {
  return (
    <span class="nf-iphone" title={props.catalog.t("notifications.iphoneVia", { app: props.via ?? "Phone Link" })}>
      {props.catalog.t("notifications.iphoneBadge")}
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
  ai?: NotificationsAi;
}): JSX.Element {
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string | number>) => c.t(`notifications.${k}`, a);
  const now = useNow();
  const grouped = createMemo(() => groups(props.store.items()));
  const canSummarize = () => !!props.ai?.summary() && props.store.items().length >= SUMMARY_FROM;
  const summarize = () => props.ai?.digest.ask("list", null, false);
  const showDigest = () => props.ai && props.ai.digest.where() === "list" && props.ai.digest.state() !== "idle";
  // A summary of what is no longer here goes with the page.
  onCleanup(() => {
    if (props.ai?.digest.where() === "list") props.ai.digest.close();
  });
  // A line under the header for what just went wrong or right (an app that
  // cannot be opened, an app silenced).
  const [note, setNote] = createSignal<string | null>(null);
  let noteTimer = 0;
  const say = (text: string) => {
    setNote(text);
    window.clearTimeout(noteTimer);
    noteTimer = window.setTimeout(() => setNote(null), 4000);
  };
  /** The app that opens: an iPhone app's notification opens Phone Link. */
  const opener = (n: WinNotification) => props.store.via(n.appId)?.app || n.app || t("unknownApp");
  const openOne = async (n: WinNotification) => {
    if (!props.store.openable(n.appId)) return;
    if (!(await props.store.open(n.id))) say(t("cantOpen", { app: opener(n) }));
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
        <Show when={canSummarize() && !showDigest()}>
          <button class="nf-clear nf-ai" onClick={() => summarize()} title={t("digest.hint")}>
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d={SPARK_PATH} />
            </svg>
            {t("digest.ask")}
          </button>
        </Show>
        <Show when={props.store.items().length > 1}>
          <button class="nf-clear" onClick={(e) => leave([...(e.currentTarget.closest(".nf") ?? document).querySelectorAll(".nf-group")], () => props.store.clear())}>
            {t("clearAll")}
          </button>
        </Show>
      </div>
      <Show when={showDigest() && props.ai}>
        {(ai) => <DigestCard catalog={c} store={ai().digest} retry={summarize} />}
      </Show>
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
                  <Show when={props.store.iphone(g.appId)}>
                    <IphoneBadge catalog={c} via={props.store.via(g.appId)?.app} />
                  </Show>
                  <Show when={g.items.length > 1}>
                    <span class="nf-group-count">{g.items.length}</span>
                  </Show>
                  <span class="nf-grow" />
                  <button class="nf-tool" aria-label={t("mute")} title={t("muteHint")} onClick={() => void mute(g)}>
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d={MUTE_PATH} />
                    </svg>
                  </button>
                  <button class="nf-tool" aria-label={t("clearApp")} title={t("clearApp")} onClick={(e) => leave([e.currentTarget.closest(".nf-group")], () => props.store.dismissMany(g.items.map((n) => n.id)))}>
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d={X_PATH} />
                    </svg>
                  </button>
                </div>
                <For each={shown()}>
                  {(n, i) => {
                    const can = () => props.store.openable(n.appId);
                    const face = () => props.store.face(n.id);
                    return (
                      <div
                        class="nf-card"
                        classList={{ "nf-can-open": can() }}
                        style={{ "--i": gi() * 2 + i() }}
                        role="listitem"
                        tabIndex={can() ? 0 : undefined}
                        title={can() ? t("openHint", { app: opener(n) }) : undefined}
                        onClick={() => void openOne(n)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") void openOne(n);
                        }}
                      >
                        <Show when={face()}>{(f) => <FaceAvatar store={props.store} face={f()} appId={n.appId} app={n.app} size="small" />}</Show>
                        <div class="nf-body">
                          <div class="nf-line">
                            <strong class="nf-head-text">{face()?.name || n.title || n.app}</strong>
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
                            const card = e.currentTarget.closest(".nf-card");
                            // The app's last one: its whole group goes.
                            leave([g.items.length === 1 ? card?.closest(".nf-group") : card], () => props.store.dismiss(n.id));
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

const COPY_PATH = "M8.5 8.5V6a1.5 1.5 0 0 1 1.5-1.5h8A1.5 1.5 0 0 1 19.5 6v8a1.5 1.5 0 0 1-1.5 1.5h-2.5M6 8.5h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 14 19.5H6A1.5 1.5 0 0 1 4.5 18v-8A1.5 1.5 0 0 1 6 8.5Z";
const CHECK_PATH = "M6 12.5l4 4 8-9";
/** After copying, the drop closes on its own (the code goes where it is pasted). */
const CLOSE_AFTER_COPY_MS = 1400;

/** A notification carrying a one-time code: the code big, Copy beside it. */
function CodeCard(props: { catalog: Catalog; store: NotificationsStore; n: WinNotification; code: string; seeAll: () => void; close: () => void; clears: () => boolean }): JSX.Element {
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string | number>) => c.t(`notifications.${k}`, a);
  const now = useNow();
  const [state, setState] = createSignal<"idle" | "copied" | "failed">("idle");
  // Another code arriving in its place starts over.
  createEffect(on(() => props.n.id, () => setState("idle"), { defer: true }));
  let closing = 0;
  onCleanup(() => window.clearTimeout(closing));
  const copy = async () => {
    const ok = await props.store.copyCode(props.n.id);
    setState(ok ? "copied" : "failed");
    window.clearTimeout(closing);
    if (ok) closing = window.setTimeout(() => props.close(), CLOSE_AFTER_COPY_MS);
  };
  const others = () => props.store.items().length - 1;
  const sender = () => (props.n.title && props.n.title !== props.n.app ? props.n.title : null);
  return (
    <div class="nf-one nf-code">
      <div class="nf-code-meta">
        <Icon store={props.store} appId={props.n.appId} app={props.n.app} size="small" />
        <span class="nf-app">{props.n.app || t("unknownApp")}</span>
        <Show when={props.store.iphone(props.n.appId)}>
          <IphoneBadge catalog={c} via={props.store.via(props.n.appId)?.app} />
        </Show>
        <Show when={sender()}>
          {(who) => (
            <>
              <span class="nf-dot" aria-hidden="true">·</span>
              <span class="nf-code-who">{who()}</span>
            </>
          )}
        </Show>
        <span class="nf-grow" />
        <span class="nf-when">{c.ago(props.n.createdAtMs, now(), "short")}</span>
      </div>
      <div class="nf-code-row">
        <div class="nf-code-value" aria-label={`${t("codeLabel")}: ${props.code.split("").join(" ")}`}>
          <For each={codeGroups(props.code)}>{(g) => <span class="nf-code-group">{g}</span>}</For>
        </div>
        <button class="nf-code-copy" data-state={state()} onClick={() => void copy()} aria-live="polite">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <Show when={state() === "copied"} fallback={<path class="nf-code-glyph" d={COPY_PATH} />}>
              <path class="nf-code-glyph nf-code-check" d={CHECK_PATH} pathLength="1" />
            </Show>
          </svg>
          <span>{state() === "copied" ? t("copied") : t("copy")}</span>
        </button>
      </div>
      <div class="nf-one-actions">
        <span class="nf-code-caption" data-state={state()}>
          {state() === "failed" ? t("copyFailed") : state() === "copied" && props.clears() ? t("copiedClears") : t("codeLabel")}
        </span>
        <span class="nf-grow" />
        <Show when={others() > 0}>
          <button class="nf-clear" onClick={() => props.seeAll()}>
            {t("seeAll", { count: props.store.items().length })}
          </button>
        </Show>
        <button
          class="nf-tool"
          aria-label={t("dismiss")}
          title={t("dismiss")}
          onClick={() => {
            props.store.dismiss(props.n.id);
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
}

function Arrived(props: {
  catalog: Catalog;
  store: NotificationsStore;
  seeAll: () => void;
  close: () => void;
  clears: () => boolean;
}): JSX.Element {
  return (
    <Show when={props.store.latest()}>
      {(n) => (
        <Show
          when={props.store.code(n().id)}
          fallback={<OneArrived catalog={props.catalog} store={props.store} n={n()} seeAll={props.seeAll} close={props.close} />}
        >
          {(code) => <CodeCard catalog={props.catalog} store={props.store} n={n()} code={code()} seeAll={props.seeAll} close={props.close} clears={props.clears} />}
        </Show>
      )}
    </Show>
  );
}

/** What just arrived, an ordinary notification: its text, Open, See all, ×. */
function OneArrived(props: {
  catalog: Catalog;
  store: NotificationsStore;
  n: WinNotification;
  seeAll: () => void;
  close: () => void;
}): JSX.Element {
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string | number>) => c.t(`notifications.${k}`, a);
  const [failed, setFailed] = createSignal(false);
  // "Cannot open" is about the one it was tried on: another arriving in its
  // place starts without it (it named the new one's app).
  createEffect(on(() => props.n.id, () => setFailed(false), { defer: true }));
  const now = useNow();
  const others = () => props.store.items().length - 1;
  const n = () => props.n;
  const can = () => props.store.openable(n().appId);
  const face = () => props.store.face(n().id);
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
        <Show when={face()} fallback={<Icon store={props.store} appId={n().appId} app={n().app} />}>
          {(f) => <FaceAvatar store={props.store} face={f()} appId={n().appId} app={n().app} badge />}
        </Show>
        <div class="nf-body">
          <div class="nf-meta">
            <span class="nf-app">{n().app || t("unknownApp")}</span>
            <Show when={props.store.iphone(n().appId)}>
              <IphoneBadge catalog={c} via={props.store.via(n().appId)?.app} />
            </Show>
            <span class="nf-when">{c.ago(n().createdAtMs, now(), "short")}</span>
          </div>
          <div class="nf-one-text">
            <strong>{face()?.name || n().title}</strong>
            <Show when={n().body}>
              <span> {n().body}</span>
            </Show>
          </div>
        </div>
      </div>
      <div class="nf-one-actions">
        <Show when={failed()}>
          <span class="nf-one-note">{t("cantOpen", { app: props.store.via(n().appId)?.app || n().app || t("unknownApp") })}</span>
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
}

