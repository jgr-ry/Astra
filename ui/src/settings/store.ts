// Settings state: one snapshot from Rust, edited optimistically and confirmed
// (or rolled back) by the reply. Every window hears `astra://settings-changed`.

import { DEFAULT_NOTCH } from "../panel/notch";
import { DEFAULT_PAGES } from "../panel/router";
import { createSignal, type Accessor } from "solid-js";
import { DEFAULT_HOME, DEFAULT_ICLOUD, DEFAULT_IPHONE, DEFAULT_PHONE_PUSH, DEFAULT_LIVE, DEFAULT_PERSONALITY, IS_TAURI, NOT_IN_ASTRA, on, settingsBridge, type AppearanceConfig, type SettingsDomain, type SettingsSnapshot } from "../shared/bridge";
import { Catalog } from "../shared/i18n";
import { PREVIEW_WALLPAPER_INFO, previewWallpaper } from "../shared/look";

export interface SettingsStore {
  snap: Accessor<SettingsSnapshot | null>;
  catalog: Accessor<Catalog>;
  /** The last error, already in the user's language. */
  error: Accessor<string | null>;
  clearError(): void;
  /** An error code from Rust in the user's words (never the raw code). */
  describe(code: string): string;
  update<D extends SettingsDomain>(domain: D, patch: Partial<SettingsSnapshot[D]>): Promise<void>;
  setAutostart(on: boolean): Promise<void>;
  refresh(): Promise<void>;
}

