// The snipping layer (round K; ADR 0021): a dim, clear window over the whole
// monitor. Drag a rectangle and Rust captures that part of the screen once
// this window is gone; Enter takes the whole screen; Esc, a right click or
// leaving the window lets it go. Coordinates go out in the monitor's own
// pixels (CSS px × devicePixelRatio).

import { createSignal, onCleanup, onMount, Show, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { bridge, IS_TAURI, snipBridge, type SnipRect } from "../shared/bridge";
import { Catalog } from "../shared/i18n";
import { between, toDevice, type Point } from "./geometry";
import "./snip.css";

window.addEventListener("error", (e) => void bridge.log("error", `snip: ${e.message} @ ${e.filename}:${e.lineno}`));


function Snip(props: { catalog: Catalog }): JSX.Element {
  const t = (k: string) => props.catalog.t(`snip.${k}`);
  const [start, setStart] = createSignal<Point | null>(null);
  const [end, setEnd] = createSignal<Point | null>(null);
  let sent = false;
  const answer = (rect: SnipRect | null) => {
    if (sent) return;
    sent = true;
    if (IS_TAURI) void snipBridge.done(rect);
  };
  const ratio = () => window.devicePixelRatio || 1;
  const rect = () => {
    const a = start();
    const b = end();
    return a && b ? between(a, b) : null;
  };
  const whole = () => answer({ x: 0, y: 0, width: Math.round(window.innerWidth * ratio()), height: Math.round(window.innerHeight * ratio()) });
  const cancel = () => answer(null);

  const down = (e: PointerEvent) => {
    if (e.button === 2) {
      e.preventDefault();
      cancel();
      return;
    }
    if (e.button !== 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    setStart({ x: e.clientX, y: e.clientY });
    setEnd({ x: e.clientX, y: e.clientY });
  };
  const move = (e: PointerEvent) => {
    if (start()) setEnd({ x: e.clientX, y: e.clientY });
  };
  const up = () => {
    const r = rect();
    setStart(null);
    setEnd(null);
    // A click is not a choice: the layer stays for a drag.
    if (r && r.w >= 4 && r.h >= 4) answer(toDevice(r, ratio()));
  };
  const key = (e: KeyboardEvent) => {
    if (e.key === "Escape") cancel();
    else if (e.key === "Enter") whole();
  };
  onMount(() => {
    window.addEventListener("keydown", key);
    // Gone elsewhere (Alt-Tab): nothing is captured.
    window.addEventListener("blur", cancel);
  });
  onCleanup(() => {
    window.removeEventListener("keydown", key);
    window.removeEventListener("blur", cancel);
  });

  return (
    <div class="snip" onPointerDown={down} onPointerMove={move} onPointerUp={up} onContextMenu={(e) => e.preventDefault()}>
      <Show when={rect()} fallback={<div class="snip-dim" />}>
        {(r) => (
          <div class="snip-sel" style={{ left: `${r().x}px`, top: `${r().y}px`, width: `${r().w}px`, height: `${r().h}px` }}>
            <span class="snip-size" data-below={r().y < 34 ? "" : undefined}>
              {Math.round(r().w * ratio())} × {Math.round(r().h * ratio())}
            </span>
          </div>
        )}
      </Show>
      <Show when={!start()}>
        <div class="snip-bar" onPointerDown={(e) => e.stopPropagation()}>
          <span class="snip-hint">{t("hint")}</span>
          <button class="snip-btn" onClick={whole}>
            {t("whole")}
          </button>
          <button class="snip-btn" onClick={cancel}>
            {t("cancel")}
          </button>
        </div>
      </Show>
    </div>
  );
}

async function main() {
  const root = document.getElementById("root");
  if (!root) return;
  const info = IS_TAURI ? await snipBridge.info() : null;
  const catalog = new Catalog(info?.language ?? navigator.language);
  render(() => <Snip catalog={catalog} />, root);
}

void main();
