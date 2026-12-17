// «En curso»: a tap on something going on in the island — Steam bringing a
// game in, a download, a live item (a deploy, a CI run, a payment), a
// parcel, the screen being recorded, a device low on battery — opens its
// card here instead of jumping out of ASTRA: what it is (its cover or its
// glyph, big), how it goes (a bar that fills on a spring, or one that
// sweeps while nothing says how far), the numbers (so far, speed, left)
// and what can be done (Ver en Steam, Abrir, Detener…). It follows the
// thing live; when it ends while on show, it says so and stays until the
// panel closes (main.tsx keeps its last state). Reduced motion: a fade.

import { Index, Show, type Accessor, type JSX } from "solid-js";
import { ActivityGlyph, type Activity } from "../../bodies/bubble/Activity";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import "./now.css";

export interface NowAction {
  id: string;
  label: string;
  run: () => void;
  tone?: "primary" | "danger";
}

export interface NowDetail {
  /** Which thing (`steam`, `download`, `live:<id>`…), to follow it. */
  key: string;
  /** For its glyph when it has no picture. */
  activity: Activity | null;
  title: string;
  status: string;
  /** A cover (Steam's), drawn instead of the glyph. */
  image?: string | null;
  /** 0–1; null: going on but nobody says how far (the bar sweeps); undefined: no bar. */
  progress?: number | null;
  /** The bar in red (a battery nearly empty, a failure). */
  low?: boolean;
  facts: { label: string; value: string }[];
  actions: NowAction[];
  /** It ended while on show. */
  ended?: boolean;
}

const WIDTH = 440;

/** The card's height for what it shows. */
export function nowHeight(d: Pick<NowDetail, "progress" | "facts" | "actions"> | null): number {
  if (!d) return 150;
  let h = 32 + 64; // padding, the head
  if (d.progress !== undefined) h += 22;
  if (d.facts.length) h += 58;
  if (d.actions.length) h += 50;
  return h;
}

export function nowView(catalog: Catalog, detail: Accessor<NowDetail | null>): ViewSpec {
  return {
    id: "now",
    get size() {
      return { width: WIDTH, height: nowHeight(detail()) };
    },
    render: () => <Now catalog={catalog} detail={detail} />,
  };
}

function Now(props: { catalog: Catalog; detail: Accessor<NowDetail | null> }): JSX.Element {
  return (
    <Show when={props.detail()} fallback={<p class="nw-empty">{props.catalog.t("now.nothing")}</p>}>
      {(d) => (
        <section class="nw" data-ended={d().ended ? "" : undefined} aria-label={d().title}>
          <div class="nw-head">
            <Show
              when={d().image}
              fallback={
                <span class="nw-glyph" aria-hidden="true">
                  <ActivityGlyph activity={d().activity} />
                </span>
              }
            >
              {(src) => <img class="nw-cover" src={src()} alt="" draggable={false} />}
            </Show>
            <span class="nw-text">
              <span class="nw-title" title={d().title}>
                {d().title}
              </span>
              <span class="nw-status" aria-live="polite">
                {d().status}
              </span>
            </span>
          </div>
          <Show when={d().progress !== undefined}>
            <div
              class="nw-bar"
              data-unknown={d().progress === null ? "" : undefined}
              data-low={d().low ? "" : undefined}
              role="progressbar"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={d().progress === null ? undefined : Math.round((d().progress ?? 0) * 100)}
            >
              <i style={{ "--done": String(d().progress ?? 0) }} />
            </div>
          </Show>
          <Show when={d().facts.length > 0}>
            <dl class="nw-facts">
              {/* By position: a new speed every second changes the words, not the boxes. */}
              <Index each={d().facts}>
                {(f, i) => (
                  <div class="nw-fact" style={{ "--i": i }}>
                    <dt>{f().label}</dt>
                    <dd>{f().value}</dd>
                  </div>
                )}
              </Index>
            </dl>
          </Show>
          <Show when={d().actions.length > 0}>
            <div class="nw-actions">
              <Index each={d().actions}>
                {(a, i) => (
                  <button type="button" class="nw-btn" data-tone={a().tone} style={{ "--i": i }} onClick={() => a().run()}>
                    {a().label}
                  </button>
                )}
              </Index>
            </div>
          </Show>
        </section>
      )}
    </Show>
  );
}
