// Files dragged onto the island with the phone on: "Suelta para enviar a
// iPhone de Jose" (the device files went to last, or the only phone around)
// and, with the chat on, "Suelta para preguntar a Claude" beside it. The
// zone under the pointer lights up; letting go there decides (main.tsx).

import { Show, type Accessor, type JSX } from "solid-js";
import type { PhoneDevice } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { DropZone } from "../../state/dropSend";
import type { ViewSpec } from "../Panel";
import "./dropTarget.css";

export interface DropTargetState {
  /** The phone it would go to (null: picked after; undefined: still looking). */
  device: Accessor<PhoneDevice | null | undefined>;
  zone: Accessor<DropZone | null>;
  chat: Accessor<boolean>;
  ai: Accessor<string>;
  count: Accessor<number>;
}

export function dropTargetView(catalog: Catalog, s: DropTargetState): ViewSpec {
  return {
    id: "dropTarget",
    size: { width: 480, height: 128 },
    render: () => <DropTarget catalog={catalog} s={s} />,
  };
}

const PHONE = "M8.5 2.8h7a1.8 1.8 0 0 1 1.8 1.8v14.8a1.8 1.8 0 0 1-1.8 1.8h-7a1.8 1.8 0 0 1-1.8-1.8V4.6a1.8 1.8 0 0 1 1.8-1.8ZM10.5 4.6h3";
const ARROW = "M12 16V8.5M8.8 11.4 12 8.2l3.2 3.2";
const SPARK = "M12 3.5l1.9 5.1 5.1 1.9-5.1 1.9L12 17.5l-1.9-5.1L5 10.5l5.1-1.9Z";

function DropTarget(props: { catalog: Catalog; s: DropTargetState }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`dropSend.${k}`, a);
  const name = () => props.s.device()?.name ?? null;
  return (
    <div class="dt" data-two={props.s.chat() ? "" : undefined}>
      <div class="dt-zone" data-drop-zone="phone" data-on={props.s.zone() === "phone" || !props.s.chat() ? "" : undefined}>
        <span class="dt-icon dt-phone" aria-hidden="true">
          <svg viewBox="0 0 24 24">
            <path d={PHONE} />
            <path class="dt-arrow" d={ARROW} />
          </svg>
        </span>
        <span class="dt-text">
          <small>{t("sendTo")}</small>
          <strong>{name() ?? t("yourPhone")}</strong>
          <span>{name() ? t("files", { count: props.s.count() }) : t("pickAfter")}</span>
        </span>
      </div>
      <Show when={props.s.chat()}>
        <div class="dt-zone" data-drop-zone="chat" data-on={props.s.zone() === "chat" ? "" : undefined}>
          <span class="dt-icon dt-chat" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <path d={SPARK} />
            </svg>
          </span>
          <span class="dt-text">
            <small>{t("askTo")}</small>
            <strong>{props.s.ai()}</strong>
            <span>{t("chatHint")}</span>
          </span>
        </div>
      </Show>
    </div>
  );
}