export function createSettingsStore(initial: SettingsSnapshot | null, fallbackTag: string): SettingsStore {
  const [snap, setSnap] = createSignal<SettingsSnapshot | null>(initial);
  // One catalogue, switched in place: every text redraws in the new language.
  const cat = new Catalog(initial?.language.tag ?? fallbackTag, initial?.regionLocale || undefined);
  const catalog = () => cat;
  const [errorCode, setError] = createSignal<string | null>(null);
  // Rust answers with short codes (`settings.errors.<code>`); anything else is
  // shown as a generic failure, never raw.
  const describe = (code: string) => {
    const key = `settings.errors.${code}`;
    return cat.has(key) ? cat.t(key) : cat.t("settings.errors.generic");
  };
  const error = () => {
    const code = errorCode();
    if (!code || code === NOT_IN_ASTRA) return null;
    return describe(code);
  };

  const apply = (s: SettingsSnapshot) => {
    setSnap(s);
    cat.setTag(s.language.tag, s.regionLocale || undefined);
    document.documentElement.lang = cat.tag;
  };

  const refresh = async () => {
    const s = await settingsBridge.get();
    if (s) apply(s);
  };

  void on<SettingsSnapshot | null>("astra://settings-changed", (s) => (s ? apply(s) : void refresh()));
  let generation = 0;

  return {
    snap,
    catalog,
    error,
    describe,
    clearError: () => setError(null),
    refresh,
    async update(domain, patch) {
      const before = snap();
      if (!before) return;
      const value = { ...before[domain], ...patch };
      setSnap({ ...before, [domain]: value });
      if (!IS_TAURI) return;
      // Two quick changes (one switch, then another): the first reply carries
      // Rust's state without the second and would flip it back for a moment.
      // Only the newest request's reply is applied; it has everything.
      const mine = ++generation;
      const r = await settingsBridge.set(domain, value);
      if (mine !== generation) return;
      if (r.ok) {
        setError(null);
        apply(r.value);
      } else {
        // Back to what Rust has now, not to the copy from before: something
        // else (an automation, the drop) may have changed it meanwhile.
        setError(r.error);
        await refresh();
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
    ai: {
      model: "claude-opus-5-5",
      webSearch: true,
      active: "anthropic",
      fallback: true,
      keepChatMinutes: 30,
      actions: { enabled: true, policies: { openApp: "always" } },
      providers: [
        { id: "anthropic", enabled: true, model: "", url: "" },
        { id: "openai", enabled: true, model: "gpt-5", url: "" },
        { id: "gemini", enabled: false, model: "", url: "" },
        { id: "openrouter", enabled: false, model: "", url: "" },
        { id: "ollama", enabled: true, model: "llama3.2", url: "http://localhost:11434" },
        { id: "lmstudio", enabled: false, model: "", url: "http://localhost:1234" },
      ],
    },
    aiKeyPresent: false,
    aiKeys: { anthropic: false, openai: true, gemini: false, openrouter: false },
    integrations: { enabled: ["github", "vercel"], announce: true, live: { ...DEFAULT_LIVE, ci: true, follow: ["jgr-ry/Astra"], accounts: { github: "jgr-ry" } },
      // `?home` (Settings preview): a Home Assistant set up, with tiles and alerts chosen.
      home: new URLSearchParams(location.search).has("home")
        ? { url: "http://homeassistant.local:8123", entities: ["light.salon", "light.cocina", "switch.enchufe_tele", "climate.termostato", "camera.puerta"], alerts: ["binary_sensor.puerta_entrada", "event.timbre"] }
        : { ...DEFAULT_HOME },
    },
    integrationKeys: { stripe: false, github: true, vercel: false, resend: false, notion: false, calcom: false, n8n: false },
    n8nUrlPresent: false,
    shortcuts: { palette: "Ctrl+Alt+Space", media: null, note: null, screen: "Ctrl+Alt+Shift+S" },
    shortcutStatus: {
      palette: { requested: "Ctrl+Alt+Space", active: "Alt+Shift+Space" },
      media: { requested: null, active: null },
      note: { requested: null, active: null },
    },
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
      gameMode: true,
      sounds: true,
      soundVolume: 40,
      mutedSounds: [],
      customSounds: { timerDone: "timerDone-1765000000.mp3" },
      customSoundsOn: true,
      tapOpens: "media",
      // `?icloud` (Settings preview): the iCloud calendar connected.
      today: {
        place: null,
        fahrenheit: false,
        calendars: [],
        remindMinutes: 10,
        countdowns: [],
        icloud: new URLSearchParams(location.search).has("icloud")
          ? {
              on: true,
              account: "jose@icloud.com",
              home: "https://p42-caldav.icloud.com/1234567890/calendars/",
              calendars: [
                { url: "https://p42-caldav.icloud.com/1234567890/calendars/home/", name: "Casa", color: "#34aadc", on: true },
                { url: "https://p42-caldav.icloud.com/1234567890/calendars/work/", name: "Trabajo", color: "#ff2968", on: true },
                { url: "https://p42-caldav.icloud.com/1234567890/calendars/family/", name: "Familia", color: "#63da38", on: false },
              ],
            }
          : { ...DEFAULT_ICLOUD },
      },
      phoneName: "",
      remoteHttps: new URLSearchParams(location.search).has("shortcut") || new URLSearchParams(location.search).has("push"),
      lockAway: true,
      lockPhone: "D0D2B0123456",
      wakeBack: true,
      welcomeBack: true,
      welcomeMinMinutes: 5,
      welcomeOnlyAway: true,
      welcomeName: "",
      airpodsEar: true,
      airpodsEarWhen: "oneOut",
      airpodsPill: true,
      airpodsNoise: true,
      airpodsSwitch: true,
      airpodsSwitchBack: true,
      airpodsSwitchMinutes: 5,
      airpodsLoud: true,
      airpodsLoudLower: false,
      airpodsLeft: true,
      autoCloseSecs: 5,
      notchScreen: "primary",
      notchMonitors: [],
      batterySaver: "auto",
      followWindowsQuiet: true,
      pages: DEFAULT_PAGES,
      notchItems: DEFAULT_NOTCH,
      notchMax: 2,
      notchRecentFirst: true,
      quick: { sound: true, bluetooth: true, screenshot: true, copied: true, replaceWindowsOsd: false, lockKeys: true, dnd: true, outputDevice: true, network: true, vpn: true },
      dropGap: 3,
      grabDepth: 14,
      checkUpdates: true,
      shotAfter: "actions",
      callControls: true,
      recordMic: true,
      recordMicId: "",
      iphonePhotos: new URLSearchParams(location.search).has("icloud"),
      iphonePhotosFolder: "",
      iphonePhotosAlert: false,
      contactPhotos: new URLSearchParams(location.search).has("contacts"),
      appleMusicFavorite: new URLSearchParams(location.search).has("applemusic"),
      watchingYoutube: false,
      // `?dev` (Settings preview): both on, to see the group whole.
      dev: new URLSearchParams(location.search).has("dev") ? { servers: true, builds: true, buildMinSecs: 5 } : { servers: false, builds: false, buildMinSecs: 5 },
      // `?shortcut` (Settings preview): the iPhone's own switches on, to see the page whole.
      iphone: new URLSearchParams(location.search).has("shortcut") ? { ...DEFAULT_IPHONE, focus: true, openOnPc: true, battery: true, sendToPc: true, siri: true, clipboard: true, reminders: true, notes: true } : { ...DEFAULT_IPHONE },
      // `?push` (Settings preview): the PC's alerts to the iPhone on, to see the group whole.
      phonePush: new URLSearchParams(location.search).has("push") ? { ...DEFAULT_PHONE_PUSH, on: true, find: true } : { ...DEFAULT_PHONE_PUSH },
      remoteLive: new URLSearchParams(location.search).has("push"),
    },
    features: {
      media: true,
      lyrics: false,
      agents: true,
      chat: true,
      integrations: true,
      clipboard: true,
      palette: true,
      system: true,
      automations: true,
      // `?notifications`: on, with access (to preview the page whole).
      notifications: new URLSearchParams(location.search).has("notifications"),
      screenshots: true,
      downloads: true,
      phone: false,
      dictation: true,
      inUse: true,
      selection: true,
      away: true,
      steam: true,
      morning: true,
      record: true,
      airpods: true,
      // `?shortcut` (Settings preview): on, to see the iPhone page whole.
      shortcuts: new URLSearchParams(location.search).has("shortcut"),
      printer: true,
      // Off until asked for; on in the preview, to see Your PC whole.
      screenTime: true,
      // `?home` (Settings preview): on and connected, to see the Casa page whole.
      smartHome: new URLSearchParams(location.search).has("home"),
      wakeWord: new URLSearchParams(location.search).has("voice"),
      screenLook: true,
      remote: new URLSearchParams(location.search).has("shortcut") || new URLSearchParams(location.search).has("push"),
      presentation: true,
      output: true,
      // `?watching` (Settings preview): on, to see its group whole.
      watching: new URLSearchParams(location.search).has("watching"),
    },
    notifications: { hideWindowsBanners: false, muted: [], keepWindowsBanner: [], arrival: "one", otp: true, otpClear: true, iphoneApps: false },
    // `?mode=game` shows a mode on.
    personality: { ...DEFAULT_PERSONALITY, mode: (new URLSearchParams(location.search).get("mode") as SettingsSnapshot["personality"]["mode"] | null) ?? "normal" },
    regionLocale: navigator.language,
    device: {
      kind: new URLSearchParams(location.search).has("desktop") ? "desktop" : "portable",
      power: { battery: 64, onBattery: true, charging: false, saver: false },
      saving: false,
    },
    // `?wayland` shows Settings as Linux on Wayland sees it.
    platform: new URLSearchParams(location.search).has("wayland")
      ? { os: "linux", drop: false, notifications: false, hotkeys: false, clipboard: false, fullscreen: false, terminal: false, capture: null, mica: false, record: false }
      : { os: "windows", drop: true, notifications: true, hotkeys: true, clipboard: true, fullscreen: true, terminal: true, capture: "exclude", mirrors: true, record: true, acrylic: true },
    screens: [
      { key: "DELL", name: "DELL U2720Q", primary: true, width: 2560, height: 1440 },
      { key: "LG", name: null, primary: false, width: 1920, height: 1080 },
    ],
    readOnly: [],
    actions: ["openApp", "openSettings", "openLink", "searchFiles", "openFile", "readFile", "media", "volume", "doNotDisturb", "screenshot", "clipboard"],
    // `?updates` shows the page with a release server set up.
    updates: { current: "0.1.0", configured: new URLSearchParams(location.search).has("updates"), host: "github.com", supported: true },
    // `?glass` shows the glass on; `?accent=wallpaper` the wallpaper's colour
    // (the preview's wallpaper, `?wallpaper=vivid|light|dark`).
    appearance: {
      theme: "system",
      dropTone: "dark",
      accent: (new URLSearchParams(location.search).get("accent") as AppearanceConfig["accent"] | null) ?? "windows",
      glass: new URLSearchParams(location.search).has("glass"),
    },
    wallpaper: (() => {
      const w = previewWallpaper();
      return w ? PREVIEW_WALLPAPER_INFO[w] : null;
    })(),
    motion: { preset: "full", followSystem: true },
    accessibility: { textSize: "system", increaseContrast: false, followSystemContrast: true, reduceTransparency: false, followSystemTransparency: true },
    developer: { outline: false, verbose: false },
    language: { tag: navigator.language.startsWith("es") ? "es-ES" : "en-US", source: "system", detected: navigator.language },
    recommendedLanguage: "es-ES",
    languages: [
      { tag: "en-US", name: "English" },
      { tag: "es-ES", name: "Español" },
      { tag: "ca-ES", name: "Català" },
    ],
    systemReducedMotion: false,
    systemLook: { textScale: 1, highContrast: false, transparency: true, accent: "#0078d4", lightTheme: false },
    autostart: false,
    paths: { data: "C:\\Users\\you\\AppData\\Local\\ASTRA", logs: "C:\\Users\\you\\AppData\\Local\\ASTRA\\logs" },
  };
}
