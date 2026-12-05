// Printing (crates/astra-app/src/printer.rs): the document printing with its
// pages, "Impreso" once it is through, or what is wrong with the printer —
// and "Ver cola", Windows' own queue window. Opens by itself on a problem;
// a tap on the island's printing pill opens it too.

import { Show, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import { printedFraction, type PrinterStore } from "../../state/printer";
import type { ViewSpec } from "../Panel";
import "./printer.css";

export function printerView(catalog: Catalog, printer: PrinterStore, close: () => void): ViewSpec {
  return {
    id: "printer",
    size: { width: 440, height: 132 },
    render: () => <PrinterCard catalog={catalog} printer={printer} close={close} />,
  };
}

function PrinterCard(props: { catalog: Catalog; printer: PrinterStore; close: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`printer.${k}`, a);
  return (
    <Show when={props.printer.now()} fallback={<div class="printer printer-none">{t("nothing")}</div>}>
      {(p) => {
        const doc = () => p().document.trim() || t("document");
        const line = () => {
          const n = p();
          if (n.kind === "problem") return t(`problem.${n.problem}`);
          if (n.kind === "done") return n.pages > 0 ? t("printedPages", { count: n.pages }) : t("printed");
          return n.total > 0 ? t("pagesOf", { printed: n.printed, total: n.total }) : t("printing");
        };
        const fraction = () => {
          const n = p();
          return n.kind === "printing" ? printedFraction(n) : n.kind === "done" ? 1 : null;
        };
        return (
          <div class="printer" data-kind={p().kind}>
            <div class="printer-icon" aria-hidden="true">
              <svg viewBox="0 0 48 48" class="printer-art">
                <circle class="printer-track" cx="24" cy="24" r="21" />
                <Show when={p().kind !== "problem"}>
                  <circle
                    class="printer-ring"
                    data-unknown={fraction() === null ? "" : undefined}
                    cx="24"
                    cy="24"
                    r="21"
                    stroke-dasharray="131.9"
                    stroke-dashoffset={String(131.9 * (1 - (fraction() ?? 0.28)))}
                  />
                </Show>
                <path class="printer-body" d="M17 19v-6.5c0-.8.7-1.5 1.5-1.5h11c.8 0 1.5.7 1.5 1.5V19M16 31h-2.5a2.5 2.5 0 0 1-2.5-2.5v-7a2.5 2.5 0 0 1 2.5-2.5h21a2.5 2.5 0 0 1 2.5 2.5v7a2.5 2.5 0 0 1-2.5 2.5H32M17.5 26.5h13V36h-13Z" />
              </svg>
              <Show when={p().kind === "done"}>
                <span class="printer-badge printer-ok">
                  <svg viewBox="0 0 24 24">
                    <path d="M6.5 12.5l3.6 3.6 7.4-8" />
                  </svg>
                </span>
              </Show>
              <Show when={p().kind === "problem"}>
                <span class="printer-badge printer-bad">
                  <svg viewBox="0 0 24 24">
                    <path d="M12 6.5v7M12 17.5v.1" />
                  </svg>
                </span>
              </Show>
            </div>
            <div class="printer-text">
              <span class="printer-line">{line()}</span>
              <strong class="printer-doc">{doc()}</strong>
              <span class="printer-name">{p().printer}</span>
            </div>
            <button
              class="printer-queue"
              onClick={() => {
                props.printer.queue(p().printer);
                props.close();
              }}
            >
              {t("queue")}
            </button>
          </div>
        );
      }}
    </Show>
  );
}
