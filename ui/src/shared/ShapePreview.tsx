// A live preview of a shape (drop, notch or island) on a little screen, for
// choosing one in Settings › Drop and in the setup. The outline is the real
// one (bodies/bubble/layout.ts) at half size, driven by the same springs:
// at rest it waits at the edge, under the pointer it wakes, and the chosen one
// opens into its panel, so the choice shows what it will look like.
//
// Pure SVG; one frame loop shared with the window, idle when settled.

import { createEffect, on, onCleanup, onMount, type JSX } from "solid-js";
import physics from "./tokens/physics.json";
import { frames } from "./motion/frames";
import { Spring, springs } from "./motion/spring";
import { dropShape, FALL, RISE, shapePath, smooth, type Shape } from "../bodies/bubble/layout";
import type { DisplayMode } from "./bridge";
import "./shapePreview.css";

/** The slice of screen shown, in logical px (drawn at about two thirds). */
const SCREEN = { width: 336, height: 190 };
const PANEL = { width: 250, height: 96 };
const T = physics.drop;
const N = physics.notch;
const I = physics.island;

export function ShapePreview(props: {
  mode: DisplayMode;
  open: boolean;
  hover: boolean;
  reduced?: boolean;
  /** Drop mode: floating below the edge (Settings › Drop › gap > 0), the drop icon; else hanging from it. */
  floating?: boolean;
}): JSX.Element {
  let path!: SVGPathElement;
  let sheen!: SVGPathElement;
  let clip!: SVGPathElement;
  let pointer!: SVGCircleElement;
  const mid = SCREEN.width / 2;
  const e = new Spring(0, springs.drip);
  const hv = new Spring(0, springs.drip);
  const nw = new Spring(N.width, springs.drip);
  const ox = new Spring(0, springs.morph);
  const oy = new Spring(0, springs.unfold);
  const r = new Spring(T.radius, springs.drip);

  const token = (t: { response: number; damping: number }) => (props.reduced ? springs.reduced : t);

  const retarget = () => {
    const island = props.mode === "island";
    const fixed = props.mode !== "bubble";
    const awake = props.hover || props.open;
    if (fixed) {
      e.to(1, token(island ? springs.island : springs.drip));
      hv.to(awake && !props.open ? 1 : 0, token(island ? springs.island : springs.drip));
      nw.to(island ? I.width : N.width, token(springs.drip));
    } else {
      // The drop at rest peeks a bead out of the edge; under the pointer it hangs.
      e.to(props.open ? 1 : awake ? 1 : FALL.top, token(props.open ? springs.drip : springs.fall));
      r.to(awake ? T.hoverRadius : T.radius, token(springs.drip));
    }
    ox.to(props.open ? 1 : 0, token(island ? springs.island : props.open ? springs.morph : springs.unfold));
    oy.to(props.open ? 1 : 0, token(island ? springs.island : props.open ? springs.unfold : springs.morph));
    if (props.reduced) {
      for (const s of [e, hv, nw, ox, oy, r]) s.jump(s.target);
    }
    frames.request();
  };

  const shape = (): Shape =>
    dropShape(
      {
        e: e.value,
        ev: props.reduced ? 0 : e.velocity,
        r: r.value,
        nx: mid,
        bx: mid,
        ox: ox.value,
        oy: oy.value,
        px: mid,
        panel: PANEL,
        float: props.mode === "bubble" && (props.floating ?? true) ? smooth(e.value / RISE) : 0,
        notch: props.mode === "notch" ? { width: nw.value, height: N.height, hover: hv.value } : undefined,
        island: props.mode === "island" ? { width: nw.value, height: I.height, hover: hv.value } : undefined,
      },
      T,
      N,
      I,
    );

  const draw = () => {
    const s = shape();
    // Floating: the gap (3 px as in the app's default) below the edge.
    if (props.mode === "bubble" && (props.floating ?? true)) s.dy += 3 * smooth(e.value / RISE);
    const d = shapePath(s);
    path.setAttribute("d", d);
    clip.setAttribute("d", d);
    sheen.setAttribute("d", d);
    sheen.style.opacity = String(props.mode === "bubble" ? 1 - Math.min(1, Math.max(ox.value, oy.value) * 2) : 0);
    // The pointer that woke the drop, just under it.
    const show = props.mode === "bubble" && (props.hover || props.open) && !props.open;
    pointer.style.opacity = show ? "1" : "0";
    pointer.setAttribute("cy", String(Math.max(16, s.dy + s.yb + 9)));
  };

  const tick = (dt: number): boolean => {
    let busy = false;
    for (const s of [nw, ox, oy]) busy = s.advance(dt, 0.05) || busy;
    for (const s of [e, hv, r]) busy = s.advance(dt, 0.002) || busy;
    draw();
    return busy;
  };

  let remove = () => {};
  onMount(() => {
    remove = frames.add(tick);
    retarget();
    draw();
  });
  onCleanup(() => remove());
  createEffect(on([() => props.mode, () => props.open, () => props.hover, () => props.reduced], retarget, { defer: true }));

  const id = `sp${Math.random().toString(36).slice(2, 8)}`;
  return (
    <svg class="shape-preview" viewBox={`0 0 ${SCREEN.width} ${SCREEN.height}`} aria-hidden="true" data-mode={props.mode}>
      <defs>
        <linearGradient id={`${id}-wall`} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" class="shape-preview-wall-a" />
          <stop offset="1" class="shape-preview-wall-b" />
        </linearGradient>
        <clipPath id={`${id}-clip`}>
          <path ref={clip} />
        </clipPath>
        <radialGradient id={`${id}-light`} cx="0.36" cy="0.28" r="0.85">
          <stop offset="0" class="shape-preview-light-a" />
          <stop offset="0.42" class="shape-preview-light-b" />
          <stop offset="0.8" class="shape-preview-light-c" />
          <stop offset="1" class="shape-preview-light-d" />
        </radialGradient>
      </defs>
      <rect class="shape-preview-screen" x="0" y="0" width={SCREEN.width} height={SCREEN.height} rx="18" fill={`url(#${id}-wall)`} />
      {/* A couple of windows on the desktop, so the edge reads as a screen. */}
      <rect class="shape-preview-window" x="26" y="44" width="150" height="118" rx="10" />
      <rect class="shape-preview-window" x="190" y="70" width="120" height="92" rx="10" />
      <path ref={path} class="shape-preview-shape" />
      <path ref={sheen} class="shape-preview-sheen" fill={`url(#${id}-light)`} />
      {/* What the open panel holds: a few quiet lines. */}
      <g class="shape-preview-content" clip-path={`url(#${id}-clip)`}>
        <rect x={mid - PANEL.width / 2 + 20} y="24" width="30" height="30" rx="8" />
        <rect x={mid - PANEL.width / 2 + 60} y="27" width="104" height="9" rx="4.5" />
        <rect x={mid - PANEL.width / 2 + 60} y="43" width="72" height="7" rx="3.5" />
        <rect x={mid - PANEL.width / 2 + 20} y="70" width={PANEL.width - 40} height="7" rx="3.5" />
      </g>
      <circle ref={pointer} class="shape-preview-pointer" cx={mid + 8} cy="40" r="3.5" />
    </svg>
  );
}
