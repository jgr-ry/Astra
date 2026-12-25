// Files dragged onto the island: «Bandeja» keeps them at hand, «Suelta para
// preguntar a Claude» hands them to the chat, «Suelta para enviar a iPhone de
// Jose» sends them (the device files went to last, or the only phone around) —
// each while it is on. The zone under the pointer lights up; letting go there
// decides (main.tsx).

import { For, type Accessor, type JSX } from "solid-js";
import type { PhoneDevice } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { DropZone } from "../../state/dropSend";
import type { ViewSpec } from "../Panel";
import "./dropTarget.css";

export interface DropTargetState {
  /** The phone it would go to (null: picked after; undefined: still looking). */
  device: Accessor<PhoneDevice | null | undefined>;
  zone: Accessor<DropZone | null>;
  /** Where they can go, the usual one first. */
  zones: Accessor<DropZone[]>;
  ai: Accessor<string>;
  count: Accessor<number>;
}

export function dropTargetView(catalog: Catalog, s: DropTargetState): ViewSpec {
  return {
    id: "dropTarget",
    get size() {
      return { width: s.zones().length > 2 ? 560 : 480, height: 128 };
    },
    render: () => <DropTarget catalog={catalog} s={s} />,
  };
}

const PHONE = "M8.5 2.8h7a1.8 1.8 0 0 1 1.8 1.8v14.8a1.8 1.8 0 0 1-1.8 1.8h-7a1.8 1.8 0 0 1-1.8-1.8V4.6a1.8 1.8 0 0 1 1.8-1.8ZM10.5 4.6h3";
const ARROW = "M12 16V8.5M8.8 11.4 12 8.2l3.2 3.2";
const SPARK = "M12 3.5l1.9 5.1 5.1 1.9-5.1 1.9L12 17.5l-1.9-5.1L5 10.5l5.1-1.9Z";
const TRAY = "M4 13.5V17a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3.5h-4.5l-1.5 2h-4l-1.5-2Z";
const DOWN = "M12 4v7M9 8.2l3 3 3-3";

function DropTarget(props: { catalog: Catalog; s: DropTargetState }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`dropSend.${k}`, a);
  const name = () => props.s.device()?.name ?? null;
  const text = (z: DropZone): [string, string, string] =>
    z === "tray"
      ? [t("keepIn"), t("tray"), t("trayHint", { count: props.s.count() })]
      : z === "chat"
        ? [t("askTo"), props.s.ai(), t("chatHint")]
        : [t("sendTo"), name() ?? t("yourPhone"), name() ? t("files", { count: props.s.count() }) : t("pickAfter")];
  /** Lit: under the pointer, or where they go if let go right now. */
  const lit = (z: DropZone) => props.s.zone() === z || (props.s.zone() === null && props.s.zones()[0] === z);
  return (
    <div class="dt" data-many={props.s.zones().length > 2 ? "" : undefined}>
      <For each={props.s.zones()}>
        {(z, i) => (
          <div class="dt-zone" data-drop-zone={z} data-on={lit(z) ? "" : undefined} style={{ "--i": i() }}>
            <span class={`dt-icon dt-${z}`} aria-hidden="true">
              <svg viewBox="0 0 24 24">
                <path d={z === "tray" ? TRAY : z === "chat" ? SPARK : PHONE} />
                {z !== "chat" && <path class="dt-arrow" d={z === "tray" ? DOWN : ARROW} />}
              </svg>
            </span>
            <span class="dt-text">
              <small>{text(z)[0]}</small>
              <strong>{text(z)[1]}</strong>
              <span>{text(z)[2]}</span>
            </span>
          </div>
        )}
      </For>
    </div>
  );
}
