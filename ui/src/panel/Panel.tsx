// The open panel's content: one view at a time, swapped with Apple-like
// continuity — the old view leaves (fade, blur, slight shrink) while the body
// morphs to the new size, then the new view arrives a beat later.

import { createEffect, For, Show, createSignal, on, type JSX } from "solid-js";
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

/** Page dots under the view, when there is more than one to choose from. */
export interface Pager {
  count: number;
  index: number;
  select: (index: number) => void;
  label: string;
}

const LEAVE_MS = 170;
const ENTER_DELAY_MS = 120;

export function Panel(props: { view: ViewSpec; pager?: Pager }): JSX.Element {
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

  // A wheel or two-finger swipe pages through the views, one step per gesture.
  let wheel = 0;
  let wheelLockedUntil = 0;
  const onWheel = (e: WheelEvent) => {
    const p = props.pager;
    if (!p || p.count < 2) return;
    const now = performance.now();
    if (now < wheelLockedUntil) return;
    wheel += Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    if (Math.abs(wheel) < 40) return;
    const next = Math.min(p.count - 1, Math.max(0, p.index + Math.sign(wheel)));
    wheel = 0;
    wheelLockedUntil = now + 450;
    if (next !== p.index) p.select(next);
  };

  return (
    <div class="panel" onWheel={onWheel}>
      <For each={layers()}>
        {(layer) => (
          <div class="view" data-phase={layer.phase} style={{ width: `${layer.spec.size.width}px`, height: `${layer.spec.size.height}px` }}>
            {layer.spec.render()}
          </div>
        )}
      </For>
      <Show when={props.pager && props.pager.count > 1 ? props.pager : null}>
        {(p) => (
          <div class="pager" role="tablist" aria-label={p().label}>
            <For each={Array.from({ length: p().count }, (_, i) => i)}>
              {(i) => (
                <button
                  class="pager-dot"
                  role="tab"
                  aria-selected={i === p().index}
                  data-on={i === p().index ? "" : undefined}
                  onClick={() => p().select(i)}
                />
              )}
            </For>
          </div>
        )}
      </Show>
    </div>
  );
}
