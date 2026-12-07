import { createEffect, createSignal, onCleanup, onMount, Show, type JSX } from "solid-js";
import { bridge, IS_TAURI, isFixedMode, on, type AtX, type CursorEvent, type DisplayMode, type MotionPreset, type Placement } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { Panel, type Pager, type ViewSpec } from "../../panel/Panel";
import { ActivityGlyph, ActivityGlyphs, ActivitySegment, type Activity } from "./Activity";
import { linger } from "../../shared/linger";
import { notchSideOf, pillWidthOf } from "../../panel/notch";
import { BubbleController } from "./controller";
import { QuickAlert } from "./QuickAlert";
import { hudWidth, type ShownHud } from "../../state/hud";
import type { Presence } from "./presence";
import { onAccent } from "../../shared/look";
import { Mascot } from "./Mascot";
import { lookAt, type MascotPose } from "../../state/mascot";
import "./bubble.css";

interface Props {
  catalog: Catalog;
  placement: Placement;
  reducedMotion: boolean;
  motionPreset?: MotionPreset;
  /** Bubble: follows the pointer along the top edge. Notch: rests at the top centre. */
  mode?: DisplayMode;
  /** No global pointer (Linux on Wayland): the page's own mouse events are the
   * pointer, and a click on the shape is a tap — as in a plain browser. */
  pagePointer?: boolean;
  /** Notch mode: what is going on, shown small in the closed notch. */
  activity?: Activity | null;
  /** Notch and island modes: the next things going on (up to two), the
   *  first on the right, the second on the left — each in a bubble beside
   *  the island's pill, or a segment of the notch's black tab. */
  others?: Activity[];
  /** Notch and island: a dot at the right end while an app uses the camera
   *  (green) or only the microphone (yellow). */
  dot?: "camera" | "mic" | null;
  /** Notch and island: a quick alert (M-6) takes the pill for a moment. */
  hud?: ShownHud | null;
  /** Notch and island: the orb (Settings › Personality), and what it does. */
  mascot?: { pose: MascotPose; size: "small" | "normal" } | null;
  /** Drop mode: px between the top of the screen and the drop. */
  gap?: number;
  /** Drop mode: how far below the edge a click opens the closed drop. */
  grab?: number;
  /** An open panel with the pointer away closes after this many seconds. */
  autoCloseSecs?: number;
  /** Accessibility › Text size: the panel's content is drawn this many times
   * larger (and the panel grows with it). 1 = as designed. */
  textScale?: number;
  /** Accessibility: stronger secondary text, lines and fills. */
  contrast?: boolean;
  /** The drop's own colour: black (default) or white. */
  tone?: "dark" | "light";
  /** The accent colour (`#rrggbb`): Windows', the wallpaper's or ASTRA's. */
  accent?: string;
  /** «Liquid Glass» (Settings › Appearance), with how much its tint covers
   *  what is behind (0–1, look.ts `glassTint`); null: the solid drop. */
  glass?: { tint: number } | null;
  outline: boolean;
  /** What the open panel shows. */
  view: ViewSpec;
  /** Page dots when several views are available. */
  pager?: Pager;
  onPresence?: (p: Presence) => void;
  /** A click on the closed drop, just before it opens (to pick what it opens
   *  on): on one of the island's side bubbles (`slot` 0 right, 1 left), on
   *  the camera and microphone dot, or anywhere else (null). */
  /** A tap on the closed shape; `true` when it was taken (the panel does
   *  not open: «Deshacer» on «Sonido en tus AirPods»). */
  onTap?: (on: "side" | "dot" | null, slot?: number) => boolean | void;
  /** Lets the views close the panel (an answered alert, a button). */
  bindClose?: (close: () => void) => void;
  /** Lets the app open the panel by itself (alerts). */
  bindReveal?: (reveal: (x?: number) => void) => void;
}

