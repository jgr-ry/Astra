// Surface window entry: boot from Rust, then mount the active body.
import { createMemo, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { Bubble } from "./bodies/bubble/Bubble";
import type { Presence } from "./bodies/bubble/presence";
import { availableViews, chooseView, type ViewId } from "./panel/router";
import { agentView, approvalView } from "./panel/views/Agent";
import { clockView } from "./panel/views/Clock";
import { mediaView } from "./panel/views/Media";
import type { ViewSpec } from "./panel/Panel";
import { createAgentsStore } from "./state/agents";
import { createMediaStore } from "./state/media";
import physics from "./shared/tokens/physics.json";
import { bridge, on, type BootInfo, type MotionPreset, type Placement, type SettingsSnapshot } from "./shared/bridge";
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
  render(() => {
    const media = createMediaStore();
    const agents = createAgentsStore();
    // Settings apply live; a new language or the outline switch reloads the page.
    const [reduced, setReduced] = createSignal(boot?.reducedMotion ?? false);
    const [preset, setPreset] = createSignal<MotionPreset>(boot?.motionPreset ?? "full");
    const [showMedia, setShowMedia] = createSignal(boot?.showMedia ?? true);
    const outline = boot?.outline ?? new URLSearchParams(location.search).has("outline");
    void on<SettingsSnapshot | null>("astra://settings-changed", (snap) => {
      if (!snap) return;
      if (snap.language.tag !== catalog.tag || snap.developer.outline !== outline) {
        location.reload();
        return;
      }
      setPreset(snap.motion.preset);
      setReduced(snap.motion.preset === "reduced" || (snap.motion.followSystem && snap.systemReducedMotion));
      setShowMedia(snap.general.showMedia);
    });
    let closePanel = () => {};
    const [presence, setPresence] = createSignal<Presence>("hidden");
    const open = () => presence() === "expanded" || presence() === "interactive";
    // The view picked with the page dots, until the drop goes away.
    const [chosen, setChosen] = createSignal<ViewId | null>(null);
    const available = createMemo(() =>
      availableViews({ approval: agents.approval() !== null, agent: agents.active(), media: showMedia() && media.info() !== null }),
    );
    const current = createMemo(() => chooseView(available(), chosen()));
    const views: Record<ViewId, ViewSpec> = {
      approval: approvalView(catalog, agents, () => closePanel()),
      agent: agentView(catalog, agents),
      media: mediaView(catalog, media, open),
      clock: clockView(catalog),
    };
    return (
      <Bubble
        catalog={catalog}
        placement={placement}
        reducedMotion={reduced()}
        motionPreset={preset()}
        outline={outline}
        view={views[current()]}
        pager={{
          count: available().length,
          index: available().indexOf(current()),
          select: (i) => setChosen(available()[i] ?? null),
          label: catalog.t("panel.pages"),
        }}
        bindClose={(close) => (closePanel = close)}
        onPresence={(p) => {
          setPresence(p);
          if (p === "hidden") setChosen(null);
        }}
      />
    );
  }, root);
  void bridge.log("info", `surface ready (${catalog.tag})`);
}

void main();
