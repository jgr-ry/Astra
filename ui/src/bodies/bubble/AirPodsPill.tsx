// «AirPods conectados» (crates/astra-app airpods.rs, a quick alert): the
// user's AirPods connected, or their case opened nearby. As on the iPhone:
// the model's glyph on the left, its name and "Conectados", and a ring for
// each bud and the case on the right (a bolt on what charges; a battery
// heard a while ago fainter, "hace X min" in its title). It slides in on the
// island's spring with a blur, and a moment before its time is up it leaves
// the way it came (state/hud.ts HUD_LEAVE_MS). Reduced motion: a short fade.

import { createEffect, createSignal, For, Match, onCleanup, Show, Switch, type JSX } from "solid-js";
import type { AirPodsShape } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { batteriesOf } from "../../state/airpods";
import { HUD_LEAVE_MS, type Hud } from "../../state/hud";

type Pods = Extract<Hud, { kind: "airpods" }>;

/** The model's glyph, small (24×24): buds, buds with tips, headphones, round buds. */
export function Glyph(props: { shape: AirPodsShape }): JSX.Element {
  return (
    <svg class="qk-pods-glyph" viewBox="0 0 24 24" aria-hidden="true">
      <Switch>
        <Match when={props.shape === "headphones" || props.shape === "neckband"}>
          <path class="qk-pods-band" d="M5 13.5V11a7 7 0 0 1 14 0v2.5" />
          <rect class="qk-pods-body" x="3.2" y="12" width="5" height="8.2" rx="2.4" />
          <rect class="qk-pods-body" x="15.8" y="12" width="5" height="8.2" rx="2.4" />
        </Match>
        <Match when={props.shape === "beats"}>
          <circle class="qk-pods-body" cx="7.5" cy="11" r="4.6" />
          <circle class="qk-pods-body" cx="16.5" cy="13" r="4.6" />
        </Match>
        <Match when={props.shape === "airPodsPro"}>
          <ellipse class="qk-pods-body" cx="7.6" cy="7.6" rx="4.1" ry="3.9" />
          <rect class="qk-pods-body" x="4.3" y="8.5" width="2.8" height="10" rx="1.4" />
          <ellipse class="qk-pods-body" cx="16.4" cy="7.6" rx="4.1" ry="3.9" />
          <rect class="qk-pods-body" x="16.9" y="8.5" width="2.8" height="10" rx="1.4" />
        </Match>
        <Match when={true}>
          <ellipse class="qk-pods-body" cx="8" cy="6.6" rx="3.6" ry="3.4" />
          <rect class="qk-pods-body" x="4.6" y="7" width="2.7" height="13" rx="1.35" />
          <ellipse class="qk-pods-body" cx="16" cy="6.6" rx="3.6" ry="3.4" />
          <rect class="qk-pods-body" x="16.7" y="7" width="2.7" height="13" rx="1.35" />
        </Match>
      </Switch>
    </svg>
  );
}

const R = 8;
const CIRC = 2 * Math.PI * R;
const BOLT = "M13.2 2.5 5.5 13.2h5.3l-1 8.3 7.7-10.7h-5.3Z";

export function AirPodsPill(props: { hud: Pods; until?: number; catalog: Catalog }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`airpods.${k}`, a);
  // A moment before its time is up it leaves (the same alert again starts its time again).
  const [leaving, setLeaving] = createSignal(false);
  createEffect(() => {
    const until = props.until ?? Number.POSITIVE_INFINITY;
    setLeaving(false);
    if (!Number.isFinite(until)) return;
    const timer = window.setTimeout(() => setLeaving(true), Math.max(0, until - Date.now() - HUD_LEAVE_MS));
    onCleanup(() => window.clearTimeout(timer));
  });
  const name = () => props.hud.model.name || t("generic");
  const age = (id: string) => {
    const a = props.hud.ages;
    return a ? (a as unknown as Record<string, number | null>)[id] ?? null : null;
  };
  return (
    <span class="qk-pods" data-leaving={leaving() ? "" : undefined}>
      <span class="qk-slot qk-pods-art">
        <Glyph shape={props.hud.model.shape} />
      </span>
      <span class="qk-label qk-pods-text">
        <span class="qk-pods-name">{name()}</span>
        <span class="qk-soft qk-pods-state">{t("connected")}</span>
      </span>
      <span class="qk-pods-rings">
        <For each={batteriesOf(props.hud)}>
          {(b, i) => {
            const old = () => age(b.id);
            const low = () => b.percent !== null && b.percent <= 20 && !b.charging;
            const label = () =>
              `${t(b.id)}: ${b.percent === null ? "—" : props.catalog.percent(b.percent)}${b.charging ? ` · ${t("charging")}` : ""}${old() !== null ? ` · ${t("ago", { min: old()! })}` : ""}`;
            return (
              <span
                class="qk-pods-ring"
                style={{ "--k": i() }}
                data-id={b.id}
                data-charging={b.charging ? "" : undefined}
                data-low={low() ? "" : undefined}
                data-old={old() !== null ? "" : undefined}
                data-unknown={b.percent === null ? "" : undefined}
                title={label()}
                aria-label={label()}
              >
                <svg viewBox="0 0 20 20" aria-hidden="true">
                  <circle class="qk-pods-track" cx="10" cy="10" r={R} />
                  <Show when={b.percent !== null}>
                    <circle
                      class="qk-pods-value"
                      cx="10"
                      cy="10"
                      r={R}
                      stroke-dasharray={`${CIRC}`}
                      style={{ "--off": `${CIRC * (1 - Math.max(0, Math.min(100, b.percent ?? 0)) / 100)}`, "--full": `${CIRC}` }}
                    />
                  </Show>
                </svg>
                <Show when={b.charging} fallback={<i class="qk-pods-letter">{t(`${b.id}Short`)}</i>}>
                  <svg class="qk-pods-bolt" viewBox="0 0 24 24" aria-hidden="true">
                    <path d={BOLT} />
                  </svg>
                </Show>
                <b class="qk-pods-pct">{b.percent === null ? "—" : b.percent}</b>
              </span>
            );
          }}
        </For>
      </span>
    </span>
  );
}
