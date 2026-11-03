// The open panel's content: one view at a time, swapped with Apple-like
// continuity — the old view leaves (fade, blur, slight shrink) while the body
// morphs to the new size, then the new view arrives a beat later. Paging
// through the dots has a direction: the new page comes in from the side it
// lies on and the old one goes out the other way; anything else (an alert, a
// view that is not a page) comes up from the depth.

import { createEffect, For, Show, createSignal, on, type JSX } from "solid-js";
import type { Size } from "../bodies/bubble/layout";
import { pageDirection, type PageDirection } from "./router";
import { wheelMayPage, type WheelGesture } from "./wheel";
import "./panel.css";

export interface ViewSpec {
  /** Changing the id swaps views. A view keeps itself current (its own signals). */
  id: string;
  size: Size;
  /** Needs an answer (approval, question): the panel does not close on its own. */
  pinned?: boolean;
  /** Being typed into: no closing by itself while the pointer is away (a click outside still closes it). */
  stay?: boolean;
  render: () => JSX.Element;
}

type Phase = "enter" | "shown" | "leave";

/** One view on stage. Stable for its whole life: only its phase changes, so its
 *  DOM (and any state inside it) is never rebuilt by a transition. */
interface Layer {
  key: number;
  spec: ViewSpec;
  phase: () => Phase;
  setPhase: (p: Phase) => void;
  dir: () => PageDirection | null;
  setDir: (d: PageDirection | null) => void;
}

function layer(key: number, spec: ViewSpec, phase: Phase, dir: PageDirection | null = null): Layer {
  const [get, set] = createSignal<Phase>(phase);
  const [getDir, setDir] = createSignal<PageDirection | null>(dir);
  return { key, spec, phase: get, setPhase: set, dir: getDir, setDir };
}


/** Page dots under the view, when there is more than one to choose from. */
export interface Pager {
  count: number;
  index: number;
  select: (index: number) => void;
  /** Each dot's name for screen readers ("Music", "Clock"…). */
  label: (index: number) => string;
  groupLabel: string;
  /** The views behind the dots, in order (their ids): paging has a direction. */
  ids?: readonly string[];
}

const LEAVE_MS = 200;
const ENTER_DELAY_MS = 90;

export function Panel(props: { view: ViewSpec; pager?: Pager }): JSX.Element {
  let next = 0;
  const [layers, setLayers] = createSignal<Layer[]>([layer(next++, props.view, "shown")]);

  createEffect(
    on(
      () => props.view,
      (view) => {
        const current = layers().find((l) => l.phase() !== "leave");
        if (current && current.spec.id === view.id) return;
        const dir = pageDirection(props.pager?.ids, current?.spec.id, view.id);
        const entering = layer(next++, view, "enter", dir);
        for (const l of layers()) {
          l.setDir(dir);
          l.setPhase("leave");
        }
        setLayers((ls) => [...ls, entering]);
        window.setTimeout(() => setLayers((ls) => ls.filter((l) => l.phase() !== "leave" || l.key > entering.key)), LEAVE_MS);
        window.setTimeout(() => entering.phase() === "enter" && entering.setPhase("shown"), ENTER_DELAY_MS);
      },
      { defer: true },
    ),
  );

  // A wheel or two-finger swipe pages through the views, one step per gesture.
  // A list that scrolls (the chat, notifications) keeps the wheel until its
  // end, and a strip that scrolls sideways (Today's hours) a sideways swipe;
  // a new gesture there pages (panel/wheel.ts).
  let wheel = 0;
  let wheelLockedUntil = 0;
  const gesture: WheelGesture = { startedAtEnd: true, lastAt: -1e9 };
  const onWheel = (e: WheelEvent) => {
    const p = props.pager;
    if (!p || p.count < 2) return;
    const now = performance.now();
    const list = (e.target as Element | null)?.closest?.(".scrolls") ?? null;
    const row = (e.target as Element | null)?.closest?.(".scrolls-x") ?? null;
    if (!wheelMayPage(gesture, now, e.deltaX, e.deltaY, list, row)) {
      wheel = 0;
      return;
    }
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
          <div
            class="view"
            data-phase={layer.phase()}
            data-dir={layer.dir() ?? undefined}
            // A leaving view takes no more input: a second Enter or click in
            // its last 200 ms would run its action again (two reminders, the
            // same question twice) behind the view that replaced it.
            inert={layer.phase() === "leave"}
            style={{ width: `${layer.spec.size.width}px`, height: `${layer.spec.size.height}px` }}
          >
            {layer.spec.render()}
          </div>
        )}
      </For>
      <Show when={props.pager && props.pager.count > 1 ? props.pager : null}>
        {(p) => (
          <div class="pager" role="tablist" aria-label={p().groupLabel}>
            <For each={Array.from({ length: p().count }, (_, i) => i)}>
              {(i) => (
                <button
                  class="pager-dot"
                  role="tab"
                  aria-selected={i === p().index}
                  aria-label={p().label(i)}
                  title={p().label(i)}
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
