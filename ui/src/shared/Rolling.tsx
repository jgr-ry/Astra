// Text whose characters roll when they change — a clock, a countdown, a
// temperature: the old character slides up and out, the new one comes up from
// below, as on a phone. Only the characters that changed move; the rest stay
// still. Transforms and opacity only, once per change; none with reduced
// motion (rolling.css). Screen readers get the text once, as it is.

import { createSignal, Index, on, createEffect, Show, type JSX } from "solid-js";
import "./rolling.css";

/** `still`: the text only (it changes too often to roll each time). */
export function Rolling(props: { text: string; class?: string; still?: boolean }): JSX.Element {
  const chars = () => [...props.text];
  return (
    <Show when={!props.still} fallback={<span class={props.class ? `roll ${props.class}` : "roll"}>{props.text}</span>}>
      <span class={props.class ? `roll ${props.class}` : "roll"}>
        <span class="roll-sr">{props.text}</span>
        <span class="roll-chars" aria-hidden="true">
          <Index each={chars()}>{(c) => <RollChar char={c} />}</Index>
        </span>
      </span>
    </Show>
  );
}

interface Shown {
  cur: string;
  prev: string | null;
  /** Down (a count going up) or up (going down, as a countdown does). */
  up: boolean;
}

function RollChar(props: { char: () => string }): JSX.Element {
  const [shown, setShown] = createSignal<Shown>({ cur: props.char(), prev: null, up: true });
  createEffect(
    on(
      props.char,
      (c, before) => {
        if (before === undefined || c === before) return;
        // Digits roll the way the number went; anything else rolls up.
        const a = Number.parseInt(before, 10);
        const b = Number.parseInt(c, 10);
        const up = Number.isNaN(a) || Number.isNaN(b) ? true : b > a || (a === 9 && b === 0);
        setShown({ cur: c, prev: before, up });
      },
      { defer: true },
    ),
  );
  return (
    <span class="roll-slot">
      <Show keyed when={shown()}>
        {(s) => (
          <>
            <Show when={s.prev !== null}>
              <span class="roll-out" data-up={s.up ? "" : undefined}>
                {s.prev}
              </span>
            </Show>
            <span class="roll-in" data-moved={s.prev !== null ? "" : undefined} data-up={s.up ? "" : undefined}>
              {s.cur}
            </span>
          </>
        )}
      </Show>
    </span>
  );
}
