// Choosing a shape — drop, notch or island — from three cards, each with a
// live preview (ShapePreview): the chosen one is shown open, the one under the
// pointer wakes. Used by Settings › Drop and by the setup.

import { createSignal, For, type JSX } from "solid-js";
import { ShapePreview } from "./ShapePreview";
import type { DisplayMode } from "./bridge";
import "./shapeChooser.css";

export const SHAPES: DisplayMode[] = ["bubble", "notch", "island"];

export function ShapeChooser(props: {
  value: DisplayMode;
  onChange: (mode: DisplayMode) => void;
  /** The drop needs the pointer everywhere (not on Wayland): disabled where it cannot work. */
  dropAvailable: boolean;
  /** Each card's name and one line about it. */
  name: (mode: DisplayMode) => string;
  text: (mode: DisplayMode) => string;
  groupLabel: string;
  reduced?: boolean;
  /** The drop floats below the edge (Settings › Drop › gap > 0): shown as the drop icon. */
  floating?: boolean;
}): JSX.Element {
  const [hovered, setHovered] = createSignal<DisplayMode | null>(null);
  return (
    <div class="shape-chooser" role="radiogroup" aria-label={props.groupLabel}>
      <For each={SHAPES}>
        {(m) => {
          const disabled = () => m === "bubble" && !props.dropAvailable;
          const on = () => props.value === m;
          // A plain accessor, not an expression: ShapePreview reads it in its
          // animation frames, outside any root, where Solid's memo wrapper
          // for `a && b` would leak a computation per frame.
          const hover = () => hovered() === m && !disabled();
          return (
            <button
              type="button"
              class="shape-card"
              role="radio"
              aria-checked={on()}
              data-on={on() ? "" : undefined}
              disabled={disabled()}
              onClick={() => props.onChange(m)}
              onPointerEnter={() => setHovered(m)}
              onPointerLeave={() => setHovered((h) => (h === m ? null : h))}
              onFocus={() => setHovered(m)}
              onBlur={() => setHovered((h) => (h === m ? null : h))}
            >
              <ShapePreview mode={m} open={on()} hover={hover()} reduced={props.reduced} floating={props.floating} />
              <span class="shape-card-name">{props.name(m)}</span>
              <span class="shape-card-text">{props.text(m)}</span>
            </button>
          );
        }}
      </For>
    </div>
  );
}
