// The smarter AirPods' quick alerts (crates/astra-app airpods_smart.rs), in
// the closed notch or island, each on its own switch in Settings › iPhone:
//
// - «Sonido en tus AirPods»: the sound just moved to them. Sound waves ripple
//   out of the buds, and «Deshacer» drains like a fuse while a tap on the
//   island still undoes it (state/hud.ts `undoableRoute`, main.tsx).
//   Undone, or back after they were taken out: «Sonido de vuelta en …».
// - «Volumen alto»: the week's estimated dose is past the WHO's limit; an
//   amber ear with pulsing waves, the share of the limit, and the volume it
//   was lowered to when «Bajar el volumen solo» is on.
// - «Tus AirPods se quedaron junto al PC»: back at the PC after it locked;
//   the buds with a "here" ping around them.
//
// Each slides in on the island's spring out of a blur and, a moment before
// its time is up, leaves the way it came (HUD_LEAVE_MS). Reduced motion: a
// short fade, nothing ripples or drains.

import { createEffect, createSignal, Match, onCleanup, Show, Switch, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import { HUD_LEAVE_MS, type Hud } from "../../state/hud";
import { Glyph } from "./AirPodsPill";

type Smart = Extract<Hud, { kind: "airpodsRoute" | "airpodsLoud" | "airpodsLeft" }>;

const SPEAKER = "M4 9.5h3.2L11.5 6v12L7.2 14.5H4a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1Z";
/** An ear: its outer rim and the inner fold. */
const EAR = "M8 9.2a4.6 4.6 0 0 1 9.2 0c0 2.4-1.5 3.3-2.5 4.4-.9 1-1 2-1.6 3.1a2.6 2.6 0 0 1-4.6-.4M10.6 9.6a2 2 0 0 1 4 0c0 1-.8 1.5-1.4 2";

/** True a moment before `until` (the alert leaves the way it came). */
function leavingAt(until: () => number | undefined): () => boolean {
  const [leaving, setLeaving] = createSignal(false);
  createEffect(() => {
    const u = until() ?? Number.POSITIVE_INFINITY;
    setLeaving(false);
    if (!Number.isFinite(u)) return;
    const timer = window.setTimeout(() => setLeaving(true), Math.max(0, u - Date.now() - HUD_LEAVE_MS));
    onCleanup(() => window.clearTimeout(timer));
  });
  return leaving;
}

export function AirPodsAlert(props: { hud: Smart; until?: number; catalog: Catalog }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`airpods.${k}`, a);
  const leaving = leavingAt(() => props.until);
  // How long «Deshacer» still holds, for its fuse (a pinned preview: full).
  const fuseMs = () => (props.until && Number.isFinite(props.until) ? Math.max(0, props.until - Date.now() - HUD_LEAVE_MS) : 0);
  return (
    <span class="qk-smart" data-kind={props.hud.kind} data-leaving={leaving() ? "" : undefined}>
      <Switch>
        <Match when={props.hud.kind === "airpodsRoute" && (props.hud as Extract<Smart, { kind: "airpodsRoute" }>)}>
          {(r) => (
            <>
              <span class="qk-slot qk-smart-art" data-back={r().back ? "" : undefined}>
                <Show
                  when={!r().back}
                  fallback={
                    <svg class="qk-glyph" viewBox="0 0 24 24" aria-hidden="true">
                      <path class="qk-fill" d={SPEAKER} />
                      <path class="qk-stroke qk-smart-wave" style={{ "--k": 0 }} d="M14.5 9.5a3.5 3.5 0 0 1 0 5" />
                      <path class="qk-stroke qk-smart-wave" style={{ "--k": 1 }} d="M17 7.2a6.8 6.8 0 0 1 0 9.6" />
                    </svg>
                  }
                >
                  <Glyph shape="airPodsPro" />
                  <svg class="qk-smart-ripples" viewBox="0 0 24 24" aria-hidden="true">
                    <circle class="qk-smart-ripple" cx="12" cy="12" r="7" style={{ "--k": 0 }} />
                    <circle class="qk-smart-ripple" cx="12" cy="12" r="7" style={{ "--k": 1 }} />
                  </svg>
                </Show>
              </span>
              <span class="qk-label qk-smart-text">
                <Show when={r().back} fallback={<span class="qk-smart-title">{t("route")}</span>}>
                  <span class="qk-smart-soft" data-keep="">
                    {t("routeBack")}
                  </span>
                  <span class="qk-smart-title qk-smart-name">{r().name || t("routeBackSomewhere")}</span>
                </Show>
              </span>
              <Show when={r().undo}>
                <span class="qk-smart-undo" title={t("undoHint")} aria-label={t("undoHint")}>
                  <i class="qk-smart-fuse" style={{ "--fuse": `${fuseMs()}ms` }} data-held={props.until && Number.isFinite(props.until) ? undefined : ""} aria-hidden="true" />
                  <b>{t("undo")}</b>
                </span>
              </Show>
            </>
          )}
        </Match>
        <Match when={props.hud.kind === "airpodsLoud" && (props.hud as Extract<Smart, { kind: "airpodsLoud" }>)}>
          {(l) => (
            <>
              <span class="qk-slot qk-smart-art qk-smart-loud">
                <svg class="qk-glyph" viewBox="0 0 24 24" aria-hidden="true">
                  <path class="qk-stroke qk-smart-ear" d={EAR} />
                  <path class="qk-stroke qk-smart-wave" style={{ "--k": 0 }} d="M4.6 9.8a4 4 0 0 0 0 4.4" />
                  <path class="qk-stroke qk-smart-wave" style={{ "--k": 1 }} d="M2.4 8a7.4 7.4 0 0 0 0 8" />
                </svg>
              </span>
              <span class="qk-label qk-smart-text">
                <span class="qk-smart-title qk-smart-amber">{t("loud")}</span>
                <span class="qk-smart-soft" title={t("loudEstimate")}>
                  {t("loudWeek", { percent: l().percent })}
                </span>
              </span>
              <Show when={l().lowered !== null}>
                <span class="qk-smart-chip">{t("loudLowered", { volume: props.catalog.percent(l().lowered ?? 0) })}</span>
              </Show>
            </>
          )}
        </Match>
        <Match when={props.hud.kind === "airpodsLeft" && (props.hud as Extract<Smart, { kind: "airpodsLeft" }>)}>
          {(f) => (
            <>
              <span class="qk-slot qk-smart-art qk-smart-left">
                <Glyph shape="airPodsPro" />
                <svg class="qk-smart-ripples" viewBox="0 0 24 24" aria-hidden="true">
                  <circle class="qk-smart-ping" cx="12" cy="12" r="8" style={{ "--k": 0 }} />
                  <circle class="qk-smart-ping" cx="12" cy="12" r="8" style={{ "--k": 1 }} />
                </svg>
              </span>
              <span class="qk-label qk-smart-text" title={f().model}>
                <span class="qk-smart-title">{t("leftBehind")}</span>
              </span>
            </>
          )}
        </Match>
      </Switch>
    </span>
  );
}
