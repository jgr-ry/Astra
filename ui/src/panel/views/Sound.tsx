// The sound page (ADR 0015): the main volume, the microphone, where the
// sound goes out ("Salida": speakers, headphones, AirPods, in one tap), the
// AirPods' listening mode where ASTRA can set it (state/noise.ts) and
// each app that makes sound with its own volume and mute — read from the
// system once a second while the page is open, and nothing while it is closed.

import { createEffect, createSignal, Index, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import { IS_TAURI, soundBridge, type AppSound, type MixerView } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { shortName, type OutputStore } from "../../state/output";
import { shownModes, type NoiseStore } from "../../state/noise";
import { NOISE_ICON, OUTPUT_GLYPH } from "../actions";
import type { ViewSpec } from "../Panel";
import "./soundpage.css";

const ROW = 42;
/** "Salida" and its row of chips, with the gaps above them. */
const OUTPUT_ROW = 62;
const MAX_HEIGHT = 420;
/** The outputs are read again this often while the page shows (AirPods connecting). */
const OUTPUTS_EVERY = 3000;

/** The page's height for this many apps (and the outputs' row, the AirPods'
 *  noise control row, when shown). */
export function soundHeight(apps: number, outputs = false, noise = false): number {
  const extra = (outputs ? OUTPUT_ROW : 0) + (noise ? OUTPUT_ROW : 0);
  return Math.min(MAX_HEIGHT + extra, 132 + extra + Math.max(1, apps) * ROW + 14);
}


/** What the browser preview shows (`?sound`): a few apps making sound. */
function sampleMixer(): MixerView {
  const app = (id: string, name: string, volume: number, active = true, muted = false): AppSound => ({ id, pid: 0, name, exe: null, system: false, volume, muted, active });
  return {
    volume: 46,
    muted: false,
    micMuted: false,
    apps: [app("spotify", "Spotify", 80), app("chrome", "Google Chrome", 64, false), { ...app("system", "", 100, false), system: true }],
    icons: {},
  };
}

export function soundView(catalog: Catalog, open: Accessor<boolean>, showing: Accessor<boolean>, outputs: OutputStore, noise: NoiseStore): ViewSpec {
  const preview = !IS_TAURI && new URLSearchParams(location.search).has("sound");
  const [mixer, setMixer] = createSignal<MixerView | null>(preview ? sampleMixer() : null);
  return {
    id: "sound",
    get size() {
      return { width: 420, height: soundHeight(mixer()?.apps.length ?? 0, outputs.list().length > 0, noise.ready() !== null) };
    },
    render: () => <SoundPanel catalog={catalog} live={() => open() && showing()} mixer={mixer} setMixer={setMixer} outputs={outputs} noise={noise} />,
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
  outputs: OutputStore;
  noise: NoiseStore;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`sound.${k}`, a);
  // A moment after a change the system is read again (not before: the slider would jump back).
  let quietUntil = 0;
  const touched = () => (quietUntil = Date.now() + 1500);
  const read = async () => {
    if (Date.now() < quietUntil || !IS_TAURI) return;
    const m = await soundBridge.mixer();
    if (m && Date.now() >= quietUntil) props.setMixer(m);
  };
  createEffect(() => {
    if (!props.live()) return;
    void read();
    void props.outputs.refresh();
    void props.noise.refresh();
    const timer = window.setInterval(() => void read(), 1000);
    const outs = window.setInterval(() => void props.outputs.refresh(), OUTPUTS_EVERY);
    onCleanup(() => {
      window.clearInterval(timer);
      window.clearInterval(outs);
    });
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
            <Show when={props.outputs.list().length > 0}>
              <div class="snd-title" id="snd-out-label">
                {t("output")}
              </div>
              <div
                class="snd-chips"
                role="radiogroup"
                aria-labelledby="snd-out-label"
                ref={(el) => {
                  // Faded at an edge only where more chips hide past it.
                  const edges = () => {
                    el.toggleAttribute("data-more-left", el.scrollLeft > 1);
                    el.toggleAttribute("data-more-right", el.scrollLeft + el.clientWidth < el.scrollWidth - 1);
                  };
                  el.addEventListener("scroll", edges, { passive: true });
                  createEffect(() => {
                    props.outputs.list();
                    requestAnimationFrame(edges);
                  });
                }}
              >
                <Index each={props.outputs.list()}>
                  {(o) => (
                    <button
                      ref={(el) =>
                        createEffect(() => {
                          // The one in use is always in sight (the row scrolls sideways).
                          if (o().current) requestAnimationFrame(() => el.scrollIntoView({ block: "nearest", inline: "nearest" }));
                        })
                      }
                      class="snd-chip"
                      classList={{ "snd-now": o().current }}
                      role="radio"
                      aria-checked={o().current}
                      title={o().current ? t("outputNow", { name: o().name }) : t("outputTo", { name: o().name })}
                      onClick={() => {
                        if (!o().current) void props.outputs.choose(o().id);
                      }}
                    >
                      <svg viewBox="0 0 24 24" aria-hidden="true">
                        <path class="snd-stroke" d={OUTPUT_GLYPH[o().kind]} />
                      </svg>
                      <span>{shortName(props.outputs.list(), o())}</span>
                    </button>
                  )}
                </Index>
              </div>
            </Show>
            <Show when={props.noise.ready()}>
              {(n) => (
                <div class="snd-noise-block">
                  <div class="snd-title" id="snd-noise-label">
                    {t("noise")}
                    <span class="snd-badge-exp">{t("experimental")}</span>
                  </div>
                  <div class="snd-noise" role="radiogroup" aria-labelledby="snd-noise-label" style={{ "--n": shownModes(n()).length, "--i": Math.max(0, shownModes(n()).indexOf(n().mode ?? "off")) }}>
                    <span class="snd-noise-thumb" aria-hidden="true" data-none={n().mode ? undefined : ""} />
                    <Index each={shownModes(n())}>
                      {(m) => (
                        <button
                          class="snd-noise-mode"
                          classList={{ "snd-now": n().mode === m() }}
                          role="radio"
                          aria-checked={n().mode === m()}
                          title={t(`noiseMode.${m()}`)}
                          onClick={() => void props.noise.set(m())}
                        >
                          <svg viewBox="0 0 24 24" aria-hidden="true">
                            <path class="snd-stroke" d={NOISE_ICON[m()]} />
                          </svg>
                          <span>{t(`noiseMode.${m()}`)}</span>
                        </button>
                      )}
                    </Index>
                  </div>
                </div>
              )}
            </Show>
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
