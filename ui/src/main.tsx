// Surface window entry: boot from Rust, then mount the active body.
import { createMemo, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { Activity } from "./bodies/bubble/Activity";
import { Bubble } from "./bodies/bubble/Bubble";
import type { Presence } from "./bodies/bubble/presence";
import { availableViews, chooseView, type ViewId } from "./panel/router";
import { agentView, approvalView } from "./panel/views/Agent";
import { chatView } from "./panel/views/Chat";
import { integrationsView } from "./panel/views/Integrations";
import { buildActions, paletteView } from "./panel/views/Palette";
import { systemView } from "./panel/views/System";
import { clockView } from "./panel/views/Clock";
import { mediaView } from "./panel/views/Media";
import { noticeView, type Notice } from "./panel/views/Notice";
import type { ViewSpec } from "./panel/Panel";
import { createAgentsStore } from "./state/agents";
import { createChatStore } from "./state/chat";
import { createIntegrationsStore } from "./state/integrations";
import { createMediaStore } from "./state/media";
import physics from "./shared/tokens/physics.json";
import {
  bridge,
  IS_TAURI,
  on,
  settingsBridge,
  type BootInfo,
  type DisplayMode,
  type MotionPreset,
  type Placement,
  type SettingsSnapshot,
} from "./shared/bridge";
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
    const chat = createChatStore();
    // Something happened in an integration: its tiles come first when the drop opens.
    const integrations = createIntegrationsStore(() => setChosen("integrations"));
    // Settings apply live; a new language or the outline switch reloads the page.
    const [reduced, setReduced] = createSignal(boot?.reducedMotion ?? false);
    const [preset, setPreset] = createSignal<MotionPreset>(boot?.motionPreset ?? "full");
    const [showMedia, setShowMedia] = createSignal(boot?.showMedia ?? true);
    const query = new URLSearchParams(location.search);
    const [mode, setMode] = createSignal<DisplayMode>(boot?.displayMode ?? (query.has("notch") ? "notch" : "bubble"));
    const [dnd, setDnd] = createSignal(false);
    void settingsBridge.get().then((s) => s && setDnd(s.general.doNotDisturb));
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
      setMode(snap.general.displayMode);
      setDnd(snap.general.doNotDisturb);
    });
    // Browser preview: Ctrl+K stands in for the global shortcut.
    if (!IS_TAURI) {
      window.addEventListener("keydown", (e) => {
        if (e.ctrlKey && e.key.toLowerCase() === "k") {
          e.preventDefault();
          setChosen("palette");
          revealPanel(window.innerWidth / 2);
        }
      });
    }
    // Notes from automations wait in the drop until dismissed; a rule can also
    // open the drop on a view.
    const [notices, setNotices] = createSignal<Notice[]>([]);
    void on<Notice>("astra://notice", (n) => {
      setNotices((l) => [n, ...l].slice(0, 5));
      setChosen("notice");
    });
    void on<{ view: ViewId }>("astra://show-view", (e) => setChosen(e.view));
    // The global shortcut opens the drop on the command palette.
    void on<{ action: string }>("astra://hotkey", (e) => {
      if (e.action === "palette") setChosen("palette");
    });
    let closePanel = () => {};
    let revealPanel: (x?: number) => void = () => {};
    // A file dragged up to the drop opens the chat, ready to ask about it.
    const [dragging, setDragging] = createSignal(false);
    if (IS_TAURI) {
      void getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "enter") {
          setDragging(true);
          setChosen("chat");
          revealPanel();
        } else if (p.type === "drop") {
          setDragging(false);
          const file = p.paths[0];
          if (file) {
            chat.reset();
            chat.attach(file);
          }
          setChosen("chat");
        } else if (p.type === "leave") {
          setDragging(false);
        }
      });
    }
    const [presence, setPresence] = createSignal<Presence>("hidden");
    const open = () => presence() === "expanded" || presence() === "interactive";
    // The view picked with the page dots, until the drop goes away.
    const [chosen, setChosen] = createSignal<ViewId | null>(null);
    const available = createMemo(() =>
      availableViews({
        approval: agents.approval() !== null,
        agent: agents.active(),
        media: showMedia() && media.info() !== null,
        integrations: integrations.any(),
        notice: notices().length > 0,
      }),
    );
    const current = createMemo(() => chooseView(available(), chosen()));
    // Notch mode: what the closed notch shows. The most pressing thing wins.
    const activity = createMemo<Activity | null>(() => {
      if (agents.approval()) return { kind: "agent", state: "attention" };
      const states = agents.sessions().map((s) => s.state);
      if (states.some((s) => s === "question" || s === "approval")) return { kind: "agent", state: "attention" };
      if (notices().length > 0) return { kind: "notice" };
      if (states.some((s) => s === "working" || s === "thinking")) return { kind: "agent", state: "working" };
      if (states.some((s) => s === "error")) return { kind: "agent", state: "error" };
      if (states.some((s) => s === "finished")) return { kind: "agent", state: "done" };
      const m = media.info();
      if (showMedia() && m?.playing) return { kind: "media", artwork: media.artwork(), playing: true, accent: media.accent() };
      return null;
    });
    const views: Record<ViewId, ViewSpec> = {
      approval: approvalView(catalog, agents, () => closePanel()),
      notice: noticeView(catalog, notices, () => {
        setNotices((l) => l.slice(1));
        if (notices().length === 0) closePanel();
      }),
      agent: agentView(catalog, agents),
      media: mediaView(catalog, media, open),
      integrations: integrationsView(catalog, integrations),
      clock: clockView(catalog, () => setChosen("chat")),
      system: systemView(catalog, open),
      chat: chatView(catalog, chat, open, () => closePanel(), dragging),
      palette: paletteView(
        catalog,
        createMemo(() =>
          buildActions(catalog, {
            hasMedia: media.info() !== null,
            playing: media.info()?.playing ?? false,
            media: (a) => media.command(a),
            dnd: dnd(),
            setDnd: (on) => {
              setDnd(on);
              void settingsBridge.get().then((s) => s && void settingsBridge.set("general", { ...s.general, doNotDisturb: on }));
            },
            newChat: () => {
              chat.reset();
              setChosen("chat");
            },
            agentSession: agents.focused()?.id ?? null,
            openTerminal: (id) => agents.openTerminal(id),
            openEditor: agents.editor() ? (id) => agents.openEditor(id) : undefined,
            close: () => closePanel(),
          }),
        ),
        (text) => {
          setChosen("chat");
          void chat.send(text);
        },
        () => closePanel(),
      ),
    };
    return (
      <Bubble
        catalog={catalog}
        placement={placement}
        reducedMotion={reduced()}
        motionPreset={preset()}
        mode={mode()}
        activity={activity()}
        outline={outline}
        view={views[current()]}
        pager={{
          count: current() === "palette" ? 0 : available().length,
          index: available().indexOf(current()),
          select: (i) => setChosen(available()[i] ?? null),
          label: catalog.t("panel.pages"),
        }}
        bindClose={(close) => (closePanel = close)}
        bindReveal={(reveal) => (revealPanel = reveal)}
        onPresence={(p) => {
          setPresence(p);
          const isOpen = p === "expanded" || p === "interactive";
          if (p === "hidden" || (!isOpen && chosen() === "palette")) setChosen(null);
        }}
      />
    );
  }, root);
  void bridge.log("info", `surface ready (${catalog.tag})`);
}

void main();
