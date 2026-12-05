// Astro, the little creature that lives in the closed notch or island
// (Settings › Personality): a round blue blob with an antenna and a spark at
// its tip. It breathes and blinks, looks towards the pointer, falls asleep
// (Zzz) when nothing happens, wakes with a stretch, jumps for joy when
// something finishes, bobs to the music and frets when an agent fails.
//
// Cheap on purpose: the body is a static drawing; everything that moves is
// an HTML layer animated with CSS transforms and opacity (the compositor's
// work, no paint, no script), paused while the panel is open or the page
// hidden, and still with reduced motion. What it does comes from
// state/mascot.ts.

import { For, type JSX } from "solid-js";
import type { MascotPose } from "../../state/mascot";
import "./mascot.css";

/** The body, the antenna and the cheeks, in a 40×40 box (the face is HTML on top). */
function Body(): JSX.Element {
  return (
    <svg class="m-draw" viewBox="0 0 40 40" aria-hidden="true">
      <defs>
        <radialGradient id="m-skin" cx="0.38" cy="0.3" r="0.85">
          <stop offset="0" class="m-skin-a" />
          <stop offset="0.55" class="m-skin-b" />
          <stop offset="1" class="m-skin-c" />
        </radialGradient>
        <radialGradient id="m-glow" cx="0.5" cy="0.5" r="0.5">
          <stop offset="0" class="m-glow-a" />
          <stop offset="1" class="m-glow-b" />
        </radialGradient>
      </defs>
      <circle cx="20" cy="24" r="16" fill="url(#m-glow)" />
      <path class="m-stalk" d="M20 14.2c0-3.6 1-6.2 3.2-8.4" />
      <path class="m-body" d="M20 13c6.9 0 12.2 4.8 12.2 11.2 0 6.3-5.3 10.8-12.2 10.8S7.8 30.5 7.8 24.2C7.8 17.8 13.1 13 20 13Z" fill="url(#m-skin)" />
      <ellipse class="m-shine" cx="14.6" cy="17.6" rx="3.4" ry="2" transform="rotate(-28 14.6 17.6)" />
      <ellipse class="m-cheek" cx="12.4" cy="28.2" rx="2.2" ry="1.3" />
      <ellipse class="m-cheek" cx="27.6" cy="28.2" rx="2.2" ry="1.3" />
    </svg>
  );
}

export function Mascot(props: {
  pose: MascotPose;
  /** -1 (left) … 1 (right): where the pointer is. */
  look: number;
  /** "rest": alone in the closed shape; "edge": a small companion at its corner. */
  place: "rest" | "edge";
  size: "small" | "normal";
  /** The panel is open or the page hidden: everything holds still. */
  paused: boolean;
}): JSX.Element {
  return (
    <span
      class="mascot"
      data-pose={props.pose}
      data-place={props.place}
      data-size={props.size}
      data-paused={props.paused ? "" : undefined}
      style={{ "--look": String(props.look) }}
      aria-hidden="true"
    >
      <span class="m-hop">
        <span class="m-squash">
          <Body />
          <span class="m-spark" />
          <span class="m-face">
            <span class="m-eyes">
              <span class="m-eye" />
              <span class="m-eye" />
            </span>
            <span class="m-brows" />
            <span class="m-mouth" />
          </span>
          <span class="m-sweat" />
        </span>
      </span>
      <span class="m-zzz">
        <For each={["z", "z", "Z"]}>{(z) => <i>{z}</i>}</For>
      </span>
      <span class="m-sparkles">
        <For each={[0, 1, 2, 3, 4, 5]}>{(k) => <i style={{ "--k": String(k) }} />}</For>
      </span>
      <span class="m-note">♪</span>
    </span>
  );
}
