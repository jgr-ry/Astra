// The orb (Settings › Personality): a small sphere of light, Siri-like, that
// lives in the closed notch or island while nothing else is on show. Colours
// flow inside it as it breathes; it beats with the music, swells as it
// listens and ripples as it speaks ("Oye ASTRA"), flashes and throws sparks
// when something finishes, glows a soft red when something fails, dims and
// slows when it dozes, and leans towards the pointer. When something comes to
// the island it shrinks away (never a small companion in a corner).
//
// Cheap on purpose: four blurred colour blobs inside a clipped ball, each
// moved only by CSS transforms (the compositor's work, no paint, no script);
// everything stands still while the panel is open, the page hidden, it is
// away, or with reduced motion. What it does comes from state/mascot.ts.

import { For, type JSX } from "solid-js";
import type { MascotPose } from "../../state/mascot";
import "./mascot.css";

export function Mascot(props: {
  pose: MascotPose;
  /** -1 (left) … 1 (right): where the pointer is. */
  look: number;
  /** Something else is on show: it shrinks away. */
  away: boolean;
  size: "small" | "normal" | "large";
  /** The panel is open, the page hidden or it is away: everything holds still. */
  paused: boolean;
}): JSX.Element {
  return (
    <span
      class="orb"
      data-pose={props.pose}
      data-size={props.size}
      data-away={props.away ? "" : undefined}
      data-paused={props.paused ? "" : undefined}
      style={{ "--look": String(props.look) }}
      aria-hidden="true"
    >
      <span class="orb-halo" />
      <span class="orb-burst" />
      <span class="orb-wave" />
      <span class="orb-wave orb-wave-2" />
      <span class="orb-body">
        <span class="orb-ball">
          <span class="orb-blob orb-b1" />
          <span class="orb-blob orb-b2" />
          <span class="orb-blob orb-b3" />
          <span class="orb-blob orb-b4" />
          <span class="orb-core" />
          <span class="orb-gloss" />
        </span>
      </span>
      <span class="orb-sparks">
        <For each={[0, 1, 2, 3, 4, 5, 6, 7]}>{(k) => <i style={{ "--k": String(k) }} />}</For>
      </span>
    </span>
  );
}
