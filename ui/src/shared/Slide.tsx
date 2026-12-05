// A line that glides sideways once when it does not fit (shared/slideTiming.ts):
// measured when the text or the room changes; with reduced motion it stays
// put and ends in "…" as before.

import { createEffect, createSignal, on, onCleanup, onMount, type JSX } from "solid-js";
import { SLIDE_DELAY, slideBy, slideMs } from "./slideTiming";
import "./slide.css";

/** `within`: how long the line stays (ms), when known. */
export function Slide(props: { text: string; class?: string; within?: number }): JSX.Element {
  let box!: HTMLSpanElement;
  let inner!: HTMLSpanElement;
  const [by, setBy] = createSignal(0);
  let frame = 0;
  const measure = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => setBy(slideBy(inner.scrollWidth, box.clientWidth)));
  };
  // A new line starts again from its beginning.
  createEffect(
    on(
      () => props.text,
      () => {
        setBy(0);
        measure();
      },
    ),
  );
  onMount(() => {
    // The pill grows to its width after the text arrives: measure again then.
    const ro = new ResizeObserver(() => measure());
    ro.observe(box);
    onCleanup(() => {
      ro.disconnect();
      cancelAnimationFrame(frame);
    });
  });
  return (
    <span
      ref={box}
      class={`slide ${props.class ?? ""}`}
      data-slide={by() > 0 ? "" : undefined}
      style={{ "--slide-by": `${-by()}px`, "--slide-ms": `${slideMs(by(), props.within)}ms`, "--slide-delay": `${SLIDE_DELAY}ms` }}
    >
      <span ref={inner} class="slide-inner">
        {props.text}
      </span>
    </span>
  );
}
