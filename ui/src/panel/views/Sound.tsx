// The sound page (ADR 0015): the main volume, the microphone, and each app
// that makes sound with its own volume and mute — read from the system once a
// second while the page is open, and nothing while it is closed.

import { createEffect, createSignal, Index, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import { soundBridge, type AppSound, type MixerView } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import "./soundpage.css";

const ROW = 42;
const MAX_HEIGHT = 420;

/** The page's height for this many apps. */
export function soundHeight(apps: number): number {
  return Math.min(MAX_HEIGHT, 132 + Math.max(1, apps) * ROW + 14);
}

export function soundView(catalog: Catalog, open: Accessor<boolean>, showing: Accessor<boolean>): ViewSpec {
  const [mixer, setMixer] = createSignal<MixerView | null>(null);
  return {
    id: "sound",
    get size() {
      return { width: 420, height: soundHeight(mixer()?.apps.length ?? 0) };
    },
    render: () => <SoundPanel catalog={catalog} live={() => open() && showing()} mixer={mixer} setMixer={setMixer} />,
  };
}

/** Calls `f` at most every `ms`, always with the latest value. */
function latest<T>(ms: number, f: (v: T) => void): (v: T) => void {
  let timer = 0;
  let next: T | undefined;
  let waiting = false;
  return (v) => {
    next = v;
    if (waiting) return;
    waiting = true;
    timer = window.setTimeout(() => {
      waiting = false;
      f(next as T);
    }, ms);
    void timer;
  };
}

const SPEAKER = "M4 9v6h4l5 4V5L8 9Z";
const WAVES = "M16 8.5a5 5 0 0 1 0 7M18.5 6a8.5 8.5 0 0 1 0 12";
const MUTED = "M16 9l5 6M21 9l-5 6";
const MIC = "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3ZM6 11a6 6 0 0 0 12 0M12 17v4";
const MIC_OFF = "M4 4l16 16";

function SoundPanel(props: {
  catalog: Catalog;
  live: Accessor<boolean>;
  mixer: Accessor<MixerView | null>;
  setMixer: (m: MixerView | null) => void;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`sound.${k}`, a);
  // A moment after a change the system is read again (not before: the slider would jump back).
  let quietUntil = 0;
  const touched = () => (quietUntil = Date.now() + 1500);
  const read = async () => {
    if (Date.now() < quietUntil) return;
    const m = await soundBridge.mixer();
    if (m && Date.now() >= quietUntil) props.setMixer(m);
  };
  createEffect(() => {
    if (!props.live()) return;
    void read();
    const timer = window.setInterval(() => void read(), 1000);
    onCleanup(() => window.clearInterval(timer));
  });
  const patch = (f: (m: MixerView) => MixerView) => {
    const m = props.mixer();
    if (m) props.setMixer(f(m));
  };
  const setMain = latest<number>(60, (v) => void soundBridge.setMain(v));
  const setApp = latest<{ id: string; v: number }>(60, (x) => void soundBridge.setApp(x.id, x.v));
  const name = (a: AppSound) => (a.system ? t("system") : a.name || t("unknown"));
  return (
    <div class="snd">
      <Show when={props.mixer()} fallback={<div class="snd-empty">{t("reading")}</div>}>
        {(m) => (
          <>
            <div class="snd-main">
              <button
                class="snd-mute"
                classList={{ "snd-off": m().muted }}
                aria-label={m().muted ? t("unmute") : t("mute")}
                title={m().muted ? t("unmute") : t("mute")}
                onClick={() => {
                  touched();
                  patch((x) => ({ ...x, muted: !x.muted }));
                  void soundBridge.setMain(undefined, !m().muted);
                }}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d={SPEAKER} />
                  <path class="snd-stroke" d={m().muted ? MUTED : WAVES} />
                </svg>
              </button>
              <div class="snd-label">
                <span>{t("main")}</span>
                <span class="snd-value">{m().muted ? t("muted") : `${m().volume} %`}</span>
              </div>
              <input
                class="snd-range"
                type="range"
                min="0"
                max="100"
                value={m().volume}
                aria-label={t("main")}
                style={{ "--v": `${m().volume}%` }}
                onInput={(e) => {
                  const v = Number(e.currentTarget.value);
                  touched();
                  patch((x) => ({ ...x, volume: v, muted: v > 0 ? false : x.muted }));
                  setMain(v);
                }}
              />
              <Show when={m().micMuted !== null}>
                <button
                  class="snd-mic"
                  classList={{ "snd-off": !!m().micMuted }}
                  aria-label={m().micMuted ? t("micOn") : t("micOff")}
                  title={m().micMuted ? t("micOn") : t("micOff")}
                  onClick={() => {
                    touched();
                    const next = !m().micMuted;
                    patch((x) => ({ ...x, micMuted: next }));
                    void soundBridge.setMic(next);
                  }}
                >
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path class="snd-stroke" d={MIC} />
                    <Show when={m().micMuted}>
                      <path class="snd-stroke snd-slash" d={MIC_OFF} />
                    </Show>
                  </svg>
                  <span>{m().micMuted ? t("micMuted") : t("micLive")}</span>
                </button>
              </Show>
            </div>
            <div class="snd-title">{t("apps")}</div>
            <div class="snd-list scrolls" role="list">
              <Show when={m().apps.length > 0} fallback={<div class="snd-empty">{t("none")}</div>}>
                <Index each={m().apps}>
                  {(row) => {
                    // In place (by position): a slider being dragged is never rebuilt.
                    const a = () => row();
                    return (
                    <div class="snd-app" classList={{ "snd-idle": !a().active }} role="listitem">
                      <button
                        class="snd-icon"
                        classList={{ "snd-off": a().muted }}
                        aria-label={a().muted ? t("unmuteApp", { app: name(a()) }) : t("muteApp", { app: name(a()) })}
                        title={a().muted ? t("unmuteApp", { app: name(a()) }) : t("muteApp", { app: name(a()) })}
                        onClick={() => {
                          touched();
                          patch((x) => ({ ...x, apps: x.apps.map((y) => (y.id === a().id ? { ...y, muted: !y.muted } : y)) }));
                          void soundBridge.setApp(a().id, undefined, !a().muted);
                        }}
                      >
                        <Show
                          when={m().icons[a().exe ?? ""]}
                          fallback={
                            <svg viewBox="0 0 24 24" aria-hidden="true">
                              <path d={SPEAKER} />
                            </svg>
                          }
                        >
                          {(src) => <img src={src()} alt="" draggable={false} />}
                        </Show>
                        <Show when={a().muted}>
                          <span class="snd-badge" aria-hidden="true" />
                        </Show>
                      </button>
                      <span class="snd-name" title={name(a())}>
                        {name(a())}
                      </span>
                      <input
                        class="snd-range"
                        type="range"
                        min="0"
                        max="100"
                        value={a().volume}
                        aria-label={t("appVolume", { app: name(a()) })}
                        style={{ "--v": `${a().volume}%` }}
                        onInput={(e) => {
                          const v = Number(e.currentTarget.value);
                          touched();
                          patch((x) => ({ ...x, apps: x.apps.map((y) => (y.id === a().id ? { ...y, volume: v } : y)) }));
                          setApp({ id: a().id, v });
                        }}
                      />
                      <span class="snd-value">{a().muted ? t("muted") : `${a().volume} %`}</span>
                    </div>
                    );
                  }}
                </Index>
              </Show>
            </div>
          </>
        )}
      </Show>
    </div>
  );
}
