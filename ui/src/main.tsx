// Surface window entry: boot from Rust, then mount the active body.
import { render } from "solid-js/web";
import { Bubble } from "./bodies/bubble/Bubble";
import { clockView } from "./panel/views/Clock";
import physics from "./shared/tokens/physics.json";
import { bridge, type BootInfo, type Placement } from "./shared/bridge";
import { Catalog } from "./shared/i18n";
import { applyTheme } from "./shared/theme";
import "./global.css";

window.addEventListener("error", (e) => void bridge.log("error", `${e.message} @ ${e.filename}:${e.lineno}`));
window.addEventListener("unhandledrejection", (e) => void bridge.log("error", `unhandled: ${String(e.reason)}`));

/** Stand-in placement for `npm run dev` in a browser: the page is the window. */
function browserPlacement(): Placement {
  return {
    bounds: { x: 0, y: 0, width: window.innerWidth, height: 1080 },
    scale: 1,
    windowWidth: window.innerWidth,
    windowHeight: physics.drop.windowHeight,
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
  render(
    () => (
      <Bubble
        catalog={catalog}
        placement={placement}
        reducedMotion={boot?.reducedMotion ?? false}
        outline={boot?.outline ?? new URLSearchParams(location.search).has("outline")}
        view={clockView(catalog)}
      />
    ),
    root,
  );
  void bridge.log("info", `surface ready (${catalog.tag})`);
}

void main();
