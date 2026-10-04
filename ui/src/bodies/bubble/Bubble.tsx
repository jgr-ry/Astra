import { createSignal, onCleanup, onMount, type JSX } from "solid-js";
import physics from "../../shared/tokens/physics.json";
import { bridge, IS_TAURI, on, type CursorEvent, type DragEvent, type Placement } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { BubbleController } from "./controller";
import type { Presence } from "./presence";
import "./bubble.css";

interface Props {
  catalog: Catalog;
  placement: Placement;
  reducedMotion: boolean;
  outline: boolean;
}

export function Bubble(props: Props): JSX.Element {
  let stage!: HTMLDivElement;
  let drop!: HTMLDivElement;
  let lip!: HTMLDivElement;
  let shine!: HTMLDivElement;
  let content!: HTMLDivElement;
  let debug: HTMLDivElement | undefined;

  const [presence, setPresence] = createSignal<Presence>("hidden");
  const [now, setNow] = createSignal(new Date());
  const t = (key: string) => props.catalog.t(key);
  const timeFmt = new Intl.DateTimeFormat(props.catalog.tag, { hour: "2-digit", minute: "2-digit" });
  const dayFmt = new Intl.DateTimeFormat(props.catalog.tag, { weekday: "long" });
  const dateFmt = new Intl.DateTimeFormat(props.catalog.tag, { day: "numeric", month: "long" });
  const expanded = () => presence() === "expanded" || presence() === "interactive";

  onMount(() => {
    const ctl = new BubbleController(
      { stage, drop, lip, shine, content, debug: debug ?? null },
      props.placement,
      props.reducedMotion,
    );
    let clock: number | null = null;
    ctl.onPresence = (p) => {
      setPresence(p);
      const open = p === "expanded" || p === "interactive";
      if (open && clock === null) {
        setNow(new Date());
        clock = window.setInterval(() => setNow(new Date()), 10_000);
      } else if (!open && clock !== null) {
        window.clearInterval(clock);
        clock = null;
      }
    };

    const unlisten: Array<Promise<() => void>> = [
      on<Placement>("astra://placement", (p) => ctl.setPlacement(p)),
      on<CursorEvent>("astra://cursor", (c) => ctl.setCursor(c.x, c.y, c.far)),
      on<DragEvent>("astra://drag", (d) => ctl.drag(d)),
      on<null>("astra://tap", () => ctl.tap()),
      on<null>("astra://outside-press", () => ctl.outsidePress()),
      on<null>("astra://reveal", () => ctl.reveal()),
    ];

    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onMedia = () => ctl.setReducedMotion(props.reducedMotion || media.matches);
    media.addEventListener("change", onMedia);
    onMedia();

    // In a plain browser (`npm run dev`) the page stands in for Rust: the mouse
    // is the cursor feed and a click is a tap. No dragging there.
    let cleanupDev = () => {};
    if (!IS_TAURI) {
      const move = (e: MouseEvent) => ctl.setCursor(e.clientX, e.clientY, false);
      const leave = () => ctl.setCursor(0, 0, true);
      const click = (e: MouseEvent) => {
        if (e.target === drop || drop.contains(e.target as Node)) ctl.tap();
        else ctl.outsidePress();
      };
      document.addEventListener("mousemove", move);
      document.addEventListener("mouseleave", leave);
      document.addEventListener("click", click);
      cleanupDev = () => {
        document.removeEventListener("mousemove", move);
        document.removeEventListener("mouseleave", leave);
        document.removeEventListener("click", click);
      };
    }

    // Presses on the drop are detected by Rust, in the same tick as the cursor
    // read (a DOM event could race the window's click-through flag). The DOM
    // event is only logged, to check input reaches the page.
    const down = (e: PointerEvent) => void bridge.log("debug", `pointerdown button=${e.button}`);
    drop.addEventListener("pointerdown", down);

    onCleanup(() => {
      ctl.dispose();
      media.removeEventListener("change", onMedia);
      drop.removeEventListener("pointerdown", down);
      cleanupDev();
      if (clock !== null) window.clearInterval(clock);
      unlisten.forEach((p) => void p.then((f) => f()));
    });
  });

  return (
    <div class="stage" ref={stage} data-outline={props.outline ? "" : undefined} data-presence="hidden">
      <svg class="defs" width="0" height="0" aria-hidden="true">
        <defs>
          <filter id="astra-goo" x="-20%" y="-20%" width="140%" height="160%" color-interpolation-filters="sRGB">
            <feGaussianBlur in="SourceGraphic" stdDeviation={physics.bubble.goo} result="blur" />
            <feColorMatrix in="blur" type="matrix" values="1 0 0 0 0  0 1 0 0 0  0 0 1 0 0  0 0 0 24 -10" result="goo" />
            {/* A lit edge and a faint aura, so the black shape reads on black. */}
            <feMorphology in="goo" operator="dilate" radius="1" result="grown" />
            <feFlood flood-color="#ffffff" flood-opacity="0.22" result="rimColor" />
            <feComposite in="rimColor" in2="grown" operator="in" result="rim" />
            <feMorphology in="goo" operator="dilate" radius="2" result="wide" />
            <feGaussianBlur in="wide" stdDeviation="3" result="soft" />
            <feFlood flood-color="#aab8ff" flood-opacity="0.10" result="auraColor" />
            <feComposite in="auraColor" in2="soft" operator="in" result="aura" />
            <feMerge>
              <feMergeNode in="aura" />
              <feMergeNode in="rim" />
              <feMergeNode in="goo" />
            </feMerge>
          </filter>
        </defs>
      </svg>

      <div class="goo">
        <div class="lip" ref={lip} />
        <div
          class="drop"
          ref={drop}
          role="button"
          aria-label={t("bubble.a11y.label")}
          aria-expanded={expanded()}
        />
      </div>
      <div class="shine" ref={shine} />

      <div class="content" ref={content} aria-hidden={!expanded()}>
        <div class="now">
          <span class="label">{t("bubble.clock.label")}</span>
          <span class="time">{timeFmt.format(now())}</span>
        </div>
        <div class="day">
          <span class="weekday">{dayFmt.format(now())}</span>
          <span class="date">{dateFmt.format(now())}</span>
        </div>
      </div>

      {props.outline && <div class="debug" ref={debug}>hidden</div>}
    </div>
  );
}
