// The text selected in the app in front when the palette's shortcut was
// pressed (crates/astra-app/src/selection.rs): the palette offers to act on it
// with the AI. Only its start comes here; Rust keeps the whole of it a while,
// for the question and to paste an answer back over it.
//
// In a plain browser (`npm run dev`), `?selection` fakes one (Ctrl+K opens the palette).

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, on, selectionBridge, type SelectionInfo } from "../shared/bridge";

export interface SelectionStore {
  /** What the palette offers to act on, if anything. */
  current: Accessor<SelectionInfo | null>;
  /** Put aside: the palette shows its usual list (and Rust forgets it). */
  dismiss(): void;
  /** The drop went away: the palette forgets it (Rust keeps it a while for
   *  an answer still coming). */
  clear(): void;
  /** An answer, pasted back over selection `id` (or only copied). */
  replace(id: number, text: string): Promise<"pasted" | "copied" | "failed">;
  dispose(): void;
}

const DEMO: SelectionInfo = {
  id: 1,
  preview:
    "El informe trimestral muestra un crecimiento del 12 % en las ventas online, sobre todo en los productos de temporada, mientras que las tiendas físicas se mantienen estables respecto al año pasado.",
  chars: 196,
  cut: false,
  replace: true,
};

/** `wanted`: the palette is what the drop is opening on (a selection read for
 *  a palette the user already left is not shown later by surprise). */
export function createSelectionStore(wanted: () => boolean): SelectionStore {
  const [current, setCurrent] = createSignal<SelectionInfo | null>(null);
  const unlisten = on<SelectionInfo | null>("astra://selection", (info) => {
    if (!info || wanted()) setCurrent(info);
  });
  if (!IS_TAURI && new URLSearchParams(location.search).has("selection")) setCurrent(DEMO);
  return {
    current,
    dismiss() {
      const s = current();
      setCurrent(null);
      if (s && IS_TAURI) void selectionBridge.forget(s.id);
    },
    clear() {
      if (IS_TAURI) setCurrent(null);
    },
    async replace(id, text) {
      if (!IS_TAURI) return "copied";
      const r = await selectionBridge.replace(id, text);
      return r.ok ? r.value : "failed";
    },
    dispose: () => void unlisten.then((f) => f()),
  };
}
