// Settings state: one snapshot from Rust, edited optimistically and confirmed
// (or rolled back) by the reply. Every window hears `astra://settings-changed`.

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, on, settingsBridge, type SettingsDomain, type SettingsSnapshot } from "../shared/bridge";
import { Catalog } from "../shared/i18n";

export interface SettingsStore {
  snap: Accessor<SettingsSnapshot | null>;
  catalog: Accessor<Catalog>;
  error: Accessor<string | null>;
  update<D extends SettingsDomain>(domain: D, patch: Partial<SettingsSnapshot[D]>): Promise<void>;
  setAutostart(on: boolean): Promise<void>;
  refresh(): Promise<void>;
}

export function createSettingsStore(initial: SettingsSnapshot | null, fallbackTag: string): SettingsStore {
  const [snap, setSnap] = createSignal<SettingsSnapshot | null>(initial);
  const [catalog, setCatalog] = createSignal(new Catalog(initial?.language.tag ?? fallbackTag));
  const [error, setError] = createSignal<string | null>(null);

  const apply = (s: SettingsSnapshot) => {
    setSnap(s);
    if (s.language.tag !== catalog().tag) setCatalog(new Catalog(s.language.tag));
  };

  const refresh = async () => {
    const s = await settingsBridge.get();
    if (s) apply(s);
  };

  void on<SettingsSnapshot | null>("astra://settings-changed", (s) => (s ? apply(s) : void refresh()));

  return {
    snap,
    catalog,
    error,
    refresh,
    async update(domain, patch) {
      const before = snap();
      if (!before) return;
      const value = { ...before[domain], ...patch };
      setSnap({ ...before, [domain]: value });
      if (!IS_TAURI) return;
      const r = await settingsBridge.set(domain, value);
      if (r.ok) {
        setError(null);
        apply(r.value);
      } else {
        setSnap(before);
        setError(r.error);
      }
    },
    async setAutostart(enabled) {
      const before = snap();
      if (!before) return;
      setSnap({ ...before, autostart: enabled });
      if (!IS_TAURI) return;
      const r = await settingsBridge.autostart(enabled);
      if (!r.ok) {
        setSnap(before);
        setError(r.error);
      }
    },
  };
}

/** For the browser preview (`npm run dev` → /settings.html). */
export function demoSnapshot(): SettingsSnapshot {
  return {
    version: "0.1.0",
    ai: { model: "claude-opus-5-5", webSearch: true },
    aiKeyPresent: false,
    integrations: { enabled: ["github", "vercel"], announce: true },
    integrationKeys: { stripe: false, github: true, vercel: false, resend: false, notion: false, calcom: false, n8n: false },
    n8nUrlPresent: false,
    shortcuts: { palette: "Ctrl+Alt+Space", media: null },
    shortcutStatus: { palette: { requested: "Ctrl+Alt+Space", active: "Alt+Shift+Space" }, media: { requested: null, active: null } },
    models: [
      { tag: "claude-opus-5-5", name: "Claude Opus 5.5" },
      { tag: "claude-sonnet-5-5", name: "Claude Sonnet 5.5" },
      { tag: "claude-haiku-4-5-20251001", name: "Claude Haiku 4.5" },
    ],
    general: {
      language: { mode: "auto" },
      displayMode: "bubble",
      hideInFullscreen: true,
      doNotDisturb: false,
      announceAgentFinished: true,
      showMedia: true,
      clipboardHistory: true,
      gameMode: true,
    },
    appearance: { theme: "system" },
    motion: { preset: "full", followSystem: true },
    developer: { outline: false, verbose: false },
    language: { tag: navigator.language.startsWith("es") ? "es-ES" : "en-US", source: "system", detected: navigator.language },
    languages: [
      { tag: "en-US", name: "English" },
      { tag: "es-ES", name: "Español" },
    ],
    systemReducedMotion: false,
    autostart: false,
    paths: { data: "C:\\Users\\you\\AppData\\Local\\ASTRA", logs: "C:\\Users\\you\\AppData\\Local\\ASTRA\\logs" },
  };
}
