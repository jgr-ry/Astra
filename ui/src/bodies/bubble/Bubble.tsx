import { createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { bridge, IS_TAURI, on, type CursorEvent, type DragEvent, type Placement } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { BubbleController } from "./controller";
import type { Presence } from "./presence";
import "./bubble.css";

interface Props {
  catalog: Catalog;
  placement: Placement;
  reducedMotion: boolean;
}

export function Bubble(props: Props): JSX.Element {
  let stage!: HTMLDivElement;
  let body!: HTMLDivElement;
  let card!: HTMLDivElement;
  let core!: HTMLDivElement;

  const [presence, setPresence] = createSignal<Presence>("hidden");
  const [now, setNow] = createSignal(new Date());
  const t = (key: string) => props.catalog.t(key);
  const timeFmt = new Intl.DateTimeFormat(props.catalog.tag, { hour: "2-digit", minute: "2-digit" });
  const dateFmt = new Intl.DateTimeFormat(props.catalog.tag, { weekday: "long", day: "numeric", month: "long" });
  const expanded = () => presence() === "expanded" || presence() === "interactive";

  onMount(() => {
    const ctl = new BubbleController({ stage, body, card, core }, props.placement, props.reducedMotion);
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
      const up = () => ctl.tap();
      document.addEventListener("mousemove", move);
      document.addEventListener("mouseleave", leave);
      body.addEventListener("click", up);
      cleanupDev = () => {
        document.removeEventListener("mousemove", move);
        document.removeEventListener("mouseleave", leave);
        body.removeEventListener("click", up);
      };
    }

    onCleanup(() => {
      ctl.dispose();
      media.removeEventListener("change", onMedia);
      cleanupDev();
      if (clock !== null) window.clearInterval(clock);
      unlisten.forEach((p) => void p.then((f) => f()));
    });

    body.addEventListener("pointerdown", (e) => {
      if (e.button === 0 && IS_TAURI) ctl.press();
    });
  });

  return (
    <div class="stage" ref={stage}>
      <div
        class="body"
        ref={body}
        role="button"
        aria-label={t("bubble.a11y.label")}
        aria-expanded={expanded()}
        data-presence="hidden"
      >
        <div class="core" ref={core} />
        <div class="card" ref={card} aria-hidden={!expanded()}>
          <span class="label">{t("bubble.clock.label")}</span>
          <span class="time">{timeFmt.format(now())}</span>
          <span class="date">{dateFmt.format(now())}</span>
        </div>
      </div>
    </div>
  );
}

export function logBubbleError(err: unknown): void {
  void bridge.log("error", `bubble: ${String(err)}`);
}
