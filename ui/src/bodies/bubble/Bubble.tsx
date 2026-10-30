import { createEffect, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { bridge, IS_TAURI, isFixedMode, on, type AtX, type CursorEvent, type DisplayMode, type MotionPreset, type Placement } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { Panel, type Pager, type ViewSpec } from "../../panel/Panel";
import { ActivityGlyph, ActivityGlyphs, type Activity } from "./Activity";
import { BubbleController } from "./controller";
import type { Presence } from "./presence";
import { onAccent } from "../../shared/look";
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
  /** Island mode: a second thing going on, in a bubble beside the pill. */
  secondary?: Activity | null;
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
  /** The accent colour (`#rrggbb`): Windows' or ASTRA's. */
  accent?: string;
  outline: boolean;
  /** What the open panel shows. */
  view: ViewSpec;
  /** Page dots when several views are available. */
  pager?: Pager;
  onPresence?: (p: Presence) => void;
  /** A click on the closed drop, just before it opens (to pick what it opens
   *  on); `side`: it landed on the island's side bubble. */
  onTap?: (side: boolean) => void;
  /** Lets the views close the panel (an answered alert, a button). */
  bindClose?: (close: () => void) => void;
  /** Lets the app open the panel by itself (alerts). */
  bindReveal?: (reveal: (x?: number) => void) => void;
}

export function Bubble(props: Props): JSX.Element {
  let stage!: HTMLDivElement;
  let drop!: SVGPathElement;
  let sheen!: SVGPathElement;
  let spec!: SVGEllipseElement;
  let liquid!: SVGGElement;
  let film!: SVGRectElement;
  let drip!: SVGEllipseElement;
  let ripple!: SVGCircleElement;
  let content!: HTMLDivElement;
  let compact!: HTMLDivElement;
  let compactSide!: HTMLDivElement;
  let debug: HTMLDivElement | undefined;
  let ctl!: BubbleController;
  const [expanded, setExpanded] = createSignal(false);
  // Reduced motion comes resolved from Settings (the user's preset, and
  // Windows' animations only when "follow the system" is on): the system
  // setting is never added here on its own.
  const applyReduced = () => ctl?.setReducedMotion(props.reducedMotion);

  onMount(() => {
    ctl = new BubbleController(
      { stage, drop, sheen, spec, liquid, film, drip, ripple, content, compact, compactSide, debug: debug ?? null },
      props.placement,
      props.reducedMotion,
    );
    ctl.onPresence = (p) => {
      setExpanded(p === "expanded" || p === "interactive");
      props.onPresence?.(p);
    };
    props.bindClose?.(() => ctl.close());
    const tap = (x: number) => {
      if (!ctl.machine.expanded) props.onTap?.(ctl.hitSide(x));
      ctl.tap(x);
    };
    props.bindReveal?.((x) => ctl.reveal(x ?? ctl.cursorX()));

    const unlisten: Array<Promise<() => void>> = [
      on<CursorEvent>("astra://cursor", (c) => ctl.setCursor(c.x, c.y, c.far)),
      on<AtX>("astra://tap", (t) => tap(t.x)),
      on<null>("astra://outside-press", () => ctl.outsidePress()),
      on<AtX>("astra://reveal", (r) => ctl.reveal(r.x)),
    ];

    applyReduced();

    // In a plain browser (`npm run dev`), and where no app may read the pointer
    // (Wayland: the window only gets the mouse over its own shape), the page
    // stands in for Rust: the mouse is the cursor feed and a click on the drop
    // is a tap.
    let cleanupDev = () => {};
    if (!IS_TAURI || props.pagePointer) {
      const move = (e: MouseEvent) => ctl.setCursor(e.clientX, e.clientY, false);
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
    if (ctl) ctl.setActivity(!!a, a?.kind === "media" && !!a.lyric, !!props.secondary);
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

  return (
    <div class="stage" ref={stage} data-outline={props.outline ? "" : undefined} data-presence="hidden">
      <svg class="liquid">
        <defs>
          {/* The light on the liquid: brighter up and to the left, a thin rim below. */}
          <radialGradient id="drop-light" cx="0.36" cy="0.28" r="0.85">
            <stop offset="0" class="drop-light-a" />
            <stop offset="0.42" class="drop-light-b" />
            <stop offset="0.8" class="drop-light-c" />
            <stop offset="1" class="drop-light-d" />
          </radialGradient>
          {/* The highlight on the bulb: a soft spot, not a sticker. */}
          <radialGradient id="drop-spec" cx="0.5" cy="0.5" r="0.5">
            <stop offset="0" class="drop-spec-a" />
            <stop offset="0.55" class="drop-spec-b" />
            <stop offset="1" class="drop-spec-c" />
          </radialGradient>
          {/* Blur + alpha contrast: two shapes close together merge like liquid. */}
          <filter id="goo" x="-20%" y="-50%" width="140%" height="200%" color-interpolation-filters="sRGB">
            <feGaussianBlur in="SourceGraphic" stdDeviation="3" result="blur" />
            <feColorMatrix in="blur" type="matrix" values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 20 -8" />
          </filter>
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
        <path ref={sheen} class="sheen" fill="url(#drop-light)" />
        <ellipse ref={spec} class="spec" fill="url(#drop-spec)" />
        <ellipse ref={drip} class="drip" rx="2.5" ry="2.5" />
        <circle ref={ripple} class="ripple" r="10" />
      </svg>

      <div class="compact" ref={compact} aria-hidden="true">
        <ActivityGlyphs activity={isFixedMode(props.mode ?? "bubble") ? (props.activity ?? null) : null} />
      </div>
      <div class="compact compact-side" ref={compactSide} aria-hidden="true">
        <ActivityGlyph activity={props.mode === "island" ? (props.secondary ?? null) : null} />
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
