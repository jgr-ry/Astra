// AirPods as on the iPhone (crates/astra-app/src/airpods.rs): the model,
// drawn with plain shapes of our own (no Apple artwork), and the battery of
// the left and right buds and the case in rings, a bolt on what charges.
// The buds drop in on a spring and the rings fill; shown once per opening
// of the case, closing on its own like any arrival.

import { For, Match, Show, Switch, type JSX } from "solid-js";
import type { AirPodsCard, AirPodsShape } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { batteriesOf, type AirPodsStore } from "../../state/airpods";
import type { ViewSpec } from "../Panel";
import "./airpods.css";

export function airpodsView(catalog: Catalog, store: AirPodsStore): ViewSpec {
  return {
    id: "airpods",
    size: { width: 420, height: 176 },
    render: () => <AirPods catalog={catalog} store={store} />,
  };
}

/** Buds, case and headphones in a 120×110 box: simple original shapes. */
function Drawing(props: { shape: AirPodsShape; dark: boolean }): JSX.Element {
  return (
    <svg class="pods-art" viewBox="0 0 120 110" aria-hidden="true" data-dark={props.dark ? "" : undefined}>
      <defs>
        <linearGradient id="pods-white" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#ffffff" />
          <stop offset="1" stop-color="#d9d9de" />
        </linearGradient>
        <linearGradient id="pods-dark" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stop-color="#5c5c63" />
          <stop offset="1" stop-color="#2a2a2e" />
        </linearGradient>
      </defs>
      <Switch>
        <Match when={props.shape === "headphones"}>
          <g class="pods-piece pods-head">
            <path class="pods-band" d="M24 64V50a36 36 0 0 1 72 0v14" />
            <rect class="pods-body" x="14" y="56" width="24" height="40" rx="11" />
            <rect class="pods-body" x="82" y="56" width="24" height="40" rx="11" />
            <rect class="pods-mesh" x="34" y="62" width="5" height="28" rx="2.5" />
            <rect class="pods-mesh" x="81" y="62" width="5" height="28" rx="2.5" />
          </g>
        </Match>
        <Match when={props.shape === "neckband"}>
          <g class="pods-piece pods-head">
            <path class="pods-band" d="M30 40c-6 30 6 52 30 52s36-22 30-52" />
            <circle class="pods-body" cx="30" cy="34" r="10" />
            <circle class="pods-body" cx="90" cy="34" r="10" />
          </g>
        </Match>
        <Match when={true}>
          {/* The case: AirPods wide and short, Pro wider, Beats a pill. */}
          <g class="pods-piece pods-case">
            <Switch>
              <Match when={props.shape === "beats"}>
                <rect class="pods-body" x="18" y="58" width="84" height="44" rx="22" />
                <path class="pods-seam" d="M22 72h76" />
              </Match>
              <Match when={props.shape === "airPodsPro"}>
                <rect class="pods-body" x="16" y="56" width="88" height="48" rx="20" />
                <path class="pods-seam" d="M17 68h86" />
              </Match>
              <Match when={true}>
                <rect class="pods-body" x="24" y="52" width="72" height="54" rx="18" />
                <path class="pods-seam" d="M25 66h70" />
              </Match>
            </Switch>
            <circle class="pods-led" cx="60" cy="86" r="2" />
          </g>
          <g class="pods-piece pods-bud pods-left">
            <Bud shape={props.shape} />
          </g>
          {/* Mirrored outside: the CSS transform-origin of the animated group would move the mirror. */}
          <g transform="translate(120 0) scale(-1 1)">
            <g class="pods-piece pods-bud pods-right">
              <Bud shape={props.shape} />
            </g>
          </g>
        </Match>
      </Switch>
    </svg>
  );
}

