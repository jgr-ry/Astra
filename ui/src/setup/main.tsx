// The first-run setup window (ADR 0016): the same store and controls as
// Settings, a few screens, and then it is gone.
import { createEffect } from "solid-js";
import { render } from "solid-js/web";
import { behaveLikeAnApp } from "../shared/appwindow";
import { bridge, IS_TAURI, settingsBridge } from "../shared/bridge";
import { createSettingsStore, demoSnapshot } from "../settings/store";
import { applyWindowLook } from "../shared/look";
import { Setup } from "./Setup";
import { ControlWords } from "../settings/controls";
import "../settings/settings.css";
import "./setup.css";

window.addEventListener("error", (e) => void bridge.log("error", `setup: ${e.message} @ ${e.filename}:${e.lineno}`));
behaveLikeAnApp();

async function main() {
  const snap = IS_TAURI ? await settingsBridge.get() : demoSnapshot();
  const root = document.getElementById("root");
  if (!root) return;
  render(() => {
    const store = createSettingsStore(snap, navigator.language);
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const theme = () => {
      const pref = store.snap()?.appearance.theme ?? "system";
      return pref === "system" ? (media.matches ? "dark" : "light") : pref;
    };
    media.addEventListener("change", () => (document.documentElement.dataset.theme = theme()));
    createEffect(() => {
      document.documentElement.dataset.theme = theme();
      document.documentElement.dataset.os = store.snap()?.platform?.os ?? "windows";
      // Windows 10 (no Mica) and Linux: an opaque page.
      document.documentElement.dataset.mica = String(store.snap()?.platform?.mica ?? true);
      // Text size, contrast, opaque surfaces and the accent (Accessibility, Appearance).
      applyWindowLook(store.snap());
      document.documentElement.lang = store.catalog().tag;
      document.title = store.catalog().t("setup.title");
    });
    // The ⓘ beside a feature says its name in the user's language.
    const words = { moreInfo: (name: string) => store.catalog().t("settings.moreInfoAbout", { name }) };
    return (
      <ControlWords.Provider value={words}>
        <Setup store={store} />
      </ControlWords.Provider>
    );
  }, root);
}

void main();
