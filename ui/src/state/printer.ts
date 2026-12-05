// Printing on the island (crates/astra-app/src/printer.rs): what prints now,
// "Impreso" for a few seconds once it is through, or a printer that needs a
// hand (`astra://printer`). A new problem opens its card (panel/views/Printer.tsx).
//
// In a plain browser `?printer` (or `=printing`) fakes a document printing page
// by page, `?printer=done` one just printed, `?printer=error` no paper
// (`=error-paperJam`… another problem; `&nocard`: without its card).

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, printerBridge, type PrintNow, type PrintProblem } from "../shared/bridge";
import type { Activity } from "../bodies/bubble/Activity";

type T = (k: string, a?: Record<string, string | number>) => string;

export interface PrinterStore {
  now: Accessor<PrintNow | null>;
  /** Windows' queue window for that printer. */
  queue(printer: string): void;
}

/** How far a job is (0–1), or null when its pages are not known. */
export function printedFraction(p: { printed: number; total: number }): number | null {
  return p.total > 0 ? Math.min(1, Math.max(0, p.printed / p.total)) : null;
}

/** What the island shows of printing: the document and "3/12" in a ring,
 *  "Impreso · factura.pdf" with a check, or the printer and "Sin papel" in red. */
export function printerActivity(p: PrintNow | null, t: T): Omit<Extract<Activity, { kind: "printer" }>, "kind"> | null {
  if (!p) return null;
  const doc = p.document.trim() || t("printer.document");
  switch (p.kind) {
    case "printing":
      return {
        state: "printing",
        label: doc,
        text: p.total > 0 ? t("printer.pagesShort", { printed: p.printed, total: p.total }) : "",
        done: printedFraction(p),
      };
    case "done":
      return { state: "done", label: t("printer.printedLabel", { document: doc }), text: "", done: 1 };
    case "problem":
      return { state: "problem", label: p.printer, text: t(`printer.problem.${p.problem}`), done: null };
  }
}

/** A new problem (or another one): its card opens. */
export function isNewProblem(before: PrintNow | null, next: PrintNow | null): boolean {
  if (next?.kind !== "problem") return false;
  return before?.kind !== "problem" || before.problem !== next.problem || before.printer !== next.printer;
}

export function createPrinterStore(onProblem: () => void): PrinterStore {
  const [now, setNow] = createSignal<PrintNow | null>(null);
  const take = (p: PrintNow | null) => {
    const before = now();
    setNow(p);
    if (isNewProblem(before, p)) onProblem();
  };
  const off = on<PrintNow | null>("astra://printer", take);
  if (IS_TAURI) void printerBridge.now().then((p) => p && take(p));
  onCleanup(() => void off.then((f) => f()));

  const fake = !IS_TAURI ? new URLSearchParams(location.search).get("printer") : null;
  if (fake !== null) {
    const base = { printer: "HP LaserJet M110w", document: "Factura diciembre.pdf" };
    if (fake === "done") setNow({ kind: "done", ...base, pages: 12 });
    else if (fake === "error" || fake.startsWith("error-")) {
      const problem = (fake.slice(6) || "paperOut") as PrintProblem;
      setNow({ kind: "problem", ...base, problem });
      // `&nocard`: the red pill alone, without its card opening.
      if (!new URLSearchParams(location.search).has("nocard")) queueMicrotask(onProblem);
    } else {
      let printed = 3;
      setNow({ kind: "printing", ...base, printed, total: 12 });
      const id = window.setInterval(() => {
        printed = printed >= 12 ? 0 : printed + 1;
        setNow({ kind: "printing", ...base, printed, total: 12 });
      }, 1500);
      onCleanup(() => clearInterval(id));
    }
  }

  return {
    now,
    queue: (printer) => void printerBridge.queue(printer),
  };
}
