// The call going on and the green or yellow dot of the notch and the island:
// during a call (Discord, Teams, Zoom, WhatsApp…), the island opens on it as
// an iPhone's does — the app, how long, and round buttons: Silenciar (only
// that app stops hearing the microphone), Colgar (where the app has a
// shortcut for it: Teams, Zoom) and Abrir. Below, any other app using the
// camera or the microphone. A page like the others: the dots go on to the
// rest of the drop.

import { createEffect, createSignal, For, on, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import type { CallTarget, UsedBy } from "../../shared/bridge";
import type { InUseStore } from "../../state/inUse";
import { createCallControls, type CallControls } from "../../state/callControls";
import { callOf, countUp } from "../notch";
import type { ViewSpec } from "../Panel";
import { initialOf, tileColour } from "./notificationGroups";
import "./inuse.css";

const PHONE = "M6.6 10.8a15.1 15.1 0 0 0 6.6 6.6l2.2-2.2a1 1 0 0 1 1-.25c1.1.37 2.3.57 3.6.57a1 1 0 0 1 1 1V20a1 1 0 0 1-1 1A17 17 0 0 1 3 4a1 1 0 0 1 1-1h3.5a1 1 0 0 1 1 1c0 1.25.2 2.45.57 3.57a1 1 0 0 1-.25 1Z";
const MIC = "M12 3.2a3 3 0 0 0-3 3v5.6a3 3 0 0 0 6 0V6.2a3 3 0 0 0-3-3ZM6.2 11.3a.9.9 0 0 0-1.8 0 7.6 7.6 0 0 0 6.7 7.55V21a.9.9 0 0 0 1.8 0v-2.15a7.6 7.6 0 0 0 6.7-7.55.9.9 0 0 0-1.8 0 5.8 5.8 0 0 1-11.6 0Z";
/** How long "Colgando…" shows before the drop closes after a hang-up. */
const ENDING_SHOWN_MS = 650;
const OPEN = "M14 4.5h5.5V10M19.5 4.5 12 12M17.5 13.5v4a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2h4";

/** The call's own program among those using the devices (its file or package). */
function targetOf(now: { camera: UsedBy[]; microphone: UsedBy[] }, name: string): CallTarget {
  const all = [...now.microphone, ...now.camera].filter((u) => u.name === name && !u.own);
  const best = all.find((u) => u.exe || u.package) ?? all[0];
  return { exe: best?.exe ?? null, package: best?.package ?? null, name };
}

/** The other apps on each device (not the call's own), for the rows below it. */
function othersOf(now: { camera: UsedBy[]; microphone: UsedBy[] }, call: string | null): { kind: "camera" | "microphone"; names: string[] }[] {
  return (["camera", "microphone"] as const)
    .map((kind) => ({ kind, names: [...new Set(now[kind].filter((u) => u.name !== call).map((u) => u.name))] }))
    .filter((r) => r.names.length > 0);
}

export function inUseView(catalog: Catalog, store: InUseStore, opts: { controls: Accessor<boolean>; close: () => void }): ViewSpec {
  const call = () => (opts.controls() ? callOf(store.now(), store.firstSeen, Date.now()) : null);
  return {
    id: "inUse",
    get size() {
      const c = call();
      if (c) return { width: 400, height: 196 + othersOf(store.now(), c.name).length * 40 };
      const rows = othersOf(store.now(), null).length;
      // Room under the rows for the page dots.
      return { width: 360, height: 70 + Math.max(1, rows) * 44 };
    },
    render: () => <InUsePanel catalog={catalog} store={store} call={call} close={opts.close} />,
  };
}

function InUsePanel(props: {
  catalog: Catalog;
  store: InUseStore;
  call: () => { name: string; since: number; video: boolean } | null;
  close: () => void;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`inUse.${k}`, a);
  const rows = (call: string | null) => (
    <For each={othersOf(props.store.now(), call)}>
      {(r) => (
        <div class="iu-row" data-kind={r.kind}>
          <span class="iu-dot" aria-hidden="true" />
          <span class="iu-what">{t(r.kind)}</span>
          <span class="iu-apps">{props.catalog.list(r.names)}</span>
        </div>
      )}
    </For>
  );
  return (
    <Show
      when={props.call()}
      fallback={
        <div class="iu">
          <b class="iu-title">{t("title")}</b>
          <Show when={othersOf(props.store.now(), null).length > 0} fallback={<p class="iu-none">{t("nobody")}</p>}>
            {rows(null)}
          </Show>
        </div>
      }
    >
      {(c) => (
        <div class="iu iu-call">
          <OnCall catalog={props.catalog} store={props.store} call={c} close={props.close} />
          {rows(c().name)}
        </div>
      )}
    </Show>
  );
}

function OnCall(props: {
  catalog: Catalog;
  store: InUseStore;
  call: Accessor<{ name: string; since: number; video: boolean }>;
  close: () => void;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`call.${k}`, a);
  const controls: CallControls = createCallControls();
  const target = () => targetOf(props.store.now(), props.call().name);
  const app = () => props.call().name;
  // A new call (another app, another program): what it allows, read again.
  createEffect(
    on(
      () => {
        const x = target();
        return `${x.name}|${x.exe ?? ""}|${x.package ?? ""}`;
      },
      () => void controls.load(target()),
    ),
  );
  // How long, counted every second while the page shows.
  const [now, setNow] = createSignal(Date.now());
  const tick = window.setInterval(() => setNow(Date.now()), 1000);
  onCleanup(() => window.clearInterval(tick));

  const muted = () => controls.info()?.mute.muted ?? false;
  const noteText = () => {
    const n = controls.note();
    if (n) return t(`note.${n}`, { app: app() });
    if (muted()) return t(controls.info()?.mute.scope === "mic" ? "mutedMic" : "muted");
    return null;
  };
  // Colgar: the card turns to "Colgando…" at once (the handset tips down, the
  // red button breathes), and the drop closes only once it has been seen.
  const [ending, setEnding] = createSignal(false);
  let closing = 0;
  onCleanup(() => window.clearTimeout(closing));
  const hangUp = async () => {
    setEnding(true);
    const outcome = await controls.hangUp(target());
    if (outcome === "sent" && controls.info()?.hangUp === "direct") {
      closing = window.setTimeout(props.close, ENDING_SHOWN_MS);
    } else setEnding(false);
  };
  const open = async () => {
    if (await controls.open(target())) props.close();
  };
  return (
    <div class="oc" data-ending={ending() ? "" : undefined} data-muted={muted() ? "" : undefined} role="group" aria-label={t(props.call().video ? "video" : "voice", { app: app() })}>
      <div class="oc-head">
        <span class="oc-logo" aria-hidden="true" style={{ "--tile": tileColour(app()) }}>
          <Show when={controls.info()?.icon} fallback={<span class="oc-initial">{initialOf(app())}</span>}>
            {(src) => <img src={src()} alt="" />}
          </Show>
        </span>
        <div class="oc-text">
          <span class="oc-kind">{t(props.call().video ? "ongoingVideo" : "ongoing")}</span>
          <strong class="oc-app">{app()}</strong>
        </div>
        <span class="oc-time" aria-live="off">
          <span class="oc-wave" aria-hidden="true">
            <i />
            <i />
            <i />
            <i />
          </span>
          <span class="oc-clock">
            <Show when={ending()} keyed fallback={<span class="oc-swap">{countUp(now() - props.call().since)}</span>}>
              <span class="oc-swap">{t("ending")}</span>
            </Show>
          </span>
        </span>
      </div>
      <div class="oc-buttons">
        <button
          class="oc-button oc-mute"
          style={{ "--i": 0 }}
          aria-pressed={muted()}
          data-gone={controls.info() ? undefined : ""}
          disabled={!controls.info() || controls.busy() || ending()}
          title={t(muted() ? "unmuteTitle" : "muteTitle", { app: app() })}
          onClick={() => void controls.toggleMute(target())}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path class="oc-mic" d={MIC} />
            {/* Drawn across as it mutes, wiped back as it unmutes. */}
            <path class="oc-slash" d="M4.5 3.5 19.5 20.5" pathLength={1} />
          </svg>
          {/* Both words in one place: one fades out as the other comes in. */}
          <span class="oc-label">
            <span data-on={muted() ? undefined : ""}>{t("mute")}</span>
            <span data-on={muted() ? "" : undefined}>{t("unmute")}</span>
          </span>
        </button>
        <button
          class="oc-button oc-open"
          style={{ "--i": 1 }}
          data-gone={controls.info()?.canOpen ? undefined : ""}
          inert={!controls.info()?.canOpen}
          disabled={ending()}
          title={t("open", { app: app() })}
          onClick={() => void open()}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path class="oc-stroke" d={OPEN} />
          </svg>
          <span class="oc-label">{t("openShort")}</span>
        </button>
        <button
          class="oc-button oc-end"
          style={{ "--i": 2 }}
          data-gone={controls.info()?.hangUp ? undefined : ""}
          data-ending={ending() ? "" : undefined}
          inert={!controls.info()?.hangUp}
          disabled={controls.busy() || ending()}
          title={t("hangUpTitle", { app: app() })}
          onClick={() => void hangUp()}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path class="oc-handset" d={PHONE} />
          </svg>
          <span class="oc-label">{t("hangUp")}</span>
        </button>
      </div>
      <p class="oc-note" role="status">
        <Show when={noteText()} keyed>
          {(text) => <span class="oc-note-text">{text}</span>}
        </Show>
      </p>
    </div>
  );
}
