// Surface window entry: boot from Rust, then mount the active body.
import { render } from "solid-js/web";
import { Bubble } from "./bodies/bubble/Bubble";
import physics from "./shared/tokens/physics.json";
import { bridge, type BootInfo, type Placement } from "./shared/bridge";
import { Catalog } from "./shared/i18n";
import { applyTheme } from "./shared/theme";
import "./global.css";

window.addEventListener("error", (e) => void bridge.log("error", `${e.message} @ ${e.filename}:${e.lineno}`));
window.addEventListener("unhandledrejection", (e) => void bridge.log("error", `unhandled: ${String(e.reason)}`));

/** Stand-in placement for `npm run dev` in a browser: docked right in a square page. */
function browserPlacement(): Placement {
  const size = physics.bubble.windowSize;
  const inset = physics.bubble.diameter / 2 + physics.bubble.edgeMargin;
  const right = size / 2 + inset;
  return {
    dock: "right",
    work: { x: right - 900, y: 0, width: 900, height: size },
    bounds: { x: right - 900, y: 0, width: 900, height: size },
    scale: 1,
    windowSize: size,
    moving: false,
  };
}

async function main() {
  const boot: BootInfo | null = await bridge.boot();
  const catalog = new Catalog(boot?.language.tag ?? navigator.language);
  document.documentElement.lang = catalog.tag;
  applyTheme(boot?.theme ?? "dark");
  const placement = boot?.placement ?? browserPlacement();
  const root = document.getElementById("root");
  if (!root) return;
  render(() => <Bubble catalog={catalog} placement={placement} reducedMotion={boot?.reducedMotion ?? false} />, root);
  void bridge.log("info", `surface ready (${catalog.tag})`);
}

void main();