export function Bubble(props: Props): JSX.Element {
  let stage!: HTMLDivElement;
  let drop!: SVGPathElement;
  let liquid!: SVGGElement;
  let film!: SVGRectElement;
  let drip!: SVGEllipseElement;
  let ripple!: SVGCircleElement;
  let content!: HTMLDivElement;
  let compact!: HTMLDivElement;
  const glassPaths: SVGPathElement[] = [];
  let mascotSlot: HTMLDivElement | undefined;
  const compactSides: HTMLDivElement[] = [];
  let debug: HTMLDivElement | undefined;
  let ctl!: BubbleController;
  const [expanded, setExpanded] = createSignal(false);
  // The mascot looks towards the pointer while it is near (peek, hover), and
  // holds still while the panel is open or the page hidden.
  const [presence, setPresence] = createSignal<Presence>("hidden");
  const [look, setLook] = createSignal(0);
  const [pageHidden, setPageHidden] = createSignal(document.hidden);
  const watchPage = () => setPageHidden(document.hidden);
  document.addEventListener("visibilitychange", watchPage);
  onCleanup(() => document.removeEventListener("visibilitychange", watchPage));
  const near = () => presence() === "peek" || presence() === "hover";
  const follow = (x: number) => {
    if (near()) setLook(lookAt(x, props.placement.windowWidth / 2));
  };
  // Reduced motion comes resolved from Settings (the user's preset, and
  // Windows' animations only when "follow the system" is on): the system
  // setting is never added here on its own.
  const applyReduced = () => ctl?.setReducedMotion(props.reducedMotion);

  onMount(() => {
    ctl = new BubbleController(
      { stage, drop, liquid, film, drip, ripple, content, compact, compactSides, mascot: mascotSlot ?? null, debug: debug ?? null, glass: glassPaths },
      props.placement,
      props.reducedMotion,
    );
    ctl.onPresence = (p) => {
      setExpanded(p === "expanded" || p === "interactive");
      setPresence(p);
      if (p !== "peek" && p !== "hover") setLook(0);
      props.onPresence?.(p);
    };
    ctl.setGlass(!!props.glass);
    props.bindClose?.(() => ctl.close());
    const tap = (x: number) => {
      if (!ctl.machine.expanded) {
        const slot = ctl.hitSide(x);
        const taken = slot !== null ? props.onTap?.("side", slot) : props.onTap?.(props.dot && ctl.hitEnd(x) ? "dot" : null);
        if (taken === true) return;
      }
      ctl.tap(x);
    };
    props.bindReveal?.((x) => ctl.reveal(x ?? ctl.cursorX()));

    const unlisten: Array<Promise<() => void>> = [
      on<CursorEvent>("astra://cursor", (c) => {
        ctl.setCursor(c.x, c.y, c.far);
        follow(c.x);
      }),
      on<AtX>("astra://tap", (t) => tap(t.x)),
      on<null>("astra://outside-press", () => ctl.outsidePress()),
      on<AtX>("astra://reveal", (r) => ctl.reveal(r.x)),
      // A full-screen app came to the front: fade out (the window hides
      // after, surface.rs FADE_OUT); `false`: back, fading in.
      on<boolean>("astra://fade", (out) => stage.toggleAttribute("data-fading", out)),
    ];

    applyReduced();

    // In a plain browser (`npm run dev`), and where no app may read the pointer
    // (Wayland: the window only gets the mouse over its own shape), the page
    // stands in for Rust: the mouse is the cursor feed and a click on the drop
    // is a tap.
    let cleanupDev = () => {};
    if (!IS_TAURI || props.pagePointer) {
      const move = (e: MouseEvent) => {
        ctl.setCursor(e.clientX, e.clientY, false);
        follow(e.clientX);
      };
      const leave = () => ctl.setCursor(0, 400, true);
      const click = (e: MouseEvent) => {
        // Same rule as Rust, on the press (as Rust does): a press on the drawn
        // shape is a tap, anywhere else (outside the open panel's content) is an
        // outside press. On the press, not the click: a button that replaces
        // itself (a tile opening its page) is no longer in the page by then.
        if (e.button !== 0) return;
        // A press anywhere on the open panel (its content, or the outline
        // around it while it is still growing) is the panel's own business.
        if (ctl.machine.expanded && (content.contains(e.target as Node) || ctl.contains(e.clientX, e.clientY))) return;
        if (ctl.contains(e.clientX, e.clientY)) tap(e.clientX);
        else ctl.outsidePress();
      };
      document.addEventListener("mousemove", move);
      document.addEventListener("mouseleave", leave);
      document.addEventListener("mousedown", click);
      cleanupDev = () => {
        document.removeEventListener("mousemove", move);
        document.removeEventListener("mouseleave", leave);
        document.removeEventListener("mousedown", click);
      };
    }

    onCleanup(() => {
      ctl.dispose();
      cleanupDev();
      unlisten.forEach((p) => void p.then((f) => f()));
    });
  });

  // Where the window is (main.tsx listens from before boot, so none is missed).
  createEffect(() => {
    const p = props.placement;
    if (ctl) ctl.setPlacement(p);
  });
  createEffect(() => {
    const preset = props.motionPreset ?? "full";
    if (ctl) ctl.setMotionPreset(preset);
  });
  createEffect(() => {
    void props.reducedMotion;
    applyReduced();
  });
  createEffect(() => {
    const mode = props.mode ?? "bubble";
    if (ctl) ctl.setMode(mode);
  });
  createEffect(() => {
    const a = props.activity;
    const fixed = isFixedMode(props.mode ?? "bubble");
    const sides = fixed ? (props.others ?? []).slice(0, 2).map(notchSideOf) : [];
    const hud = fixed ? (props.hud?.hud ?? null) : null;
    if (!ctl) return;
    if (hud) ctl.setActivity(true, hudWidth(hud), sides);
    else ctl.setActivity(!!a, pillWidthOf(a ?? null), sides);
    ctl.setSwell(!!hud);
  });
  createEffect(() => {
    const secs = props.autoCloseSecs ?? 5;
    if (ctl) ctl.setAutoClose(secs);
  });
  createEffect(() => {
    const gap = props.gap ?? 0;
    if (ctl) ctl.setGap(gap);
  });
  createEffect(() => {
    const grab = props.grab ?? 14;
    if (ctl) ctl.setGrab(grab);
  });
  createEffect(() => {
    const k = props.textScale ?? 1;
    if (ctl) ctl.setTextScale(k);
  });
  // The glass: the layers fade in over the tinted drop (bubble.css), and its
  // paths follow the outline only while it is on.
  createEffect(() => {
    const g = props.glass;
    stage.toggleAttribute("data-glass", !!g);
    if (g) stage.style.setProperty("--glass-tint", String(g.tint));
    ctl?.setGlass(!!g);
  });
  createEffect(() => {
    stage.toggleAttribute("data-contrast", !!props.contrast);
    stage.dataset.tone = props.tone ?? "dark";
    if (props.accent) {
      stage.style.setProperty("--accent", props.accent);
      stage.style.setProperty("--on-accent", onAccent(props.accent));
    } else {
      stage.style.removeProperty("--accent");
      stage.style.removeProperty("--on-accent");
    }
  });

  // The panel takes the size of whatever view is on show.
  createEffect(() => {
    const v = props.view;
    if (ctl) {
      ctl.setPanelSize(v.size);
      ctl.setPinned(!!v.pinned);
      ctl.setStay(!!v.stay);
    }
  });

  // What was in the closed shape animates out as it closes (the reverse of
  // act-in), instead of vanishing; with reduced motion it goes at once.
  const exitMs = () => (props.reducedMotion ? 0 : 240);
  const leavingActivity = linger(() => (isFixedMode(props.mode ?? "bubble") ? (props.activity ?? null) : null), exitMs);
  const leavingDot = linger(() => (isFixedMode(props.mode ?? "bubble") && props.dot ? props.dot : null), exitMs);

  return (
    <div class="stage" ref={stage} data-outline={props.outline ? "" : undefined} data-presence="hidden">
      <svg class="liquid">
        <defs>
          {/* Blur + alpha contrast: two shapes close together merge like liquid.
              The cut (alpha ≈ 0.43) keeps a drop-sized round outline where it
              is without the filter, so switching it on or off does not make
              the drop jump by a pixel. The blur is layout.ts GOO_BLUR. */}
          <filter id="goo" x="-20%" y="-50%" width="140%" height="200%" color-interpolation-filters="sRGB">
            <feGaussianBlur in="SourceGraphic" stdDeviation="3" result="blur" />
            <feColorMatrix in="blur" type="matrix" values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 20 -8.6" />
          </filter>
          {/* «Liquid Glass» (bubble.css): gradients in the shape's own box,
              so the light follows it as it grows; drawn once per change of
              the outline, nothing moves at rest. */}
          <linearGradient id="glass-sheen" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" class="glass-stop" stop-opacity="0.2" />
            <stop offset="0.28" class="glass-stop" stop-opacity="0.06" />
            <stop offset="0.62" class="glass-stop" stop-opacity="0" />
            <stop offset="1" class="glass-stop" stop-opacity="0.05" />
          </linearGradient>
          <linearGradient id="glass-rim" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" class="glass-stop" stop-opacity="0.85" />
            <stop offset="0.3" class="glass-stop" stop-opacity="0.22" />
            <stop offset="0.7" class="glass-stop" stop-opacity="0.1" />
            <stop offset="1" class="glass-stop" stop-opacity="0.5" />
          </linearGradient>
          <radialGradient id="glass-glow" cx="0.5" cy="1.05" r="0.75">
            <stop offset="0" class="glass-accent" stop-opacity="0.3" />
            <stop offset="1" class="glass-accent" stop-opacity="0" />
          </radialGradient>
          <clipPath id="glass-inside">
            <path ref={(el) => glassPaths.push(el)} />
          </clipPath>
        </defs>
        <g ref={liquid} class="liquid-g">
          <rect ref={film} class="film" x="0" y="-11" width="0" height="10.4" />
          <path
            ref={drop}
            class="drop"
            role="button"
            aria-label={props.catalog.t("bubble.a11y.label")}
            aria-expanded={expanded()}
            shape-rendering="geometricPrecision"
          />
        </g>
        <g class="glass" aria-hidden="true">
          <path ref={(el) => glassPaths.push(el)} class="glass-glow" />
          <path ref={(el) => glassPaths.push(el)} class="glass-sheen" />
          <path ref={(el) => glassPaths.push(el)} class="glass-edge" clip-path="url(#glass-inside)" />
          <path ref={(el) => glassPaths.push(el)} class="glass-rim" />
        </g>
        <ellipse ref={drip} class="drip" rx="2.5" ry="2.5" />
        <circle ref={ripple} class="ripple" r="10" />
      </svg>

      <div class="compact" ref={compact} aria-hidden="true" data-dot={props.dot ? "" : undefined}>
        <Show
          keyed
          when={isFixedMode(props.mode ?? "bubble") ? props.hud?.seq : undefined}
          fallback={
            <div class="act-presence" data-leaving={leavingActivity.leaving() ? "" : undefined}>
              <ActivityGlyphs activity={leavingActivity.shown()} />
            </div>
          }
        >
          {(_seq) => <Show when={props.hud?.hud}>{(h) => <QuickAlert hud={h()} until={props.hud?.until} catalog={props.catalog} />}</Show>}
        </Show>
        <Show when={leavingDot.shown()}>{(kind) => <span class="in-use-dot" data-kind={kind()} data-leaving={leavingDot.leaving() ? "" : undefined} />}</Show>
      </div>
      {([0, 1] as const).map((slot) => (
        <div class="compact compact-side" ref={(el) => (compactSides[slot] = el)} aria-hidden="true" data-slot={slot}>
          <Show
            when={props.mode === "notch"}
            fallback={<ActivityGlyph activity={props.mode === "island" ? (props.others?.[slot] ?? null) : null} />}
          >
            <ActivitySegment activity={props.others?.[slot] ?? null} value={!!props.others?.[slot] && notchSideOf(props.others[slot]!) === "value"} />
          </Show>
        </div>
      ))}

      <div class="mascot-slot" ref={mascotSlot} aria-hidden="true">
        <Show when={isFixedMode(props.mode ?? "bubble") && props.mascot}>
          {(m) => (
            <Mascot
              pose={m().pose}
              size={m().size}
              look={look()}
              away={!!props.activity || !!props.hud}
              paused={expanded() || pageHidden() || !!props.activity || !!props.hud}
            />
          )}
        </Show>
      </div>

      <div class="content" ref={content}>
        <Panel view={props.view} pager={props.pager} />
      </div>

      {props.outline && (
        <div class="debug" ref={debug}>
          hidden
        </div>
      )}
    </div>
  );
}

export function logBubbleError(err: unknown): void {
  void bridge.log("error", `bubble: ${String(err)}`);
}
