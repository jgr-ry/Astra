// ASTRA Settings window entry.
import { createEffect } from "solid-js";
import { render } from "solid-js/web";
import { behaveLikeAnApp } from "../shared/appwindow";
import { bridge, IS_TAURI, settingsBridge } from "../shared/bridge";
import { Settings } from "./Settings";
import { createSettingsStore, demoSnapshot } from "./store";
import { applyWindowLook, paintPreviewWallpaper } from "../shared/look";
import "./settings.css";

window.addEventListener("error", (e) => void bridge.log("error", `settings: ${e.message} @ ${e.filename}:${e.lineno}`));
behaveLikeAnApp();
// Browser preview (`?glass`, `?wallpaper=`): a wallpaper behind the page.
paintPreviewWallpaper();

async function main() {
  const snap = IS_TAURI ? await settingsBridge.get() : demoSnapshot();
  const root = document.getElementById("root");
  if (!root) return;
  render(() => {
    const store = createSettingsStore(snap, navigator.language);
    // The window follows the chosen theme; "system" follows Windows live.
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const theme = () => {
      const pref = store.snap()?.appearance.theme ?? "system";
      return pref === "system" ? (media.matches ? "dark" : "light") : pref;
    };
    media.addEventListener("change", () => (document.documentElement.dataset.theme = theme()));
    createEffect(() => {
      document.documentElement.dataset.theme = theme();
      // Mica is Windows' own material; elsewhere the window paints its own background.
      document.documentElement.dataset.os = store.snap()?.platform?.os ?? "windows";
      // Windows 10 (no Mica) and Linux: an opaque page.
      document.documentElement.dataset.mica = String(store.snap()?.platform?.mica ?? true);
      // Text size, contrast, opaque surfaces and the accent (Accessibility, Appearance).
      applyWindowLook(store.snap());
      document.documentElement.lang = store.catalog().tag;
      document.title = store.catalog().t("settings.title");
    });
    return <Settings store={store} />;
  }, root);
}

void main();
