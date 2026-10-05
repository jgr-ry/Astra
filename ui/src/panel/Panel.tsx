// The open panel's content: one view at a time, swapped with Apple-like
// continuity — the old view leaves (fade, blur, slight shrink) while the body
// morphs to the new size, then the new view arrives a beat later.

import { createEffect, For, createSignal, on, type JSX } from "solid-js";
import type { Size } from "../bodies/bubble/layout";
import "./panel.css";

export interface ViewSpec {
  /** Changing the id swaps views; the same id with new data updates in place. */
  id: string;
  size: Size;
  /** Needs an answer (approval, question): the panel does not close on its own. */
  pinned?: boolean;
  render: () => JSX.Element;
}

interface Layer {
  key: number;
  spec: ViewSpec;
  phase: "enter" | "shown" | "leave";
}

const LEAVE_MS = 170;
const ENTER_DELAY_MS = 120;

export function Panel(props: { view: ViewSpec }): JSX.Element {
  let next = 0;
  const [layers, setLayers] = createSignal<Layer[]>([{ key: next++, spec: props.view, phase: "shown" }]);

  createEffect(
    on(
      () => props.view,
      (view) => {
        const current = layers().find((l) => l.phase !== "leave");
        if (current && current.spec.id === view.id) {
          // Same view, new data: update in place, no transition.
          setLayers((ls) => ls.map((l) => (l === current ? { ...l, spec: view } : l)));
          return;
        }
        const key = next++;
        setLayers((ls) => [...ls.map((l) => (l.phase === "leave" ? l : { ...l, phase: "leave" as const })), { key, spec: view, phase: "enter" }]);
        window.setTimeout(() => setLayers((ls) => ls.filter((l) => l.phase !== "leave" || l.key > key)), LEAVE_MS);
        window.setTimeout(() => setLayers((ls) => ls.map((l) => (l.key === key ? { ...l, phase: "shown" } : l))), ENTER_DELAY_MS);
      },
      { defer: true },
    ),
  );

  return (
    <For each={layers()}>
      {(layer) => (
        <div class="view" data-phase={layer.phase} style={{ width: `${layer.spec.size.width}px`, height: `${layer.spec.size.height}px` }}>
          {layer.spec.render()}
        </div>
      )}
    </For>
  );
}