/** One bud (the left; the right is its mirror). */
function Bud(props: { shape: AirPodsShape }): JSX.Element {
  return (
    <Switch>
      <Match when={props.shape === "beats"}>
        <circle class="pods-body" cx="35" cy="30" r="15" />
        <ellipse class="pods-tip" cx="47" cy="34" rx="6" ry="5" />
        <circle class="pods-mesh" cx="31" cy="28" r="4" />
      </Match>
      <Match when={props.shape === "airPodsPro"}>
        <ellipse class="pods-body" cx="37" cy="22" rx="13" ry="12" />
        <ellipse class="pods-tip" cx="48" cy="27" rx="6" ry="5.5" />
        <rect class="pods-body" x="28" y="26" width="8" height="22" rx="4" />
        <circle class="pods-mesh" cx="33" cy="18" r="2.6" />
      </Match>
      <Match when={true}>
        <ellipse class="pods-body" cx="39" cy="18" rx="12" ry="11" />
        <rect class="pods-body" x="29" y="20" width="8" height="32" rx="4" />
        <circle class="pods-mesh" cx="44" cy="19" r="2.8" />
      </Match>
    </Switch>
  );
}

const BOLT = "M13.2 2.5 5.5 13.2h5.3l-1 8.3 7.7-10.7h-5.3Z";
const R = 19;
const CIRC = 2 * Math.PI * R;

function Ring(props: { percent: number | null; charging: boolean; age: number | null; label: string; index: number; catalog: Catalog }): JSX.Element {
  const low = () => props.percent !== null && props.percent <= 20 && !props.charging;
  return (
    <div
      class="pods-ring"
      style={{ "--k": props.index }}
      data-charging={props.charging ? "" : undefined}
      data-low={low() ? "" : undefined}
      data-unknown={props.percent === null ? "" : undefined}
      data-old={props.age !== null ? "" : undefined}
    >
      <svg viewBox="0 0 48 48" aria-hidden="true">
        <circle class="pods-track" cx="24" cy="24" r={R} />
        <Show when={props.percent !== null}>
          <circle
            class="pods-value"
            cx="24"
            cy="24"
            r={R}
            stroke-dasharray={`${CIRC}`}
            style={{ "--off": `${CIRC * (1 - Math.max(0, Math.min(100, props.percent ?? 0)) / 100)}`, "--full": `${CIRC}` }}
          />
        </Show>
      </svg>
      <span class="pods-pct">
        {props.percent === null ? "—" : props.percent}
        <Show when={props.percent !== null}>
          <small>%</small>
        </Show>
      </span>
      <Show when={props.charging}>
        <span class="pods-bolt">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d={BOLT} />
          </svg>
        </span>
      </Show>
      <span class="pods-label">{props.label}</span>
      <Show when={props.age !== null}>
        <span class="pods-age">{props.catalog.t("airpods.ago", { min: props.age ?? 0 })}</span>
      </Show>
    </div>
  );
}

function AirPods(props: { catalog: Catalog; store: AirPodsStore }): JSX.Element {
  const t = (k: string) => props.catalog.t(`airpods.${k}`);
  return (
    <Show when={props.store.card()}>
      {(c) => {
        const shape = () => c().model.shape;
        const name = () => c().model.name || t("generic");
        const line = (card: AirPodsCard) => {
          if (card.single) return card.single.charging ? t("charging") : t("connected");
          if (card.left?.inEar || card.right?.inEar) return t("inEar");
          return card.lidOpen ? t("caseOpen") : t("connected");
        };
        const label = (id: string) => t(id);
        return (
          <div class="pods" data-shape={shape()} role="status" aria-label={`${name()}: ${batteriesOf(c())
            .map((b) => `${label(b.id)} ${b.percent === null ? "—" : props.catalog.percent(b.percent)}${b.charging ? ` (${t("charging")})` : ""}${b.age !== null ? ` (${props.catalog.t("airpods.ago", { min: b.age })})` : ""}`)
            .join(", ")}`}>
            <div class="pods-figure">
              <Drawing shape={shape()} dark={shape() === "beats" || shape() === "neckband"} />
            </div>
            <div class="pods-side">
              <div class="pods-head-text">
                <strong class="pods-name">{name()}</strong>
                <span class="pods-line">{line(c())}</span>
              </div>
              <div class="pods-rings">
                <For each={batteriesOf(c())}>
                  {(b, i) => <Ring percent={b.percent} charging={b.charging} age={b.age} label={label(b.id)} index={i()} catalog={props.catalog} />}
                </For>
              </div>
            </div>
          </div>
        );
      }}
    </Show>
  );
}
