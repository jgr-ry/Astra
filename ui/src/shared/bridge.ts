// Typed bridge to the Rust side. In a plain browser (`npm run dev`) every call is
// a no-op, so the bodies can be iterated on without building the app.
//
// Types mirror crates/astra-app/src/{commands,surface,media,agents}.rs. They are written by
// hand for M1; generating them from Rust (ts-rs) is tracked in docs/dev/M1.md.

import type { PageSetting } from "../panel/router";
import type { NotchItemSetting } from "../panel/notch";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** The surface window: the full width of a monitor, hanging from its top edge. */
export interface Placement {
  /** The monitor in window-logical pixels. */
  bounds: Rect;
  scale: number;
  windowWidth: number;
  windowHeight: number;
  /** This placement's number: sent back with every shape drawn for it. */
  seq: number;
}

export interface ResolvedLanguage {
  tag: string;
  source: "manual" | "system" | "fallback";
  detected: string | null;
}

export type ThemePref = "system" | "dark" | "light";
export type MotionPreset = "full" | "balanced" | "minimal" | "reduced";
/** The drop's own colour: black, white, or white with the light theme. */
export type DropTone = "dark" | "light" | "system";
/** Where the accent colour comes from: Windows' own, ASTRA's blue, or the wallpaper's. */
export type AccentSource = "windows" | "astra" | "wallpaper";
export type TextSize = "system" | "normal" | "large" | "larger" | "largest";

export interface AppearanceConfig {
  theme: ThemePref;
  dropTone: DropTone;
  accent: AccentSource;
  /** «Liquid Glass»: the island, the drop, the panel and Settings as tinted glass (off: solid). */
  glass: boolean;
}

/** The wallpaper's colour and brightness (crates/astra-app/src/wallpaper.rs), while wanted. */
export interface WallpaperInfo {
  /** `#rrggbb`; null for a wallpaper without colour. */
  accent: string | null;
  /** 0 (black) – 1 (white): the top fifth, behind the island. */
  topLuminance: number;
}

/** Settings › Accessibility (crates/astra-core/src/config/domains.rs). */
export interface AccessibilityConfig {
  textSize: TextSize;
  increaseContrast: boolean;
  followSystemContrast: boolean;
  reduceTransparency: boolean;
  followSystemTransparency: boolean;
}

/** What Windows says about how things should look (astra-platform/src/look.rs). */
export interface SystemLook {
  /** 1.0 = 100 %. */
  textScale: number;
  highContrast: boolean;
  transparency: boolean;
  /** `#rrggbb`, when the system has one. */
  accent: string | null;
  /** Apps use the light theme. */
  lightTheme: boolean;
}

/** The scale each text size means (`system`: Windows' own, within bounds). */
export function textScale(size: TextSize, system: number): number {
  switch (size) {
    case "system":
      return Math.min(1.5, Math.max(1.0, Number.isFinite(system) ? system : 1));
    case "normal":
      return 1;
    case "large":
      return 1.15;
    case "larger":
      return 1.3;
    case "largest":
      return 1.5;
  }
}

/** What applies now: stronger contrast and opaque surfaces, from the own switches and Windows'. */
export function effectiveLook(a: AccessibilityConfig, look: SystemLook): { contrast: boolean; opaque: boolean; scale: number } {
  return {
    contrast: a.increaseContrast || (a.followSystemContrast && look.highContrast),
    opaque: a.reduceTransparency || (a.followSystemTransparency && !look.transparency),
    scale: textScale(a.textSize, look.textScale),
  };
}
export type DisplayMode = "bubble" | "notch" | "island";
/** Rests in one place on its screen (the notch, the island) rather than following the pointer (the drop). */
export const isFixedMode = (m: DisplayMode): boolean => m !== "bubble";

export interface BootInfo {
  version: string;
  /** Reduced motion as it applies now (ASTRA's preset or Windows' switch). */
  reducedMotion: boolean;
  /** Developer Mode: outline the window and show the body's state. */
  outline: boolean;
  placement: Placement | null;
  /** The same snapshot Settings receives. */
  settings: SettingsSnapshot;
  /** Notes from start-up (a settings file that had to be reset). */
  notices: { id: string; title: string; text: string }[];
  /** This page's number: every shape report carries it (an old page's reports are ignored). */
  page: number;
}

export interface CursorEvent {
  x: number;
  y: number;
  far: boolean;
}

/** A press on the drop (tap) or a request to open by itself (reveal), at `x`. */
export interface AtX {
  x: number;
}

/** The system's current media session (crates/astra-core/src/media.rs). */
export interface MediaInfo {
  appId: string;
  app: string;
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  canToggle: boolean;
  canNext: boolean;
  canPrevious: boolean;
  /** The player lets ASTRA move to another point of the track. */
  canSeek: boolean;
  positionMs: number | null;
  durationMs: number | null;
  /** When the player reported `positionMs` (Unix ms). */
  updatedAtMs: number | null;
  /** Changes when the cover art does; 0 = none. */
  artworkId: number;
}

export interface MediaPayload {
  info: MediaInfo | null;
  /** `data:` URL, only when the art changed (or in a snapshot). */
  artwork: string | null;
}

export type MediaAction = "toggle" | "next" | "previous";

/** One line of the song and when it is sung (ms from the start of the track). */
export interface LyricLine {
  t: number;
  text: string;
}

/** The words of the track playing (crates/astra-core/src/lyrics.rs). */
export interface Lyrics {
  /** Timed lines, or plain ones (every `t` 0, in order). */
  synced: boolean;
  lines: LyricLine[];
}

export interface LyricsPayload {
  /** The track these belong to; empty when there is none. */
  key: string;
  lyrics: Lyrics | null;
  /** Still being looked up (tries again after a failure included). */
  pending: boolean;
  /** The lookup failed (no network, LRCLIB busy) and is resting: not "no lyrics". */
  failed?: boolean;
  /** Grows with every payload Rust sends: the newest wins. */
  seq?: number;
}

/** Agent sessions (crates/astra-core/src/agents.rs). */
export type AgentState = "idle" | "thinking" | "working" | "approval" | "question" | "finished" | "error" | "rateLimited";
export type StepKind = "prompt" | "tool" | "failure" | "subagentStart" | "subagentStop" | "note";

/** What a step changed in a file (crates/astra-core/src/diff.rs). */
export interface FileChange {
  path: string;
  file: string;
  added: number;
  removed: number;
  /** A whole file written (what was there before is not known). */
  written: boolean;
  /** The file was deleted. */
  deleted?: boolean;
  lines: { kind: "add" | "del" | "context" | "gap"; text: string }[];
  truncated: boolean;
}

export interface AgentStep {
  kind: StepKind;
  tool: string | null;
  detail: string;
  change?: FileChange;
}

export interface AgentSession {
  id: string;
  agent: string;
  project: string;
  cwd: string;
  state: AgentState;
  steps: AgentStep[];
  stepCount: number;
  startedAtMs: number;
  updatedAtMs: number;
  /** What this turn has changed so far. */
  edits: { files: number; added: number; removed: number };
}

export interface AgentApproval {
  requestId: string;
  sessionId: string;
  /** "claude", "codex"… */
  agent: string;
  project: string;
  tool: string;
  /** What exactly would be allowed: the command, the file, the URL… */
  target: string;
  /** Too long to be forwarded in full: answer it in the terminal. */
  truncated: boolean;
  /** "Allow always" can be offered (Claude Code, one whole Bash line): the
   *  exact command goes to the project's `.claude/settings.local.json`. */
  always?: boolean;
  /** What the agent says it is for ("Reinstalar dependencias"), when it says. */
  purpose?: string;
  receivedAtMs: number;
}

/** Claude's multiple-choice questions (AskUserQuestion), answered from the drop. */
export interface AgentQuestion {
  requestId: string;
  sessionId: string;
  agent: string;
  project: string;
  questions: {
    question: string;
    header: string;
    options: { label: string; description: string }[];
    multiSelect: boolean;
  }[];
  receivedAtMs: number;
}

export interface AgentsPayload {
  sessions: AgentSession[];
  approval: AgentApproval | null;
  question: AgentQuestion | null;
  focus: string | null;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
  if (!IS_TAURI) return null;
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    console.error(`[astra] ${cmd} failed`, err);
    return null;
  }
}

/** The number Rust gave this page at boot, and how many shapes it has reported. */
let page = 0;
let shapeSeq = 0;

export const bridge = {
  boot: () =>
    call<BootInfo>("surface_boot").then((info) => {
      if (info) page = info.page;
      return info;
    }),
  /** The drawn outline (Rust decides click-through from it). Numbered, so a
   * report that arrives late never replaces a newer one; repeated every few
   * seconds unchanged as a sign of life (a silent page is reloaded). */
  setShape: (x: number, y: number, width: number, height: number, placement: number) =>
    call<void>("surface_set_shape", { x, y, width, height, page, seq: ++shapeSeq, placement }),
  /** The closed drop takes sideways swipes (the music on show), or not. */
  surfaceSwipeable: (on: boolean) => call<void>("surface_swipeable", { on }),
  setExpanded: (expanded: boolean) => call<void>("bubble_set_expanded", { expanded, page }),
  log: (level: "error" | "warn" | "info" | "debug", message: string) => call<void>("ui_log", { level, message }),
  mediaSnapshot: () => call<MediaPayload>("media_snapshot"),
  mediaCommand: (action: MediaAction) => call<void>("media_command", { action }),
  mediaSeek: (positionMs: number) => call<void>("media_seek", { positionMs }),
  lyricsSnapshot: () => call<LyricsPayload>("lyrics_snapshot"),
  /** Opens the page where credit for that AI's API is bought. */
  aiBillingOpen: (provider: AiProviderId) => call<void>("ai_billing_open", { provider }),
  agentsSnapshot: () => call<AgentsPayload>("agents_snapshot"),
  agentAck: (requestId: string) => call<void>("agent_ack", { requestId }),
  agentDecide: (requestId: string, decision: "allow" | "deny" | "always") => call<void>("agent_decide", { requestId, decision }),
  /** Hand the request back to the terminal without answering it. */
  agentDecline: (requestId: string) => call<void>("agent_decline", { requestId }),
  /** For each question: the chosen option numbers, or the user's own words. */
  agentAnswer: (requestId: string, picks: number[][], other: (string | null)[]) =>
    call<boolean>("agent_answer", { requestId, picks, other }),
  agentFocusTerminal: (sessionId: string) => call<boolean>("agent_focus_terminal", { sessionId }),
  agentOpenEditor: (sessionId: string) => call<boolean>("agent_open_editor", { sessionId }),
  agentEditorAvailable: () => call<boolean>("agent_editor_available"),
  /** Why Windows wants quiet now, if it does. */
  quiet: () => call<"doNotDisturb" | "quietTime" | "presenting" | null>("system_quiet"),
  /** ASTRA's sounds keep quiet now (Do not disturb, Windows' quiet, a game full screen). */
  soundsQuiet: () => call<boolean>("sounds_quiet"),
};

export type BatterySaver = "auto" | "onBattery" | "off";
export type NotchScreen = "primary" | "cursor" | "chosen";
/** What a click on the closed drop or notch opens. */
export type TapOpens = "media" | "first";

/** Quick alerts (M-6): a moment in the closed notch or island, each switched off on its own. */
export interface QuickAlerts {
  /** The volume or its mute, and the microphone muted or unmuted. */
  sound: boolean;
  /** A Bluetooth audio device connected or disconnected. */
  bluetooth: boolean;
  /** A new screenshot flies to Files (instead of the panel opening on it). */
  screenshot: boolean;
  /** "Copied" (with the clipboard history on; never what). */
  copied: boolean;
  /** Windows: ASTRA's volume alert instead of Windows' pop-up (the three
   *  volume keys are taken; crates/astra-platform volume_keys.rs). Off unless chosen. */
  replaceWindowsOsd: boolean;
  /** Caps Lock or Num Lock switched on or off. */
  lockKeys: boolean;
  /** Do not disturb came on or went off (ASTRA's, or Windows' when followed). */
  dnd: boolean;
  /** The sound moved to another output ("Now playing through: AirPods"). */
  outputDevice: boolean;
  /** The internet went (for a few seconds) or came back. */
  network: boolean;
  /** A VPN came up or went down. */
  vpn: boolean;
  // The rest of the island's alerts, each also behind its own feature: both must be on.
  iphoneFocus: boolean;
  iphoneBattery: boolean;
  siri: boolean;
  iphoneClipboard: boolean;
  iphoneNote: boolean;
  airpods: boolean;
  airpodsRoute: boolean;
  airpodsLoud: boolean;
  airpodsLeft: boolean;
  welcome: boolean;
  watching: boolean;
  devServer: boolean;
  devServerDown: boolean;
  build: boolean;
  /** A mode switched (shown by the page). */
  mode: boolean;
  /** An achievement earned (shown by the page). */
  achievement: boolean;
}

export const DEFAULT_QUICK: QuickAlerts = {
  sound: true,
  bluetooth: true,
  screenshot: true,
  copied: true,
  replaceWindowsOsd: false,
  lockKeys: true,
  dnd: true,
  outputDevice: true,
  network: true,
  vpn: true,
  iphoneFocus: true,
  iphoneBattery: true,
  siri: true,
  iphoneClipboard: true,
  iphoneNote: true,
  airpods: true,
  airpodsRoute: true,
  airpodsLoud: true,
  airpodsLeft: true,
  welcome: true,
  watching: true,
  devServer: true,
  devServerDown: true,
  build: true,
  mode: true,
  achievement: true,
};

/** Settings' «Probar»: the island shows one alert's sample (state/hud.ts `sampleHud`). */
export const quickBridge = {
  try: (sample: string) => attempt<void>("quick_try", { sample }),
};

/** One quick alert as Rust sends it (`astra://hud`, crates/astra-app quick.rs). */
export type HudEvent =
  | { kind: "volume"; volume: number; muted: boolean }
  | { kind: "mic"; muted: boolean }
  | { kind: "bluetooth"; name: string; connected: boolean }
  | { kind: "output"; name: string }
  | { kind: "lockKey"; key: "caps" | "num"; on: boolean }
  | { kind: "doNotDisturb"; on: boolean }
  | { kind: "screenshot"; path: string }
  | { kind: "copied" }
  | { kind: "offline" }
  | { kind: "online"; wifi: string | null }
  | { kind: "vpn"; on: boolean; name: string | null }
  | { kind: "iphoneFocus"; focus: string; on: boolean; did: FocusDid }
  | { kind: "iphoneBattery"; percent: number; charging: boolean; low: boolean }
  | { kind: "siri"; action: SiriActionId; value: number | null }
  | { kind: "iphoneClipboard"; image: boolean }
  | { kind: "iphoneNote"; pending: number }
  | ({ kind: "airpods" } & AirPodsSeen)
  /** «Sonido en tus AirPods»: the sound moved to `name` (a tap undoes it), or back to `name`. */
  | { kind: "airpodsRoute"; name: string; back: boolean; undo: boolean }
  /** «Aviso de volumen alto»: the week's estimated dose past the limit, and the volume it was lowered to. */
  | { kind: "airpodsLoud"; percent: number; lowered: number | null }
  /** «Olvidaste los AirPods»: back at the PC, the AirPods were heard next to it. */
  | { kind: "airpodsLeft"; model: string }
  | ({ kind: "welcome" } & WelcomeCard)
  /** «Te quedaste en T2E5 · 31:20»: the same show started again, the player behind. */
  | { kind: "watching"; show: string; season: number | null; episode: number | null; positionMs: number }
  /** «Tu web está en localhost:5173»: a local development server just came up. */
  | { kind: "devServer"; name: string; port: number; project: string | null }
  /** A development server stopped by itself, with an error code. */
  | { kind: "devServerDown"; name: string; port: number; code: number }
  /** A build or test run ended: «✓ Listo en 1:12», «✗ 3 errores». */
  | { kind: "build"; label: string; state: DevBuildState; elapsedMs: number; errors: number; warnings: number };

/** «Hola de nuevo» (crates/astra-app/src/welcome.rs, crates/astra-core/src/welcome.rs). */
export interface WelcomeCard {
  /** The first name (null: just «Hola de nuevo»). */
  name: string | null;
  /** Locked from, to (Unix ms). */
  since: number;
  until: number;
  summary: WelcomeSummary;
  /** Nothing new: «todo tranquilo». */
  quiet: boolean;
}

export interface WelcomeSummary {
  /** Notifications, the missed calls apart. */
  notifications: number;
  /** The first three apps they came from. */
  apps: string[];
  missedCalls: number;
  agentsWaiting: number;
  agentsFinished: number;
  downloads: number;
}

export interface GeneralConfig {
  language: { mode: "auto" } | { mode: "manual"; tag: string };
  displayMode: DisplayMode;
  hideInFullscreen: boolean;
  doNotDisturb: boolean;
  announceAgentFinished: boolean;
  gameMode: boolean;
  sounds: boolean;
  /** 0–100. */
  soundVolume: number;
  /** An open panel with the pointer away closes after this many seconds. */
  autoCloseSecs: number;
  notchScreen: NotchScreen;
  /** The screens the notch is on ("chosen"), by screen key; none: the main one. */
  notchMonitors: string[];
  batterySaver: BatterySaver;
  /** Windows' Do not disturb / Focus also quiets ASTRA. */
  followWindowsQuiet: boolean;
  /** The panel's pages in the user's order, each shown or hidden. */
  pages: PageSetting[];
  /** What the closed notch may show, most important first. */
  notchItems: NotchItemSetting[];
  /** How many things the island shows at once (1–3): the first in the pill,
   *  the others in bubbles beside it. */
  notchMax: number;
  /** The most recently started thing in the middle (Settings › Top). */
  notchRecentFirst?: boolean;
  /** Quick alerts in the closed notch or island (M-6), each on its own switch. */
  quick?: QuickAlerts;
  /** Space between the top of the screen and the drop, in px (drop mode). */
  dropGap: number;
  /** How far below the top edge a click opens the closed drop, in px (drop mode). */
  grabDepth: number;
  /** Look for a newer ASTRA a little after start (with a release server). */
  checkUpdates: boolean;
  /** And install it by itself, when the PC is quiet (crates/astra-app/src/updates.rs). */
  autoUpdate?: boolean;
  /** What makes no sound (`agentNeeds`, `chatReply`…). */
  mutedSounds: SoundEvent[];
  /** What a click on the closed drop or notch opens. */
  tapOpens: TapOpens;
  /** The Today page's city and calendars. */
  today: TodayConfig;
  /** This PC's name for phones (LocalSend); empty: the PC's own name. */
  phoneName: string;
  /** The island on the phone over HTTPS (an authority the phone trusts once). */
  remoteHttps?: boolean;
  /** «Bloquear al alejarte»: ASTRA locks the PC when `lockPhone` goes out of range. */
  lockAway?: boolean;
  /** The paired iPhone it follows (its Bluetooth address, `AppleStatus.phones[].id`); empty: none. */
  lockPhone?: string;
  /** «Encender la pantalla al volver»: after ASTRA's lock, the screen comes on as the iPhone is back (never unlocks). */
  wakeBack?: boolean;
  /** «Hola de nuevo»: a greeting in the island right after unlocking. */
  welcomeBack?: boolean;
  /** At least this many minutes locked for the greeting (1–240). */
  welcomeMinMinutes?: number;
  /** «Solo si se bloqueó al alejarte». */
  welcomeOnlyAway?: boolean;
  /** The name it greets; empty: the Windows account's first name. */
  welcomeName?: string;
  /** AirPods ear detection: out of an ear pauses, back in plays on (what ASTRA paused). */
  airpodsEar?: boolean;
  /** When taking them out pauses: one bud out (as the iPhone) or both. */
  airpodsEarWhen?: "oneOut" | "bothOut";
  /** «AirPods conectados»: a pill in the island with the batteries when they connect. */
  airpodsPill?: boolean;
  /** The AirPods' listening mode from the Sound page and the palette (experimental; Linux). */
  airpodsNoise?: boolean;
  /** «Cambiar solos al PC»: put in, the sound moves to the AirPods connected here. */
  airpodsSwitch?: boolean;
  /** Both out for `airpodsSwitchMinutes`, back to the previous output. */
  airpodsSwitchBack?: boolean;
  /** 1, 2, 5, 10 or 15. */
  airpodsSwitchMinutes?: number;
  /** «Aviso de volumen alto»: the week's estimated dose against the WHO's limit (Windows). */
  airpodsLoud?: boolean;
  /** Warned, the volume goes down to a safe level by itself. */
  airpodsLoudLower?: boolean;
  /** «Olvidaste los AirPods»: the PC locked and the AirPods still heard next to it (Windows). */
  airpodsLeft?: boolean;
  /** What a new screenshot does: its thumbnail with actions, or only into Files. */
  shotAfter?: ShotAfter;
  /** The user's own sounds: event → the file kept in ASTRA's `sounds` folder. */
  customSounds?: Partial<Record<SoundEvent, string>>;
  /** Play the user's own sounds (off: ASTRA's, the files kept). */
  customSoundsOn?: boolean;
  /** «Oye ASTRA»'s options (its switch is `features.wakeWord`). */
  voice?: VoiceSettings;
  /** The call page's buttons: mute the app's microphone, hang up (Teams, Zoom), open the app. */
  callControls?: boolean;
  /** Screen recordings take the microphone too (mixed with the PC's sound). */
  recordMic?: boolean;
  /** Which microphone (Windows' endpoint id); empty: the default one. */
  recordMicId?: string;
  /** «Fotos del iPhone»: new photos in iCloud for Windows' folder appear in Files. Off by default. */
  iphonePhotos?: boolean;
  /** The folder watched; empty: found by itself. */
  iphonePhotosFolder?: string;
  /** A new one also opens the drop on it («Nueva foto del iPhone»). Off by default. */
  iphonePhotosAlert?: boolean;
  /** iPhone → PC through Shortcuts (Settings › iPhone), each off until switched on. */
  iphone?: IphoneSettings;
  /** «Avisos del PC en el iPhone» and «Buscar mi iPhone»: Web Push to the island on the phone. */
  phonePush?: PhonePush;
  /** «Actividad en directo» on the island on the phone. Off by default. */
  remoteLive?: boolean;
  /** «Fotos de los contactos»: the iCloud contacts kept on the PC (names, numbers, small photos) for calls and messages. Off by default. */
  contactPhotos?: boolean;
  /** «Favorito en Apple Music»: a ♥ in Music that presses Apple Music's own Favorite button. Off by default. */
  appleMusicFavorite?: boolean;
  /** «Te quedaste en…» also keeps YouTube videos. Off by default. */
  watchingYoutube?: boolean;
  /** «Programación» (Settings › Agentes de código): servers and builds on the island. */
  dev?: DevSettings;
  /** The Files page (Settings › Archivos). */
  files?: FilesSettings;
}

/** The Files page (crates/astra-core/src/config/domains.rs `FilesSettings`). */
export interface FilesSettings {
  /** «Bandeja»: files dropped on the island are kept at hand. */
  tray: boolean;
  /** Dragged out to another app, they leave the tray. */
  trayEmpties: boolean;
  /** A finished download opens the island on it. */
  openOnDownload: boolean;
  /** More folders whose files are listed as recent. */
  folders: string[];
}
export const DEFAULT_FILES: FilesSettings = { tray: true, trayEmpties: false, openOnDownload: true, folders: [] };

/** «Tus servidores» and «Compilaciones y tests» (crates/astra-core/src/config/domains.rs `DevSettings`). */
export interface DevSettings {
  servers: boolean;
  builds: boolean;
  /** Builds seen starting show once they have run this long (s): 3, 5, 10, 20 or 30. */
  buildMinSecs: number;
}
export const DEFAULT_DEV: DevSettings = { servers: false, builds: false, buildMinSecs: 5 };
export const DEV_MIN_SECS = [3, 5, 10, 20, 30] as const;

/** What the PC tells the iPhone by Web Push (crates/astra-core/src/config/domains.rs `PhonePush`). */
export interface PhonePush {
  on: boolean;
  agent: boolean;
  timer: boolean;
  download: boolean;
  call: boolean;
  battery: boolean;
  /** «Buscar mi iPhone» in the palette, on its own switch. */
  find: boolean;
}
export const DEFAULT_PHONE_PUSH: PhonePush = { on: false, agent: true, timer: true, download: true, call: true, battery: true, find: false };

/** How readily ASTRA takes what it hears for its name. */
export type VoiceSensitivity = "low" | "normal" | "high";
export interface VoiceSettings {
  sensitivity: VoiceSensitivity;
  /** Answers to spoken questions are read aloud. */
  speak: boolean;
  /** The system voice's id; empty: one in ASTRA's language. */
  ttsVoice: string;
  pauseOnBatterySaver: boolean;
  pauseInFullscreen: boolean;
  /** What is not an offline command goes to the AI (with the chat on). */
  askAi: boolean;
}
export const DEFAULT_VOICE: VoiceSettings = { sensitivity: "normal", speak: true, ttsVoice: "", pauseOnBatterySaver: true, pauseInFullscreen: true, askAi: true };

/** What a new screenshot does (Settings › Top). */
export type ShotAfter = "actions" | "files";

/** A city from Open-Meteo's geocoding. */
export interface Place {
  name: string;
  admin: string | null;
  country: string | null;
  latitude: number;
  longitude: number;
}

export interface CalendarEntry {
  /** 1–3: which secret holds its link. */
  slot: number;
  name: string;
}

export interface TodayConfig {
  place: Place | null;
  fahrenheit: boolean;
  calendars: CalendarEntry[];
  /** A notice this many minutes before each event (0: none). */
  remindMinutes: number;
  /** Days left until something (at most 8). */
  countdowns: Countdown[];
  /** The iCloud calendar (Settings › iPhone); its password is a secret, never here. */
  icloud?: IcloudCalendars;
}

/** One iCloud calendar (crates/astra-core/src/config/domains.rs). */
export interface IcloudCalendar {
  url: string;
  name: string;
  /** `#rrggbb`, or empty. */
  color: string;
  /** Shown on Today. */
  on: boolean;
}

export interface IcloudCalendars {
  /** Its events on Today. */
  on: boolean;
  /** The Apple ID it is connected as; empty: not connected. */
  account: string;
  /** The calendar home on iCloud. */
  home: string;
  calendars: IcloudCalendar[];
}
export const DEFAULT_ICLOUD: IcloudCalendars = { on: false, account: "", home: "", calendars: [] };

/** Something to count the days to. */
export interface Countdown {
  name: string;
  /** "YYYY-MM-DD", local. */
  date: string;
  /** Every year on that day (a birthday). */
  yearly: boolean;
}

/** What can make a sound, each muted on its own (crates/astra-core/src/config/domains.rs). */
export type SoundEvent =
  | "agentNeeds"
  | "agentFinished"
  | "agentError"
  | "notification"
  | "notice"
  | "integration"
  | "chatReply"
  | "chatAsk"
  | "chatAction"
  | "chatFiles"
  | "timerDone"
  | "fileArrived"
  | "eventSoon"
  | "reminder"
  | "phoneOffer";

/** What ASTRA does at all; off = fully off (crates/astra-core/src/config/domains.rs). */
export interface FeaturesConfig {
  media: boolean;
  /** The words of the song that plays (LRCLIB); needs Media. */
  lyrics: boolean;
  agents: boolean;
  chat: boolean;
  integrations: boolean;
  clipboard: boolean;
  palette: boolean;
  system: boolean;
  automations: boolean;
  notifications: boolean;
  /** New screenshots in the drop. */
  screenshots: boolean;
  /** Finished downloads in the drop. */
  downloads: boolean;
  /** Files to and from the phone (LocalSend). */
  phone: boolean;
  /** The microphone in the chat and the palette (speech to text on the PC). */
  dictation: boolean;
  /** The dot in the notch and the island while an app uses the camera or the microphone. */
  inUse: boolean;
  /** The palette's shortcut reads the text selected in the app in front, to
   *  act on it with the AI (needs the chat and the palette). */
  selection: boolean;
  /** Back after ten minutes or more: what arrived meanwhile. */
  away: boolean;
  /** The first time back each morning: the day ahead. */
  morning: boolean;
  /** Steam: downloads, games ready to play, time played. */
  steam: boolean;
  /** "Record the screen" (Windows): to an MP4 in Videos\\ASTRA, only while asked. */
  record: boolean;
  /** AirPods and Beats: a card with each bud's and the case's battery when the case opens. */
  airpods: boolean;
  /** iPhone Shortcuts → the island (a listener on the home network). Off until asked for. */
  shortcuts: boolean;
  /** Printing on the island: the document and its pages, "Impreso", a printer that needs a hand. */
  printer: boolean;
  /** Screen time in Settings › Your PC (kept on this PC only). Off until asked for. */
  screenTime: boolean;
  /** The smart home (Home Assistant): Settings › Casa. Off until asked for. */
  smartHome: boolean;
  /** «Oye ASTRA»: the microphone open, heard only on the PC. Off until asked for. */
  wakeWord: boolean;
  /** «¿Qué hay en pantalla?»: the screen into the chat, only when asked. */
  screenLook: boolean;
  /** The island on the phone (a page on the home network). Off until asked for. */
  remote: boolean;
  /** Presentation mode (Windows): presenting or sharing the screen hides ASTRA
   *  and turns Do not disturb on until it ends. */
  presentation: boolean;
  /** "Salida de sonido": switch speakers, headphones, AirPods from the Sound page and the palette. */
  output: boolean;
  /** «Te quedaste en…»: where each series and film was left (needs Media; kept on this PC only). Off until asked for. */
  watching: boolean;
}
export type FeatureId = keyof FeaturesConfig;

/** What the drop does when a notification arrives. */
export type Arrival = "one" | "list" | "closed";

// ── Personality (crates/astra-core/src/personality.rs, astra-app/src/personality.rs) ─

/** The one-touch modes: "normal" is the user's own settings, untouched. */
export type AstraMode = "normal" | "work" | "game" | "night";

/** One thing a mode changes, always the same way. */
export type ModeKnob = "doNotDisturb" | "hideInFullscreen" | "gameMode" | "mute" | "softSounds" | "announceAgents" | "noLyrics" | "notificationsOpen" | "darkTheme";

export type MascotSize = "small" | "normal";

export interface PersonalityConfig {
  /** A little creature lives in the closed notch or island. */
  mascot: boolean;
  mascotSize: MascotSize;
  /** It sleeps at night unless woken. */
  mascotNight: boolean;
  /** Modes offered in the palette, the tray and Home. */
  modes: boolean;
  work: ModeKnob[];
  game: ModeKnob[];
  night: ModeKnob[];
  /** The mode on now (only Rust changes it). */
  mode: AstraMode;
  /** What it changed, to put back (only Rust changes it). */
  saved?: Record<string, unknown>;
  /** Achievements counted (locally) and celebrated in the island. */
  achievements: boolean;
}

/** One achievement, earned (`at`) or still to earn (`count` of `goal`). */
export interface AchievementView {
  id: string;
  at: number | null;
  count: number;
  goal: number;
}

/** What can be counted from the drop (astra-core personality::ACHIEVEMENTS). */
export type AchievementCounter = "chat" | "agent" | "palette" | "notice" | "code" | "timer" | "note" | "screenshot" | "lyrics" | "dnd";

/** As Rust starts: for snapshots that lack it (the browser preview). */
export const DEFAULT_PERSONALITY: PersonalityConfig = {
  mascot: true,
  mascotSize: "normal",
  mascotNight: true,
  modes: true,
  work: ["announceAgents", "noLyrics", "notificationsOpen"],
  game: ["doNotDisturb", "hideInFullscreen", "gameMode", "mute"],
  night: ["doNotDisturb", "softSounds", "darkTheme"],
  mode: "normal",
  achievements: true,
};

export const personalityBridge = {
  /** Switches to a mode ("normal" puts everything back). */
  apply: (mode: AstraMode) => attempt<void>("mode_apply", { mode }),
  /** One more of something worth counting. */
  bump: (counter: AchievementCounter) => call<void>("achievement_bump", { counter }),
  /** Every achievement, earned or not. */
  achievements: () => call<AchievementView[]>("achievements_get"),
};


export interface NotificationsConfig {
  hideWindowsBanners: boolean;
  muted: string[];
  /** Apps that keep Windows' own banner with `hideWindowsBanners` on. */
  keepWindowsBanner?: string[];
  arrival: Arrival;
  /** A one-time code in a notification shows big with a Copy button. */
  otp?: boolean;
  /** A copied code leaves the clipboard two minutes later (Windows). */
  otpClear?: boolean;
  /** «Resumir» with the AI (only on a click). */
  aiSummary?: boolean;
  /** The summary comes by itself in «Mientras no estabas» (off by default). */
  summaryOnBack?: boolean;
  /** Parcels read from shops' and couriers' notifications. */
  parcels?: boolean;
  /** Phone Link's notifications from an iPhone show as the iPhone app they
   *  come from (Settings › iPhone; off by default). */
  iphoneApps?: boolean;
}

export interface PowerState {
  battery: number | null;
  onBattery: boolean;
  charging: boolean;
  saver: boolean;
}

/** What this system lets ASTRA do (crates/astra-app/src/settings.rs, `PlatformInfo`). */
export interface PlatformInfo {
  os: "windows" | "linux";
  /** The drop can follow the pointer (Windows, X11). Otherwise: notch only. */
  drop: boolean;
  notifications: boolean;
  hotkeys: boolean;
  clipboard: boolean;
  /** ASTRA can tell a full-screen app is in front. */
  fullscreen: boolean;
  /** A session's terminal can be brought to the front. */
  terminal: boolean;
  /**
   * The chat can look at the screen; "exclude": the system leaves the drop
   * out of the picture, "hide": the page hides itself for the moment.
   */
  capture: "exclude" | "hide" | null;
  /** Windows 11's Mica behind Settings and the setup (Windows 10, Linux: an opaque page). */
  mica?: boolean;
  /** Acrylic behind Settings with the glass (Windows 11 22H2): a real blur of what is behind. */
  acrylic?: boolean;
  /** Each app's volume and the microphone (the Sound page). */
  sound?: boolean;
  /** The resting notch can be drawn on other screens too (Windows). */
  mirrors?: boolean;
  /** The screen can be recorded (Windows 10 1903+). */
  record?: boolean;
}

/** A screen connected now (crates/astra-app/src/surface.rs `Screen`). */
export interface Screen {
  key: string;
  name: string | null;
  primary: boolean;
  width: number;
  height: number;
}

export interface DeviceStatus {
  kind: "portable" | "desktop";
  power: PowerState;
  /** ASTRA is saving battery right now. */
  saving: boolean;
}

/** The AIs the chat can use (crates/astra-core/src/ai_providers.rs). */
export type AiProviderId = "anthropic" | "openai" | "gemini" | "openrouter" | "ollama" | "lmstudio";

export interface AiProviderSetting {
  id: AiProviderId;
  enabled: boolean;
  /** The model to ask (Claude's is `AiConfig.model`). */
  model: string;
  /** Local servers: where they listen. */
  url: string;
}

export interface AiConfig {
  /** Claude's model. */
  model: string;
  webSearch: boolean;
  /** Asked first. */
  active: AiProviderId;
  /** In fallback order. */
  providers: AiProviderSetting[];
  /** Out of tokens or credit: the next one answers. */
  fallback: boolean;
  /** Minutes without use after which the chat is forgotten; 0: until ended. */
  keepChatMinutes: number;
  /** What the AI may do on the computer (ADR 0014). */
  actions: ActionsConfig;
}

/** The chat's actions (crates/astra-core/src/actions.rs). */
export type ActionKind =
  | "openApp"
  | "openSettings"
  | "openLink"
  | "searchFiles"
  | "openFile"
  | "readFile"
  | "media"
  | "volume"
  | "doNotDisturb"
  | "screenshot"
  | "clipboard"
  | "remind";
export type ActionPolicy = "ask" | "always" | "never";

export interface ActionsConfig {
  enabled: boolean;
  /** A kind not listed asks. */
  policies: Partial<Record<ActionKind, ActionPolicy>>;
}

export type FileKind = "any" | "document" | "image" | "video" | "audio" | "folder";

export interface FoundFile {
  name: string;
  path: string;
  dir: boolean;
  size: number;
  /** Unix seconds. */
  modified: number;
  kind: FileKind;
}

/** An action on its card (crates/astra-core/src/actions.rs, `ActionView`). */
export interface ActionView {
  id: string;
  kind: ActionKind;
  status: "ask" | "running" | "done" | "failed" | "denied";
  label: string;
  detail?: string;
  /** "reveal": show a file in its folder (rather than open it). */
  variant?: string;
  error?: string;
  /** The app's icon (`data:` URL). */
  icon?: string;
  found?: FoundFile[];
  /** Where in the reply's text it happened (UTF-16 units). */
  at: number;
  /** The AI that gets what it shares (a search's names, a file, the screen). */
  provider?: AiProviderId;
}

export type ProviderId = "stripe" | "github" | "vercel" | "resend" | "notion" | "calcom" | "n8n";

export interface IntegrationCard {
  data: Record<string, unknown> | null;
  error: string | null;
  updatedAtMs: number;
}

export interface Happening {
  success: boolean;
  label: string;
  detail: string | null;
}

export interface IntegrationsPayload {
  cards: Partial<Record<ProviderId, IntegrationCard>>;
  /** [provider, what happened] — once. */
  happening: [ProviderId, Happening] | null;
}

/** The four live integrations (crates/astra-app/src/live.rs). */
export type LiveProviderId = "github" | "vercel" | "stripe" | "calcom";

/** "Integraciones en vivo" (Settings › Integraciones). */
export interface LiveConfig {
  ci: boolean;
  deploy: boolean;
  stripe: boolean;
  cal: boolean;
  /** "owner/repo" (every workflow) or "owner/repo:Workflow". */
  follow: string[];
  clientIds: Partial<Record<LiveProviderId, string>>;
  accounts: Partial<Record<LiveProviderId, string>>;
}

export const DEFAULT_LIVE: LiveConfig = { ci: false, deploy: false, stripe: false, cal: false, follow: [], clientIds: {}, accounts: {} };

export type LiveSource = "ci" | "deploy" | "money" | "booking";
export type LiveTone = "running" | "ok" | "fail" | "warn";

/** One thing on the island: going on (a run, a build) or news (a result, a payment). */
export interface LiveItem {
  id: string;
  source: LiveSource;
  /** running/success/failure/cancelled, building/ready/error/canceled,
   *  paid/failed/refund/dispute/subscribed/unsubscribed, booked/cancelled/rescheduled. */
  kind: string;
  tone: LiveTone;
  title: string;
  detail: string | null;
  atMs: number;
  news: boolean;
}

export interface LivePayload {
  ongoing: LiveItem[];
  news: LiveItem[];
}

export interface LiveStatus {
  provider: LiveProviderId;
  /** A key (or a signed-in token) is stored: connected. */
  signedIn: boolean;
  account: string | null;
  /** What may be shown of the stored key ("ghp_…a1b2"). */
  keyHint: string | null;
  /** A Stripe key of test mode. */
  testMode: boolean;
  flow: "device" | "browser";
  hasClientId: boolean;
  builtInClientId: boolean;
  needsSecret: boolean;
  hasSecret: boolean;
}

export interface SignInStart {
  flow: "device" | "browser";
  userCode: string | null;
  verificationUri: string | null;
  expiresInS: number | null;
}

/** How a sign-in ended (`astra://live-auth`). */
export interface LiveAuthEvent {
  provider: LiveProviderId;
  state: "done" | "failed";
  reason: string | null;
}

export interface SettingsSnapshot {
  version: string;
  ai: AiConfig;
  aiKeyPresent: boolean;
  /** Which cloud AIs have a key stored. */
  aiKeys: Record<string, boolean>;
  integrations: { enabled: ProviderId[]; announce: boolean; live: LiveConfig; home?: HomeConfig };
  shortcuts: { palette: string | null; media: string | null; note: string | null; screen?: string | null };
  /** What Windows registered: `active` null while `requested` is set means another app has it. */
  shortcutStatus: Record<"palette" | "media" | "note", { requested: string | null; active: string | null }> & { screen?: { requested: string | null; active: string | null } };
  integrationKeys: Record<ProviderId, boolean>;
  n8nUrlPresent: boolean;
  models: { tag: string; name: string }[];
  general: GeneralConfig;
  features: FeaturesConfig;
  notifications: NotificationsConfig;
  /** The mascot, the modes and the achievements (Settings › Personality). */
  personality: PersonalityConfig;
  appearance: AppearanceConfig;
  motion: { preset: MotionPreset; followSystem: boolean };
  accessibility: AccessibilityConfig;
  developer: { outline: boolean; verbose: boolean };
  language: ResolvedLanguage;
  /** What "Automatic" would pick from Windows' languages (the setup recommends it). */
  recommendedLanguage: string;
  languages: { tag: string; name: string }[];
  /** Windows' regional format ("es-ES"): the 12/24-hour clock comes from here. */
  regionLocale: string;
  systemReducedMotion: boolean;
  systemLook: SystemLook;
  /** The wallpaper's colour and brightness, while the glass or the «Wallpaper» accent wants them. */
  wallpaper?: WallpaperInfo | null;
  autostart: boolean;
  device: DeviceStatus;
  /** What this system lets ASTRA do (Linux is a beta). */
  platform: PlatformInfo;
  /** The screens connected now. */
  screens?: Screen[];
  /** This version, and whether (and from where) it updates itself. */
  updates?: UpdatesInfo;
  /** Settings files written by a newer ASTRA (read only). */
  readOnly: string[];
  paths: { data: string; logs: string };
  /** The chat's actions this computer can do. */
  actions?: ActionKind[];
}

export type SettingsDomain =
  | "general"
  | "appearance"
  | "motion"
  | "accessibility"
  | "developer"
  | "ai"
  | "integrations"
  | "shortcuts"
  | "features"
  | "notifications"
  | "personality";

/** What a file is, for the chat. */
export type AttachedKind = "image" | "pdf" | "text" | "screen" | "folder" | "other";

/** A file given to (or dragged over) the chat: dropped, picked, a capture. */
export interface Attached {
  path: string;
  name: string;
  kind?: AttachedKind;
  /** Bytes. */
  size?: number;
  /** Why it cannot go ("unsupported", "too-large"), known before sending. */
  problem?: string;
  /** A small picture of an image or a capture (`data:` URL). */
  preview?: string;
}

/** A file sent with a question, as the conversation shows it. */
export interface Chip {
  name: string;
  kind: AttachedKind;
  preview?: string;
}

/** One message on screen, as Rust keeps it (crates/astra-core/src/chat.rs). */
export interface ChatLine {
  role: "user" | "assistant";
  text: string;
  status: "streaming" | "searching" | "done" | "error";
  error?: string;
  provider?: AiProviderId;
  model?: string;
  switched?: { from: AiProviderId; reason: string }[];
  cut?: boolean;
  files?: string[];
  attached?: Chip[];
  /** A question about text selected in another app: the start of that text. */
  quote?: string;
  actions?: ActionView[];
  noActions?: boolean;
}

export type ChatEvent =
  | { kind: "provider"; turn: number; provider: AiProviderId; model: string }
  | { kind: "switched"; turn: number; from: AiProviderId; reason: string }
  | { kind: "delta"; turn: number; text: string }
  | { kind: "searching"; turn: number }
  | { kind: "done"; turn: number; cut?: boolean }
  | { kind: "error"; turn: number; message: string }
  | { kind: "cleared"; turn: number }
  | { kind: "action"; turn: number; action: ActionView }
  | { kind: "noActions"; turn: number };

/** Coding agents whose hooks ASTRA installs (crates/astra-core/src/agent_hooks.rs). */
export type AgentTool = "claude" | "codex" | "cursor";

export interface HookStatus {
  tool: AgentTool;
  installed: boolean;
  current: boolean;
  settingsPath: string;
  hookPath: string;
  hookReady: boolean;
  problem: string | null;
}

export interface HookPreview {
  tool: AgentTool;
  install: boolean;
  diff: string;
  changed: boolean;
  backup: string;
  settingsPath: string;
  fingerprint: string;
}

/** The error every `attempt` gives in a plain browser (no Rust behind it). */
export const NOT_IN_ASTRA = "not in ASTRA";

async function attempt<T>(cmd: string, args?: Record<string, unknown>): Promise<{ ok: true; value: T } | { ok: false; error: string }> {
  if (!IS_TAURI) return { ok: false, error: NOT_IN_ASTRA };
  try {
    return { ok: true, value: await invoke<T>(cmd, args) };
  } catch (err) {
    return { ok: false, error: String(err) };
  }
}

export const settingsBridge = {
  get: () => call<SettingsSnapshot>("settings_get"),
  set: (domain: SettingsDomain, value: unknown) => attempt<SettingsSnapshot>("settings_set", { domain, value }),
  autostart: (enabled: boolean) => attempt<boolean>("autostart_set", { enabled }),
  openFolder: (which: "logs" | "data" | "backups") => call<void>("open_folder", { which }),
  hooksStatus: (tool: AgentTool) => attempt<HookStatus>("agent_hooks_status", { tool }),
  hooksPreview: (tool: AgentTool, install: boolean) => attempt<HookPreview>("agent_hooks_preview", { tool, install }),
  hooksApply: (tool: AgentTool, install: boolean, fingerprint: string) =>
    attempt<string>("agent_hooks_apply", { tool, install, fingerprint }),
  open: (page?: string) => call<void>("open_settings", { page: page ?? null }),
  aiKeySet: (key: string) => attempt<boolean>("ai_key_set", { key }),
  aiProviderKeySet: (provider: AiProviderId, key: string) => attempt<boolean>("ai_provider_key_set", { provider, key }),
  /** The models a provider offers (asked live). */
  aiModels: (provider: AiProviderId) => attempt<string[]>("ai_models", { provider }),
  integrationKeySet: (provider: ProviderId | "n8n-url", value: string) => attempt<boolean>("integration_key_set", { provider, value }),
  // Connecting without copying keys around (crates/astra-app/src/connect.rs).
  // Keys never come back here: only a masked hint ("sk-ant-…a1b2").
  connectOpen: (accountId: AccountId) => attempt<void>("connect_open", { accountId }),
  connectClipboard: (accountId: AccountId) => attempt<string | null>("connect_clipboard", { accountId }),
  connectDetect: () => attempt<ConnectFound>("connect_detect"),
  connectImport: (accountId: AccountId, source: "clipboard" | "env" | "gh") => attempt<string>("connect_import", { accountId, source }),
  connectOpenrouter: () => attempt<string>("connect_openrouter"),
  connectCancel: () => attempt<void>("connect_cancel"),
};

/** Something that takes a key: a cloud AI or an integration. */
export type AccountId = Exclude<AiProviderId, "ollama" | "lmstudio"> | ProviderId;

/** What this computer already has (crates/astra-app/src/connect.rs `Found`). */
export interface ConnectFound {
  env: { account: AccountId; var: string; hint: string }[];
  /** The GitHub CLI is installed. */
  gh: boolean;
  /** The clipboard can be read here (Windows). */
  clipboard: boolean;
}

// ── Automations (crates/astra-core/src/automations.rs) ───────────────────────

export type Trigger =
  | { kind: "started" }
  | { kind: "at"; time: string; days: number[] }
  | { kind: "mediaStarted" }
  | { kind: "mediaStopped" }
  | { kind: "agentFinished" }
  | { kind: "agentNeedsYou" }
  | { kind: "fullscreenEntered" }
  | { kind: "fullscreenLeft" }
  | { kind: "batteryBelow"; percent: number }
  | { kind: "integration"; provider: string | null };

export type Condition =
  | { kind: "between"; from: string; to: string }
  | { kind: "days"; days: number[] }
  | { kind: "doNotDisturb"; on: boolean }
  | { kind: "fullscreen"; on: boolean }
  | { kind: "mediaPlaying"; on: boolean }
  | { kind: "charging"; on: boolean };

export type RuleAction =
  | { kind: "doNotDisturb"; on: boolean }
  | { kind: "media"; command: "toggle" | "next" | "previous" }
  | { kind: "show"; view: string }
  | { kind: "notify"; text: string }
  | { kind: "openUrl"; url: string };

export interface Rule {
  id: string;
  name: string;
  enabled: boolean;
  when: Trigger;
  if: Condition[];
  then: RuleAction[];
}

export interface AutomationsPayload {
  rules: Rule[];
  /** Rule id → when it last ran (ms), this session. */
  lastRuns: Record<string, number>;
}

export const automationsBridge = {
  get: () => call<AutomationsPayload>("automations_get"),
  set: (rules: Rule[]) => attempt<AutomationsPayload>("automations_set", { rules }),
  run: (id: string) => attempt<void>("automations_run", { id }),
};

// ── Backups (crates/astra-core/src/backup.rs) ────────────────────────────────

export interface BackupFile {
  name: string;
  modifiedMs: number;
  bytes: number;
}

export interface BackupSummary {
  appVersion: string;
  createdAtMs: number;
  /** Which settings it holds: "general", "ai"… */
  parts: string[];
}

/** crates/astra-app/src/updates.rs */
export interface UpdatesInfo {
  current: string;
  /** This copy can replace itself (Windows; an AppImage on Linux). */
  supported: boolean;
}

export interface UpdateAvailable {
  version: string;
  notes: string | null;
  /** RFC 3339. */
  date: string | null;
}

export type UpdateProgress = { kind: "downloading"; done: number; total: number | null } | { kind: "installing" };

export const updateBridge = {
  check: () => attempt<UpdateAvailable | null>("update_check"),
  /** On success ASTRA restarts (Windows: its installer takes over). */
  install: () => attempt<void>("update_install"),
};

export const backupBridge = {
  list: () => call<BackupFile[]>("backup_list"),
  create: () => attempt<BackupFile[]>("backup_create"),
  export: () => attempt<string | null>("backup_export"),
  /** A file from the list, or (no name) one picked in Windows' Open dialog. */
  inspect: (name?: string) => attempt<BackupSummary | null>("backup_inspect", { name: name ?? null }),
  restore: () => attempt<void>("backup_restore"),
  discard: () => call<void>("backup_discard"),
};

export interface ClipItem {
  id: number;
  text: string;
  copiedAtMs: number;
}

export interface SystemSample {
  cpu: number | null;
  memoryUsed: number;
  memoryTotal: number;
  battery: number | null;
  charging: boolean;
  diskFree: number;
  diskTotal: number;
}

export const systemBridge = {
  sample: () => call<SystemSample>("system_sample"),
  quit: () => call<void>("app_quit"),
};

/** A bus event as Developer Mode shows it (crates/astra-core/src/bus.rs). */
export interface BusEvent {
  id: number;
  ts: number;
  topic: string;
  source: { kind: string; id?: string };
  payload: unknown;
}

export const devBridge = {
  logs: () => call<string[]>("dev_logs"),
  events: () => call<BusEvent[]>("dev_events"),
};

export const clipboardBridge = {
  items: () => call<ClipItem[]>("clipboard_items"),
  copy: (id: number) => call<boolean>("clipboard_copy", { id }),
  clear: () => call<void>("clipboard_clear"),
};

export const liveBridge = {
  snapshot: () => call<LivePayload>("live_snapshot"),
  /** Opens what an island item points at (Rust has its URL). */
  open: (id: string) => call<void>("live_open", { id }),
  status: () => call<LiveStatus[]>("live_status"),
  signIn: (provider: LiveProviderId) => attempt<SignInStart>("live_sign_in", { provider }),
  signOut: (provider: LiveProviderId) => attempt<void>("live_sign_out", { provider }),
  cancel: () => call<void>("live_cancel"),
  /** Copies GitHub's code (Rust copies) and opens github.com/login/device. */
  deviceOpen: () => attempt<void>("live_device_open"),
  advancedSet: (provider: LiveProviderId, field: "clientId" | "secret", value: string) => attempt<void>("live_advanced_set", { provider, field, value }),
  /** "Conectar": opens the page where the key is made (`alternative`: GitHub's read-only one). */
  keyOpen: (provider: LiveProviderId, alternative = false) => attempt<void>("live_key_open", { provider, alternative }),
  /** Checks the key with the platform and stores it (`clipboard`: the copied one). */
  keyConnect: (provider: LiveProviderId, key: string, clipboard = false) =>
    attempt<{ account: string | null; hint: string }>("live_key_connect", { provider, key, clipboard }),
  repos: () => attempt<{ fullName: string; private: boolean }[]>("live_repos"),
  workflows: (repo: string) => attempt<string[]>("live_workflows", { repo }),
};

export const integrationsBridge = {
  snapshot: () => call<IntegrationsPayload>("integrations_snapshot"),
  openUrl: (url: string) => call<void>("open_url", { url }),
  /** Ask every switched-on service now. */
  refresh: () => call<void>("integrations_refresh"),
  /** The user's own n8n (its address is a stored secret, opened by Rust). */
  openN8n: () => call<void>("integration_open_n8n"),
};

// ── Windows notifications (crates/astra-app/src/notifications.rs) ────────────

export type NotificationAccess = "allowed" | "denied" | "unspecified" | "unavailable";

export interface WinNotification {
  id: number;
  appId: string;
  app: string;
  title: string;
  body: string;
  createdAtMs: number;
}

export interface NotificationsPayload {
  access: NotificationAccess;
  items: WinNotification[];
  /** App id → logo (`data:` URL); only new ones (all in a snapshot). An
   *  empty one takes the app's logo back. */
  icons: Record<string, string>;
  /** Ids that just arrived. */
  fresh: number[];
  /** Every app seen this session (id → name), muted ones too. */
  apps: Record<string, string>;
  /** The apps (ids) a notification can open (in the Start menu). */
  openable: string[];
  /** The notifications that are calls (id → what kind and who). */
  calls?: Record<string, CallNote>;
  /** A call that just started ringing: the drop opens big on it. */
  ring?: number | null;
  /** The notifications carrying a one-time code (id → the code). */
  otps?: Record<string, string>;
  /** The notifications telling of a parcel (id → carrier and status). */
  parcels?: Record<string, Parcel>;
  /** Phone Link's notifications from an iPhone app it names (id → the app
   *  and the text without its name), with that option on. */
  iphone?: Record<string, PhoneApp>;
  /** Who a call or an iPhone message is from, found in the iCloud contacts
   *  kept on the PC (id → name and photo), with «Fotos de los contactos» on. */
  faces?: Record<string, Face>;
}

/** A contact that a call or a message is from (crates/astra-core/src/contacts.rs). */
export interface Face {
  name: string;
  /** A square photo (`data:` URL), when the contact has one. */
  photo: string | null;
}

/** The iPhone app behind a Phone Link notification (crates/astra-core/src/phone_link.rs). */
export interface PhoneApp {
  /** ASTRA's id for it ("iphone:whatsapp"). */
  appId: string;
  /** One of the common apps ("messages", "whatsapp"…), else null. */
  key: string | null;
  /** Its name as read (the UI names a known one in its own language). */
  name: string;
  title: string;
  body: string;
}

/** Who brings a parcel (crates/astra-core/src/parcels.rs `Carrier`). */
export type Carrier = "amazon" | "correos" | "seur" | "mrw" | "gls" | "dhl" | "ups" | "inpost" | "aliexpress" | "shein" | "vinted" | "wallapop";
/** Where it is (`Status`). */
export type ParcelStatus = "shipped" | "arriving" | "out" | "pickup" | "delivered" | "failed";
export interface Parcel {
  carrier: Carrier;
  status: ParcelStatus;
}
/** A tracking number and the carriers it may be from. */
export interface Tracking {
  number: string;
  carriers: Carrier[];
}

/** A summary of the notifications being written (crates/astra-app/src/notif_ai.rs). */
export type DigestEvent =
  | { kind: "delta"; req: number; text: string }
  | { kind: "done"; req: number; provider: string; cut: boolean }
  | { kind: "error"; req: number; code: string };

/** A notification that tells of a call (crates/astra-core/src/calls.rs). */
export interface CallNote {
  /** Ringing now (else missed). */
  ringing: boolean;
  /** Who calls, as the notification says (else the app's name). */
  who: string;
  video: boolean;
  /** Arrived while ASTRA was watching (not already there at its start). */
  news: boolean;
}

export const notificationsBridge = {
  snapshot: () => call<NotificationsPayload>("notifications_snapshot"),
  requestAccess: () => call<NotificationAccess>("notifications_request_access"),
  openPrivacy: () => call<void>("notifications_open_privacy"),
  dismiss: (ids: number[]) => call<void>("notifications_dismiss", { ids }),
  /** Opens the app the notification came from, then takes it away. */
  open: (id: number) => attempt<void>("notifications_open", { id }),
  /** ASTRA stops showing this app's notifications (Settings brings it back). */
  mute: (appId: string) => attempt<void>("notifications_mute", { appId }),
  /** Copies the notification's one-time code (Rust finds it again and puts
   *  it on the clipboard out of every history); false when it has none. */
  copyCode: (id: number) => call<boolean>("notifications_copy_code", { id }),
  /** Sums up what the drop shows with the AI (`sinceMs`: only from then on;
   *  `auto`: without a click, back after being away). The text comes as
   *  `astra://digest` events for `req`; resolves how many went. */
  summarize: (req: number, sinceMs: number | null, auto: boolean) => attempt<number>("notifications_summarize", { req, sinceMs, auto }),
  summaryCancel: () => call<void>("notifications_summary_cancel"),
};

export const parcelsBridge = {
  /** What was typed, when it reads as a tracking number. */
  detect: (text: string) => call<Tracking | null>("parcels_detect", { text }),
  /** Opens the carrier's tracking page (and copies the number). */
  track: (carrier: Carrier, number: string) => attempt<void>("parcels_track", { carrier, number }),
};

// ── First-run setup (crates/astra-app/src/setup.rs) ────────────────────────────

/** What the setup window shows (ADR 0017): the notice first while it waits. */
export interface SetupState {
  /** Nothing has started: the notice must be accepted first. */
  consentNeeded: boolean;
  /** The setup was done before (someone who had ASTRA): only the notice. */
  done: boolean;
  /** The step to go on from after the restart that follows the notice. */
  resume: string | null;
}

export const setupBridge = {
  /** Settings › General › "Run again". */
  open: () => call<void>("setup_open"),
  /** Done (or skipped): the window goes and the drop says hello. */
  finish: (skipped: boolean) => call<void>("setup_finish", { skipped }),
  state: () => call<SetupState>("setup_state"),
  /** The notice accepted: ASTRA restarts and starts for real. */
  /** Accepts the notice; `null` when it was written down (ASTRA restarts), else why not. */
  consent: () => attempt<void>("setup_consent").then((r) => (r.ok ? null : r.error)),
};

/** Settings › About. */
export interface AboutInfo {
  version: string;
  /** The commit this build was made from ("" if unknown). */
  commit: string;
  /** When it was built (Unix seconds; 0 if unknown). */
  built: number;
  /** "Windows 11 (26200)", "Linux"… */
  system: string;
  /** ASTRA's licence, both languages. */
  license: string;
  /** Open-source components listed. */
  components: number;
}

export const aboutBridge = {
  info: () => call<AboutInfo>("about_info"),
  /** The open-source components and their licences. */
  openSource: () => call<string>("third_party_notices"),
  openUrl: (url: string) => call<void>("open_url", { url }),
};

// ── Timer (crates/astra-app/src/timer.rs) ──────────────────────────────────────

export interface TimerView {
  state: "idle" | "running" | "paused";
  /** Left now (ms). */
  left: number;
  total: number;
  /** When it ends while running (Unix ms). */
  endsAt: number | null;
}

export interface TimerEvent {
  view: TimerView;
  /** The countdown that just ended by itself (its whole length, ms). */
  ended: { total: number } | null;
}

export const timerBridge = {
  get: () => call<TimerView>("timer_get"),
  /** A countdown of `seconds`. */
  start: (seconds: number) => call<TimerView>("timer_start", { seconds }),
  pause: () => call<TimerView>("timer_pause"),
  resume: () => call<TimerView>("timer_resume"),
  stop: () => call<TimerView>("timer_stop"),
  add: (minutes: number) => call<TimerView>("timer_add", { minutes }),
};

/** The stopwatch beside the timer (crates/astra-core/src/timer.rs `Stopwatch`). */
export interface StopwatchView {
  state: "idle" | "running" | "paused";
  /** Counted until now (ms). */
  elapsed: number;
  /** While running: when it would have started had it never paused (Unix ms). */
  startedAt: number | null;
}

/** What a sum or a unit conversion typed in the palette comes to
 *  (crates/astra-core/src/calc.rs `Answer`). */
export interface CalcAnswer {
  value: number;
  /** The unit of a conversion's result ("mi", "°F"). */
  unit?: string;
}

export const calcBridge = {
  /** What `text` comes to, or null when it is no sum. */
  eval: (text: string) => call<CalcAnswer | null>("calc_eval", { text }),
  /** Rust copies its own reading of the same sum. */
  copy: (text: string, decimalComma: boolean) => call<boolean>("calc_copy", { text, decimalComma }),
};

/** An installed app the palette can start (crates/astra-core/src/actions.rs `App`). */
export interface PaletteApp {
  /** Its name in the Start menu (the applications menu on Linux). */
  name: string;
  /** What starts it: only an id from this list is ever started. */
  id: string;
}

/** What the palette can find without an AI, asked once per palette opened
 *  (crates/astra-app/src/palette.rs `PaletteIndex`). */
export interface PaletteIndex {
  apps: PaletteApp[];
  /** The Files page's files still there, newest first. */
  files: RecentFile[];
  /** Windows Settings pages that can be opened here (their words are
   *  `palette.windowsSettings.<id>`); none off Windows. */
  windowsSettings: string[];
}

export const paletteBridge = {
  index: () => call<PaletteIndex>("palette_index"),
  /** A listed app's icon (`data:` URL), when the system has one. */
  appIcon: (id: string) => call<string | null>("palette_app_icon", { id }),
  /** Starts a listed app. */
  launch: (id: string) => attempt<void>("palette_launch", { id }),
  /** Opens a page of Windows Settings from Rust's table, by its id. */
  windowsSettings: (id: string) => attempt<void>("palette_windows_settings", { id }),
};

export const stopwatchBridge = {
  get: () => call<StopwatchView>("stopwatch_get"),
  /** From zero, or on from where it was paused. */
  start: () => call<StopwatchView>("stopwatch_start"),
  pause: () => call<StopwatchView>("stopwatch_pause"),
  reset: () => call<StopwatchView>("stopwatch_reset"),
};

/** A browser download going on (crates/astra-core/src/recent.rs `Downloading`,
 *  `astra://downloading`; null when none is). */
export interface Downloading {
  /** The name it will have ("" until the browser names it). */
  name: string;
  /** Bytes so far (no total is known). */
  bytes: number;
  /** Bytes a second (0 at first). */
  speed: number;
  count: number;
  /** It just finished: a short check, then nothing. */
  done: boolean;
}

/** A Bluetooth device under 20 % (crates/astra-core/src/device_battery.rs). */
export interface LowDevice {
  name: string;
  percent: number;
}

export const steamBridge = {
  now: () => call<SteamNow | null>("steam_now"),
  /** Starts the game through Steam; false (or null) when it could not. */
  play: (appId: number) => call<boolean>("steam_play", { appId }),
  /** Opens Steam on its downloads. */
  downloads: () => call<void>("steam_downloads"),
  /** Minutes played per game over the last seven days (Settings). */
  week: () => call<[string, number][]>("steam_week"),
};

/** What prints (crates/astra-core/src/printer.rs). */
export type PrintProblem = "paperOut" | "paperJam" | "offline" | "doorOpen" | "noToner" | "needsYou" | "error" | "paused" | "tonerLow";
export type PrintNow =
  /** `total` 0: the driver does not say how many pages. */
  | { kind: "printing"; printer: string; document: string; printed: number; total: number }
  | { kind: "done"; printer: string; document: string; pages: number }
  | { kind: "problem"; printer: string; document: string; problem: PrintProblem };

export const printerBridge = {
  now: () => call<PrintNow | null>("printer_now"),
  /** Windows' queue window for that printer. */
  queue: (printer: string) => call<void>("printer_queue", { printer }),
};

/** Screen time (crates/astra-core/src/screen_time.rs). */
export interface ScreenTimeView {
  todayMinutes: number;
  weekMinutes: number;
  /** The range's top apps, most first. */
  apps: { name: string; minutes: number }[];
  /** This week's minutes, Monday to Sunday. */
  weekDays: number[];
  /** Today: 0 (Monday) to 6. */
  weekday: number;
  /** App name → icon (data URL). */
  icons: Record<string, string>;
}

/** Where a series or film plays (crates/astra-core/src/watching.rs `Service`). */
export type WatchService =
  | "netflix"
  | "primeVideo"
  | "disneyPlus"
  | "max"
  | "appleTv"
  | "crunchyroll"
  | "movistarPlus"
  | "filmin"
  | "skyShowtime"
  | "youTube"
  | "twitch"
  | "local";

/** One title of «Seguir viendo» (crates/astra-app/src/watching.rs `WatchingItem`). */
export interface WatchingItem {
  key: string;
  kind: "series" | "film" | "video" | "other";
  show: string;
  season: number | null;
  episode: number | null;
  episodeTitle: string | null;
  /** YouTube: the channel. */
  channel: string | null;
  service: WatchService;
  /** The player's short name («VLC», «Chrome»). */
  player: string;
  file: string | null;
  path: string | null;
  positionMs: number;
  durationMs: number;
  /** When it was last watched (Unix ms). */
  updatedMs: number;
  finished: boolean;
  /** The episode that probably comes next: [season, episode]. */
  next: [number | null, number] | null;
  /** «Seguir» opens something. */
  resumable: boolean;
}

export interface WatchingPayload {
  items: WatchingItem[];
  /** What is being watched now (its key). */
  current: string | null;
}

/** «Te quedaste en…» (crates/astra-app/src/watching.rs). */
export const watchingBridge = {
  list: () => call<WatchingPayload>("watching_list"),
  remove: (key: string) => attempt<void>("watching_remove", { key }),
  open: (key: string) => attempt<void>("watching_open", { key }),
  clear: () => attempt<void>("watching_clear"),
};

export const screenTimeBridge = {
  summary: (range: "today" | "week") => call<ScreenTimeView>("screen_time_summary", { range }),
  clear: () => attempt<void>("screen_time_clear"),
};

/** A custom sound's bytes (base64), for Web Audio. */
export interface CustomSound {
  file: string;
  mime: string;
  data: string;
}

export const customSoundBridge = {
  /** Windows' Open dialog; the file kept, null if cancelled; an error code
   *  (`soundTooLarge`, `soundTooLong`, `soundNotSound`, `disk`) otherwise. */
  pick: (event: SoundEvent) => attempt<string | null>("sound_custom_pick", { event }),
  reset: (event: SoundEvent) => call<void>("sound_custom_reset", { event }),
  read: (event: SoundEvent) => call<CustomSound | null>("sound_custom_read", { event }),
};

export const deviceBatteryBridge = {
  /** Lowest first (`astra://low-battery` when it changes). */
  low: () => call<LowDevice[]>("devices_low_battery"),
};

// ── Reminders (crates/astra-app/src/reminders.rs) ──────────────────────────────

export interface Reminder {
  id: number;
  text: string;
  /** When (Unix ms). */
  at: number;
}

/** Why a phrase made no reminder. */
export type ReminderError = "noTime" | "noText" | "past" | "full";

export const remindersBridge = {
  get: () => call<Reminder[]>("reminders_get"),
  /** A phrase with its time inside ("llamar a Ana a las 17:00"). */
  add: (phrase: string) => attempt<Reminder>("reminder_add", { phrase }),
  remove: (id: number) => call<Reminder[]>("reminder_remove", { id }),
};

// ── Quick note (crates/astra-app/src/note.rs) ──────────────────────────────────

export interface Note {
  text: string;
  /** Unix ms; 0 for an empty note. */
  updatedAtMs: number;
}

// ── Snipping (crates/astra-app/src/snip.rs) ────────────────────────────────────

/** A part of the screen, in the monitor's own pixels from its top-left. */
export interface SnipRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export const snipBridge = {
  /** Opens the layer to choose a part of the screen; the path of the capture
   *  saved with the screenshots, or null when the user let it go. */
  start: () => attempt<string | null>("snip_start"),
  /** The layer's answer. */
  done: (rect: SnipRect | null) => call<void>("snip_done", { rect }),
  info: () => call<{ language: string }>("snip_info"),
};

// ── Dictation (crates/astra-app/src/dictation.rs) ──────────────────────────────

/** The two speech models: Whisper tiny (151 MB) and base (290 MB). */
export type DictationModel = "fast" | "better";
export interface DictationStatus {
  /** The microphone can be offered (the feature is on and the system can record). */
  available: boolean;
  /** The model on the PC, ready. */
  model: DictationModel | null;
  download: { model: DictationModel; done: number; total: number } | null;
  phase: "idle" | "listening" | "transcribing";
}
export interface DictationResult {
  id: number;
  text: string;
  /** "nothing", "noMic", "denied", "noModel", "model", "system", "discarded". */
  error: string | null;
}

export const dictationBridge = {
  status: () => call<DictationStatus>("dictation_status"),
  /** Downloads a model (its id: "tiny" or "base"); progress comes as `astra://dictation`. */
  download: (model: "tiny" | "base") => attempt<void>("dictation_download", { model }),
  cancelDownload: () => call<void>("dictation_cancel_download"),
  delete: () => call<void>("dictation_delete"),
  /** Starts listening; the words come as `astra://dictation-result` with this id. */
  start: () => attempt<number>("dictation_start"),
  /** Finish now: what was said so far is written. */
  stop: () => call<void>("dictation_stop"),
  discard: () => call<void>("dictation_discard"),
};

// ── «Oye ASTRA» and «¿Qué hay en pantalla?» (crates/astra-app/src/voice.rs, chat.rs) ─

/** What the island is told (`astra://voice`). */
export type VoiceEvent =
  | { kind: "listening" }
  | { kind: "level"; level: number }
  | { kind: "thinking"; heard: string | null }
  | { kind: "done"; what: string; detail: string | null }
  /** Several apps fit: shown to tap (`paletteBridge.launch`). */
  | { kind: "choose"; apps: PaletteApp[] }
  /** For the island to do: the palette (`detail`: its words), one of its
   *  pages, ASTRA's settings, a snip, recording (crates/astra-app/src/voice.rs). */
  | { kind: "show"; target: string; detail: string | null }
  | { kind: "ask"; question: string }
  | { kind: "screen"; question: string }
  | { kind: "error"; code: string; detail: string | null }
  | { kind: "speaking"; on: boolean };

/** `astra://voice-status`. */
export interface VoiceStatus {
  listening: boolean;
  /** "noModel", "dictationOff", "noMic", "denied", "model", "paused". */
  reason: string | null;
  speaking: boolean;
  canSpeak: boolean;
}
export interface SystemVoice {
  id: string;
  name: string;
  language: string;
}
/** Which question suits what is in front. */
export type ScreenContext = "error" | "code" | "general";
export interface ScreenLook {
  file: Attached;
  context: ScreenContext;
}

export const voiceBridge = {
  status: () => call<VoiceStatus>("voice_status"),
  /** Reads an answer aloud (only one asked by voice; Rust checks the setting). */
  speak: (text: string) => call<boolean>("voice_speak", { text }),
  stopSpeaking: () => call<void>("voice_stop_speaking"),
  /** The island closed: the phrase may be heard again. */
  done: () => call<void>("voice_done"),
  cancel: () => call<void>("voice_cancel"),
  /** Settings' "Probar": listen for a command now. */
  listenNow: () => call<boolean>("voice_listen_now"),
  voices: () => call<SystemVoice[]>("voice_voices"),
  /** A sample sentence in the chosen voice. */
  tryVoice: () => call<boolean>("voice_try"),
  /** The screen under the pointer for the chat, with what is in front. */
  screenLook: () => attempt<ScreenLook>("screen_look"),
};

// ── Camera and microphone in use (crates/astra-app/src/in_use.rs) ──────────────

export interface UsedBy {
  name: string;
  exe: string | null;
  package: string | null;
  /** When it started using the device (Unix ms), from Windows' record; null
   *  where nothing says (Linux): the drop counts from when it first saw it. */
  sinceMs?: number | null;
  /** ASTRA itself (its dictation): in the dot, never a call. */
  own?: boolean;
}
export interface InUse {
  camera: UsedBy[];
  microphone: UsedBy[];
}

export const inUseBridge = {
  snapshot: () => call<InUse>("in_use_snapshot"),
};

// ── The call going on: its buttons (crates/astra-app/src/call_controls.rs) ────

/** The call's program, as the camera and microphone record gives it. */
export interface CallTarget {
  exe: string | null;
  package: string | null;
  name: string;
}
export type CallApp = "teams" | "zoom" | "discord" | "whatsApp" | "skype" | "slack" | "telegram" | "signal" | "webex" | "browser" | "other";
/** The microphone for the call: muted or not, and what "Silenciar" mutes
 *  (the app alone, or the whole microphone when its capture is not found). */
export interface CallMute {
  muted: boolean;
  scope: "app" | "mic";
}
export interface CallInfo {
  app: CallApp;
  /** "Colgar" is offered (Teams: at once; Zoom: it asks to confirm); null: no button. */
  hangUp: "direct" | "confirm" | null;
  /** "Abrir" can bring the app forward. */
  canOpen: boolean;
  mute: CallMute;
  icon: string | null;
}
/** What "Colgar" did: the shortcut pressed, the app brought forward instead, or no window. */
export type HangUpOutcome = "sent" | "opened" | "notFound";

export const callBridge = {
  info: (target: CallTarget) => attempt<CallInfo>("call_info", { target }),
  mute: (target: CallTarget, muted: boolean) => attempt<CallMute>("call_mute", { target, muted }),
  hangUp: (target: CallTarget) => attempt<HangUpOutcome>("call_hang_up", { target }),
  focus: (target: CallTarget) => attempt<boolean>("call_focus", { target }),
};

/** Back after ten minutes or more without a key or the mouse
 *  (crates/astra-app/src/away.rs): when the user left off and came back. */
export interface BackEvent {
  since: number;
  until: number;
  /** The first time back this morning (from 5:00, once a day). */
  morning: boolean;
  /** «Hola de nuevo» greets in the island just now: the drop does not come out over it. */
  greeted?: boolean;
  /** «Olvidaste los AirPods»: the model of the AirPods heard next to the PC meanwhile. */
  airpodsLeft?: string | null;
}

export const awayBridge = {
  /** At the page's start: the morning's greeting, if this is the first start today. */
  boot: () => call<BackEvent | null>("away_boot"),
};

/** Text selected in the app in front when the palette's shortcut was pressed
 *  (crates/astra-app/src/selection.rs): only its start comes here. */
export interface SelectionInfo {
  id: number;
  preview: string;
  chars: number;
  /** Longer than ASTRA takes: only the start goes to the AI. */
  cut: boolean;
  /** An answer can be pasted back over it (Windows). */
  replace: boolean;
}

export const selectionBridge = {
  /** The chat's last answer about selection `id` (Rust's own copy of it), on
   *  the clipboard and pasted over the selection when its window can be
   *  brought back: "pasted" or "copied". */
  replace: (id: number) => attempt<"pasted" | "copied">("selection_replace", { id }),
  /** The user put it aside in the palette. */
  forget: (id: number) => call<void>("selection_forget", { id }),
};

export const noteBridge = {
  get: () => call<Note>("note_get"),
  set: (text: string) => attempt<Note>("note_set", { text }),
  /** The note as saved onto the clipboard. */
  copy: () => call<boolean>("note_copy"),
};

// ── Today page (crates/astra-app/src/today.rs) ─────────────────────────────────

export interface Weather {
  temperature: number;
  /** WMO weather code. */
  code: number;
  isDay: boolean;
  high: number;
  low: number;
  tomorrow: { code: number; high: number; low: number } | null;
  /** Unix ms, today at the place (the sky goes golden around them). */
  sunrise?: number | null;
  sunset?: number | null;
  /** The next 24 hours from the current one. */
  hourly?: WeatherHour[];
  /** Today and the next three days. */
  days?: WeatherDay[];
  utcOffsetSeconds?: number;
  /** IANA zone of the place ("Europe/Madrid"), for its hours. */
  timezone?: string | null;
  /** °F (Settings › Today). */
  fahrenheit?: boolean;
}

export interface WeatherHour {
  time: number;
  temperature: number;
  code: number;
  isDay: boolean;
  /** Chance of precipitation, %. */
  rain: number | null;
}

export interface WeatherDay {
  /** "YYYY-MM-DD" at the place. */
  date: string;
  code: number;
  high: number;
  low: number;
  rain: number | null;
  sunrise: number | null;
  sunset: number | null;
}

export interface DayEvent {
  uid: string;
  title: string;
  location: string | null;
  /** Unix ms. */
  start: number;
  end: number;
  allDay: boolean;
  /** The calendar's name. */
  calendar: string;
  /** A video call it can be joined with (its link stays in Rust: `todayBridge.join`). */
  join?: MeetingService;
}

/** The video-call services ASTRA joins (crates/astra-core/src/calendar.rs). */
export type MeetingService = "meet" | "teams" | "zoom" | "webex";

export interface TodayPayload {
  weather: Weather | null;
  weatherError: string | null;
  events: DayEvent[];
  calendarError: string | null;
}

export const todayBridge = {
  snapshot: () => call<TodayPayload>("today_snapshot"),
  /** Joins the video call of today's event (by the event: never a URL from here). */
  join: (uid: string, start: number) => attempt<void>("today_join", { uid, start }),
  searchPlace: (query: string) => attempt<Place[]>("today_search_place", { query }),
  /** Checks the link is a calendar and keeps it in the system's secret store. */
  addCalendar: (slot: number, link: string) => attempt<{ name: string; upcoming: number }>("today_add_calendar", { slot, link }),
  removeCalendar: (slot: number) => attempt<void>("today_remove_calendar", { slot }),
};

// ── Files page (crates/astra-app/src/library.rs, recent.rs) ─────────────────────

export type FileSource = "screenshot" | "download" | "phone" | "recording" | "iphone";

/** What just arrived. */
export interface RecentFile {
  path: string;
  name: string;
  size: number;
  source: FileSource;
  /** When it arrived (Unix ms). */
  at: number;
  image: boolean;
  /** A program or script: only shown in its folder. */
  program: boolean;
}

export type EntryKind = "image" | "document" | "video" | "audio" | "archive" | "program" | "folder" | "other";

/** A file or folder as the page lists it (crates/astra-core/src/library.rs `Entry`). */
export interface FileEntry {
  path: string;
  name: string;
  /** The folder it is in, by name. */
  folder: string;
  dir: boolean;
  size: number;
  at: number;
  kind: EntryKind;
  source: FileSource | null;
  /** A picture whose text can be read. */
  image: boolean;
  program: boolean;
  /** Only in the cloud: opening it downloads it. */
  cloud: boolean;
  /** On the tray or pinned, but not there now. */
  missing: boolean;
}

export interface FilesPayload {
  /** What arrived while ASTRA watched. */
  items: RecentFile[];
  /** Path → thumbnail (`data:` URL), the newest pictures'. */
  thumbs: Record<string, string>;
  /** What just arrived (the drop opens on it). */
  arrived: RecentFile | null;
  /** Text can be read from pictures here. */
  ocr: boolean;
  /** Files can be dragged out to other apps here. */
  drag: boolean;
  /** What is recent in the folders followed, newest first. */
  files: FileEntry[];
  tray: FileEntry[];
  pins: FileEntry[];
  /** Folders that did not answer, by name. */
  unreachable: string[];
  /** The tray was used once (its hint is not needed any more). */
  trayUsed: boolean;
  canCopy: boolean;
  canOpenWith: boolean;
}

/** What an action did (crates/astra-app/src/library.rs `Done`). */
export interface FileDone {
  count: number;
  name: string;
  path: string;
  /** Why some (or all) were left as they were. */
  failed: string | null;
  left: number;
  undo: boolean;
}

export type FilePlace = "tray" | "pins";

export const filesBridge = {
  list: () => call<FilesPayload>("files_list"),
  /** Opens it (or shows it in its folder: always for programs). */
  open: (path: string, reveal: boolean) => attempt<void>("files_open", { path, reveal }),
  openWith: (path: string) => attempt<void>("files_open_with", { path }),
  thumb: (path: string) => call<string | null>("files_thumb", { path }),
  /** What a listed folder holds. */
  browse: (path: string) => attempt<FileEntry[]>("files_browse", { path }),
  /** By name, in the user's folders. */
  search: (text: string) => attempt<{ found: FileEntry[]; complete: boolean }>("files_search", { text }),
  keep: (place: FilePlace, paths: string[], on: boolean) => attempt<number>("files_keep", { place, paths, on }),
  /** Pins a folder chosen in the system's dialog. */
  pinFolder: () => attempt<boolean>("files_pin_folder"),
  copy: (paths: string[]) => attempt<number>("files_copy", { paths }),
  copyPath: (paths: string[]) => attempt<void>("files_copy_path", { paths }),
  rename: (path: string, stem: string) => attempt<FileDone>("files_rename", { path, stem }),
  /** To a listed folder, or (null) to one chosen in the system's dialog. */
  move: (paths: string[], to: string | null) => attempt<FileDone>("files_move", { paths, to }),
  /** To the Recycle Bin, never for good. */
  trash: (paths: string[]) => attempt<FileDone>("files_trash", { paths }),
  undo: () => attempt<FileDone>("files_undo"),
  zip: (paths: string[]) => attempt<FileDone>("files_zip", { paths }),
  unzip: (path: string) => attempt<FileDone>("files_unzip", { path }),
  cancel: () => call<void>("files_cancel"),
  /** The chat may read this one from now on. */
  give: (path: string) => attempt<void>("files_give", { path }),
  /** Reads the text in a picture onto the clipboard. */
  text: (path: string) => attempt<string>("files_text", { path }),
  /** Drags them out to another app (call with the button down). */
  drag: (paths: string[], tray: boolean) => attempt<void>("files_drag", { paths, tray }),
};

/** Settings › Archivos: adds a folder chosen in the system's dialog. */
export const filesSettingsBridge = {
  addFolder: () => attempt<boolean>("files_folder_add"),
};

// ── A new capture with its actions (crates/astra-app/src/shots.rs) ──────────────

/** The capture on show (`astra://shot`): a screenshot (from the clipboard
 *  or the screenshots folder) or a screen recording just saved. */
export interface ShotPayload {
  id: number;
  kind: "image" | "video";
  /** Its file's name ("" while it is only on the clipboard). */
  name: string;
  /** Its file, once it has one where it belongs. */
  path: string | null;
  thumb: string | null;
  /** It is on the clipboard ("Copy" only confirms). */
  clipboard: boolean;
  width: number;
  height: number;
  durationMs: number | null;
  /** A recording with the PC's sound in it. */
  audio: boolean;
  /** It can be dragged out to another app here. */
  drag: boolean;
  /** It can be put on the clipboard (Windows; elsewhere only one already there). */
  copy: boolean;
}

export const shotBridge = {
  current: () => call<ShotPayload | null>("shot_current"),
  /** "already": it was on the clipboard; "copied": put there now. */
  copy: (id: number) => attempt<"already" | "copied">("shot_copy", { id }),
  /** Snipping Tool's editor (or the picture's Edit app). */
  edit: (id: number) => attempt<void>("shot_edit", { id }),
  /** Saves one only on the clipboard with the screenshots: where. */
  save: (id: number) => attempt<string>("shot_save", { id }),
  /** A file of it for the chat or the phone. */
  file: (id: number) => attempt<string>("shot_file", { id }),
  open: (id: number, reveal: boolean) => attempt<void>("shot_open", { id, reveal }),
  /** Drags it out to another app (call with the button down). */
  drag: (id: number) => attempt<void>("shot_drag", { id }),
  /** The thumbnail went: forgotten. */
  dismiss: (id: number) => call<void>("shot_dismiss", { id }),
};

// ── Recording the screen (crates/astra-app/src/record.rs) ──────────────────────

export type RecordStop = "asked" | "maxLength" | "diskFull" | "exit";

/** What the recorder does (`astra://recording`). */
export type RecordStatus = (
  | { state: "idle" }
  | { state: "starting" }
  /** Since when (Unix ms). */
  | { state: "recording"; since: number }
  | { state: "saving" }
) & {
  /** It can record here (Windows) and is on in Features. */
  available: boolean;
  /** Why the last one failed ("unsupported", "capture", "encoder", "disk", "folder", "nothing"). */
  error: string | null;
  /** Why the last one ended, when it stopped by itself. */
  why: RecordStop | null;
};

/** A microphone a recording can take (Settings › Top). */
export interface SoundInput {
  /** Windows' endpoint id: what `general.recordMicId` keeps. */
  id: string;
  /** As Windows' sound settings name it. */
  name: string;
  /** It is Windows' default microphone now. */
  current: boolean;
}

export const recordBridge = {
  status: () => call<RecordStatus>("record_status"),
  start: () => attempt<void>("record_start"),
  stop: () => attempt<void>("record_stop"),
  /** The active microphones (null outside the app). */
  mics: () => call<SoundInput[]>("record_mics"),
};

// ── What's new (crates/astra-app/src/whatsnew.rs) ─────────────────────────────

export const whatsNewBridge = {
  /** The version whose news are not seen yet, if any. */
  pending: () => call<string | null>("whats_new"),
  seen: () => call<void>("whats_new_seen"),
};

// ── Phone (crates/astra-app/src/phone.rs) ──────────────────────────────────────

export interface PhoneFile {
  name: string;
  size: number;
  /** MIME type, as the phone sent it. */
  kind: string;
}

/** What the phone view of the drop shows. */
export type PhoneActivity =
  | { state: "offer"; id: string; from: string; model: string | null; files: PhoneFile[]; count: number; total: number }
  | { state: "message"; id: string; from: string; text: string }
  | { state: "receiving"; id: string; from: string; count: number; done: number; bytes: number; total: number }
  | { state: "received"; from: string; count: number; missed: number; path: string | null }
  | { state: "sending"; id: string; to: string; count: number; done: number; bytes: number; total: number; waiting: boolean }
  | { state: "sent"; to: string; count: number }
  | { state: "failed"; reason: string; to: string | null };

export interface PhonePayload {
  /** Listening and announced on the network. */
  on: boolean;
  /** How phones see this PC. */
  name: string;
  /** Why it could not start: "port", "certificate", "network". */
  error: string | null;
  activity: PhoneActivity | null;
  /** Where received files go. */
  folder: string | null;
  /** A PIN is asked for. */
  pin: boolean;
}

export interface PhoneDevice {
  /** Its certificate's fingerprint. */
  id: string;
  name: string;
  model: string | null;
  kind: string | null;
}

export const phoneBridge = {
  status: () => call<PhonePayload>("phone_status"),
  answer: (id: string, accept: boolean) => call<void>("phone_answer", { id, accept }),
  /** Stops a transfer, declines an offer, or clears what is shown. */
  cancel: () => call<void>("phone_cancel"),
  copy: (id: string) => attempt<void>("phone_copy", { id }),
  /** Shows a received file in its folder (or the folder). */
  reveal: (path: string | null) => attempt<void>("phone_reveal", { path }),
  /** Announces this PC and lists the devices that answer (takes a moment). */
  devices: () => call<PhoneDevice[]>("phone_devices"),
  /** Sends files of the Files page. */
  send: (device: string, paths: string[]) => attempt<void>("phone_send", { device, paths }),
  /** The PIN phones must give (empty: none). Settings only. */
  setPin: (pin: string) => attempt<void>("phone_set_pin", { pin }),
  /** Where a file dropped on the island would go now (null: the user picks). */
  dropTarget: () => call<PhoneDevice | null>("phone_drop_target"),
};

// ── AirPods (crates/astra-app/src/airpods.rs, astra-core airpods.rs) ──────────

export type AirPodsShape = "airPods" | "airPodsPro" | "headphones" | "beats" | "neckband";
export interface AirPodsLevel {
  /** 0–100, in tens. */
  percent: number;
  charging: boolean;
}
export interface AirPodsBud {
  level: AirPodsLevel | null;
  inEar: boolean;
}
/** How long ago each battery on show was heard, in minutes (null: now). */
export interface AirPodsAges {
  left: number | null;
  right: number | null;
  case: number | null;
  single: number | null;
}
/** A card (`astra://airpods`): a new one, or an update of the one on show. */
export interface AirPodsCard extends AirPodsSeen {
  id: number;
  update: boolean;
}
/** What was heard of a pair of AirPods, the batteries not said now kept from before. */
export interface AirPodsSeen {
  /** Its name ("" for a model not known yet). */
  model: { id: number; name: string; shape: AirPodsShape };
  left: AirPodsBud | null;
  right: AirPodsBud | null;
  case: AirPodsLevel | null;
  /** Headphones and neckbands: their one battery. */
  single: AirPodsLevel | null;
  lidOpen: boolean;
  bothInCase: boolean;
  color: number;
  /** Batteries remembered from before, with their age (older than 30 min: gone). */
  ages?: AirPodsAges;
}

/** The AirPods' listening mode (`astra://airpods-noise`, crates/astra-app airpods.rs). */
export type NoiseMode = "off" | "anc" | "transparency" | "adaptive";
export interface NoiseStatus {
  /** This system can talk to AirPods this way at all (Linux; Windows needs a driver). */
  supported: boolean;
  on: boolean;
  /** The AirPods talked to now. */
  device: string | null;
  mode: NoiseMode | null;
  /** The modes they take (empty until they said theirs). */
  modes: NoiseMode[];
}
/** «Aviso de volumen alto» as the week stands (crates/astra-app airpods_smart.rs). */
export interface HearingStatus {
  /** The output's level can be read here (Windows). */
  supported: boolean;
  on: boolean;
  /** The last seven days as a share of the WHO's weekly limit, estimated. */
  percent: number;
  /** The last minute's estimated level through the AirPods, while they play. */
  nowDb: number | null;
}
export const airpodsBridge = {
  /** «Deshacer» on «Sonido en tus AirPods»: true when it went back. */
  undoRoute: () => call<boolean>("airpods_route_undo"),
  hearing: () => call<HearingStatus>("airpods_hearing"),
  noise: () => call<NoiseStatus>("airpods_noise"),
  setNoise: (mode: NoiseMode) => attempt<NoiseStatus>("airpods_noise_set", { mode }),
};

// ── iPhone Shortcuts (crates/astra-app/src/shortcuts.rs) ───────────────────────

/** What a Shortcut sent (`astra://shortcut`), or files from «Mandar al PC»
 *  (`astra://iphone-files`, kind "files"). */
export interface ShortcutPush {
  id: string;
  kind: "text" | "link" | "clipboard" | "files";
  value: string;
  /** From «Abrir en el PC» (the iPhone's share sheet). */
  handoff?: boolean;
  /** The text was longer: cut to fit. */
  cut?: boolean;
  /** «Mandar al PC»: the files on the card (newest last), how many landed. */
  files?: LandedFile[];
  count?: number;
  /** Files can be dragged out of the island here. */
  drag?: boolean;
}

/** A file from «Mandar al PC» (crates/astra-app/src/upload.rs). */
export interface LandedFile {
  path: string;
  name: string;
  size: number;
  kind: "image" | "video" | "pdf" | "program" | "file";
  /** A program or a script: never opened from ASTRA, only shown in its folder. */
  program: boolean;
  thumb: string | null;
}
/** The card for files from the iPhone (`astra://iphone-files`). */
export interface IphoneFiles {
  id: string;
  files: LandedFile[];
  count: number;
  drag: boolean;
}
export interface ShortcutsStatus {
  on: boolean;
  port: number;
  urls: string[];
  /** "network", "port", "keyStore". */
  error: string | null;
}
export interface QrView {
  size: number;
  path: string;
}
export interface ShortcutsSetup {
  url: string | null;
  /** `http://<address>:<port>`, for the iPhone's own paths (`/focus`…). */
  base?: string | null;
  token: string | null;
  urlQr: QrView | null;
  tokenQr: QrView | null;
}

export const shortcutsBridge = {
  status: () => call<ShortcutsStatus>("shortcuts_status"),
  /** The URL and the token with their QR codes (Settings). */
  setup: () => call<ShortcutsSetup>("shortcuts_setup"),
  newToken: () => attempt<void>("shortcuts_new_token"),
  copySetup: (what: "url" | "token" | "focus" | "open" | "battery" | ShortcutPath | "upload" | `body:${string}`) => attempt<void>("shortcuts_copy_setup", { what }),
  /** Copies the text on show in the island. */
  copy: (id: string) => attempt<void>("shortcuts_copy", { id }),
  /** Opens the link on show (after a click). */
  open: (id: string) => attempt<void>("shortcuts_open", { id }),
};

// ── iPhone → PC through Shortcuts (crates/astra-app/src/iphone.rs) ──────────

/** The paths of «Oye Siri», the clipboard, Reminders and notes, by name. */
export type ShortcutPath = "do" | "clipboard" | "clipboardGet" | "reminders" | "notesPending" | "notesDone";

/** What a Focus does on the PC (crates/astra-core/src/iphone.rs `FocusAction`). */
export type FocusAction = "nothing" | "dnd" | "work" | "game" | "night";
export interface FocusRule {
  name: string;
  action: FocusAction;
}
/** What a Focus change did, as the island says it. */
export type FocusDid = "dnd" | "work" | "game" | "night" | "back" | "nothing";
export interface IphoneSettings {
  /** The iPhone's Focus → Do not disturb or a mode. */
  focus: boolean;
  focusRules: FocusRule[];
  /** «Abrir en el PC»: a link or text from the share sheet. */
  openOnPc: boolean;
  /** The iPhone's battery, and an alert under `lowBattery` %. */
  battery: boolean;
  lowBattery: number;
  /** «Oye Siri» and the Apple Watch control the PC (`/do`), with the
   *  actions that may be asked for. */
  siri: boolean;
  siriActions: SiriActionId[];
  /** The clipboard both ways (`/clipboard`, `/clipboard/get`). */
  clipboard: boolean;
  /** The iPhone's Reminders in Today and the palette (`/reminders`). */
  reminders: boolean;
  /** Notes for the iPhone's Notes (`/notes/pending`, `/notes/done`). */
  notes: boolean;
  /** «Mandar al PC»: files from the share sheet, into `uploadFolder`
   *  (empty: Downloads\ASTRA del iPhone), at most `uploadMaxMb` MB each. */
  sendToPc: boolean;
  uploadFolder: string;
  uploadMaxMb: number;
}
/** What Siri may ask the PC for (crates/astra-core/src/siri.rs `SiriAction`), in its order. */
export const SIRI_ACTIONS = [
  "lock",
  "screenOff",
  "playPause",
  "play",
  "pause",
  "next",
  "previous",
  "volumeUp",
  "volumeDown",
  "volumeSet",
  "mute",
  "unmute",
  "dndOn",
  "dndOff",
  "modeWork",
  "modeGame",
  "modeNight",
  "modeOff",
  "recordStart",
  "recordStop",
  "screenshot",
  "palette",
] as const;
export type SiriActionId = (typeof SIRI_ACTIONS)[number];
/** On when first switched on: all but recording the screen (`on_by_default`). */
export const DEFAULT_SIRI_ACTIONS: SiriActionId[] = SIRI_ACTIONS.filter((a) => a !== "recordStart" && a !== "recordStop");
export const DEFAULT_FOCUS_RULES: FocusRule[] = [
  { name: "No molestar", action: "dnd" },
  { name: "Dormir", action: "dnd" },
  { name: "Trabajo", action: "work" },
  { name: "Personal", action: "nothing" },
];
export const DEFAULT_IPHONE: IphoneSettings = {
  focus: false,
  focusRules: DEFAULT_FOCUS_RULES,
  openOnPc: false,
  battery: false,
  lowBattery: 20,
  siri: false,
  siriActions: DEFAULT_SIRI_ACTIONS,
  clipboard: false,
  reminders: false,
  notes: false,
  sendToPc: false,
  uploadFolder: "",
  uploadMaxMb: 200,
};
/** One of the iPhone's reminders as it sent them (`due`: Unix ms, the day's
 *  start when `allDay`). */
export interface IphoneReminder {
  title: string;
  due: number | null;
  allDay: boolean;
  list: string | null;
  done: boolean;
}
/** The iPhone's battery as last told (`at`: Unix ms). */
export interface IphoneBattery {
  percent: number;
  charging: boolean;
  at: number;
}
export interface IphoneStatus {
  battery: IphoneBattery | null;
  /** The Focus ASTRA acted for, on now. */
  focus: string | null;
  /** The iPhone's reminders as last sent (empty while off), and when. */
  reminders?: IphoneReminder[];
  remindersAt?: number | null;
  /** Notes waiting for the iPhone's Notes, and since when (the oldest). */
  notesPending?: number;
  notesOldest?: number | null;
  /** Where «Mandar al PC» saves files. */
  uploadFolder?: string | null;
}
export const iphoneBridge = {
  status: () => call<IphoneStatus>("iphone_status"),
  /** «Para el iPhone»: the quick note, as saved, waits for the iPhone (how many wait). */
  noteQueue: () => attempt<number>("iphone_note_queue"),
  /** Empties the notes' queue (Settings). */
  notesClear: () => attempt<void>("iphone_notes_clear"),
  /** «Elegir carpeta…» for «Mandar al PC» (null: cancelled). */
  uploadPick: () => attempt<string | null>("iphone_upload_pick"),
  /** Opens the folder files from the iPhone land in. */
  uploadOpen: () => attempt<void>("iphone_upload_open"),
};

// ── The island on the phone (crates/astra-app/src/remote.rs) ─────────────────
export interface RemoteSetup {
  /** The link with its secret after `#` (none while off or not listening). */
  link: string | null;
  qr: QrView | null;
  /** HTTPS on: where the phone gets ASTRA's authority (plain HTTP). */
  authorityLink: string | null;
  authorityQr: QrView | null;
  secure: boolean;
}
export const remoteBridge = {
  setup: () => call<RemoteSetup>("remote_setup"),
  newSecret: () => attempt<void>("remote_new_secret"),
  copyLink: () => attempt<void>("remote_copy_link"),
  /** The PC's clipboard text waits on the phone's page (false: nothing to send). */
  sendClipboard: () => attempt<boolean>("remote_send_clipboard"),
};

// ── Web Push to the iPhone (crates/astra-app/src/push.rs) ────────────────────
export interface PushStatus {
  /** iPhones subscribed. */
  phones: number;
  last: { atMs: number; delivered: number; error: string | null } | null;
}
export const pushBridge = {
  status: () => call<PushStatus>("push_status"),
  /** «Probar»: one alert to every phone; how many took it. */
  test: () => attempt<number>("push_test"),
  forget: () => attempt<void>("push_forget"),
  /** «Buscar mi iPhone»: the island says how it went, with «Abrir Buscar». */
  findPhone: () => attempt<number>("push_find_phone"),
};
/** icloud.com/find rings the iPhone even on silent (Apple's iCloud guide). */
export const FIND_MY_URL = "https://www.icloud.com/find";

// ── Smart home: Home Assistant (crates/astra-app/src/smart_home.rs) ────────────

/** Settings › Casa (the token lives in the system's credential store). */
export interface HomeConfig {
  /** The saved address, or "" (not set up). */
  url: string;
  /** The island's tiles, in order (at most 8). */
  entities: string[];
  /** The sensors that alert on the island. */
  alerts: string[];
}

export const DEFAULT_HOME: HomeConfig = { url: "", entities: [], alerts: [] };

export type HomeTileKind = "light" | "switch" | "fan" | "scene" | "script" | "cover" | "climate" | "camera";
export type HomeAlertKind = "door" | "window" | "garage" | "doorbell" | "motion" | "smoke" | "leak" | "other";
export type HomeLink = "off" | "connecting" | "live" | "polling" | "error";

/** One tile on the island's Casa page (astra-core smart_home::Tile). */
export interface HomeTile {
  id: string;
  kind: HomeTileKind;
  name: string;
  state: string;
  /** On (or open, or heating); null for scenes, scripts and cameras. */
  on: boolean | null;
  available: boolean;
  dimmable: boolean;
  /** 1–100 while a light is on. */
  brightness: number | null;
  position: number | null;
  currentTemp: number | null;
  targetTemp: number | null;
  plug: boolean;
}

export interface HomeStatus {
  on: boolean;
  configured: boolean;
  url: string;
  link: HomeLink;
  error: string | null;
  version: string | null;
  tiles: HomeTile[];
}

/** What the Settings picker lists. */
export interface HomeEntity {
  id: string;
  name: string;
  domain: string;
  state: string;
  tile: HomeTileKind | null;
  alert: HomeAlertKind | null;
}

/** A sensor that alerted (a door opened, the doorbell): its card on the island. */
export interface HomeAlert {
  id: number;
  /** The same card with the camera's picture. */
  update: boolean;
  entity: string;
  name: string;
  kind: HomeAlertKind;
  snapshot: string | null;
}

export interface HomeTest {
  name: string;
  version: string;
}

export type HomeAction = "toggle" | "on" | "off" | "brightness" | "run" | "open" | "close" | "stop" | "warmer" | "cooler";

export const homeBridge = {
  status: () => call<HomeStatus>("home_status"),
  /** Is there a Home Assistant at that address, taking that token (empty: the saved one)? */
  test: (url: string, token: string | null) => attempt<HomeTest>("home_test", { url, token }),
  save: (url: string, token: string | null) => attempt<HomeTest>("home_save", { url, token }),
  forget: () => attempt<void>("home_forget"),
  entities: () => attempt<HomeEntity[]>("home_entities"),
  act: (entity: string, action: HomeAction, value?: number) => attempt<void>("home_act", { entity, action, value: value ?? null }),
  snapshot: (entity: string) => attempt<string>("home_snapshot", { entity }),
};

// ── iPhone, AirPods and locking when away (crates/astra-app/src/apple.rs, proximity.rs)

export interface DynamicLockState {
  supported: boolean;
  enabled: boolean;
  /** An administrator's policy decides. */
  managed: boolean;
}
export interface PairedPhone {
  /** What `general.lockPhone` keeps. */
  id: string;
  name: string;
}
export interface AppleStatus {
  /** Windows' own Dynamic Lock (only shown: ASTRA's «Bloquear al alejarte» locks by itself). */
  dynamicLock: DynamicLockState;
  /** iPhones paired over Bluetooth. */
  phones: PairedPhone[];
  /** AirPods and Beats paired over Bluetooth. */
  audio: string[];
}
/** «Bloquear al alejarte» now. */
export type LockState = "off" | "unsupported" | "noPhone" | "checking" | "near" | "away" | "notSeen" | "unavailable";

export const appleBridge = {
  status: () => call<AppleStatus>("apple_status"),
  lockState: () => call<{ state: LockState }>("apple_lock_state"),
  openWindows: (page: "dynamicLock" | "bluetooth") => attempt<void>("apple_open_windows", { page }),
};

// ── iCloud (crates/astra-app/src/icloud.rs) ─────────────────────────────────

/** How iCloud stands (Settings › iPhone and Today). */
export interface IcloudStatus {
  /** The app-specific password is in the secret store. */
  password: boolean;
  /** When the calendars were last read (Unix ms). */
  readAt: number | null;
  events: number;
  /** Why the last reading failed ("icloudAuth", "network"…). */
  error: string | null;
  /** iCloud Photos: the folder watched now. */
  photosWatching: string | null;
  /** The folder it would watch (chosen, found, or the most likely one). */
  photosFolder: string | null;
  /** That folder is there (iCloud for Windows with Photos on). */
  photosFound: boolean;
}

/** The iCloud contacts kept on the PC (crates/astra-app/src/contacts.rs). */
export interface ContactsStatus {
  count: number;
  photos: number;
  readAt: number | null;
  busy: boolean;
  error: string | null;
}

export const contactsBridge = {
  status: () => call<ContactsStatus>("contacts_status"),
  /** «Actualizar ahora»: reads the contacts again (only the cards that changed). */
  refresh: () => attempt<ContactsStatus>("contacts_refresh"),
};

/** Apple Music's Favorite button as UI Automation finds it (crates/astra-app/src/media.rs). */
export interface FavoriteState {
  /** The switch is on, Apple Music plays and its button was found. */
  available: boolean;
  /** The song is a favourite; null: the button does not say. */
  on: boolean | null;
}

export const appleMusicBridge = {
  favorite: () => call<FavoriteState>("apple_music_favorite"),
  /** Presses Apple Music's Favorite button (no focus taken). */
  toggle: () => attempt<FavoriteState>("apple_music_favorite_toggle"),
};

export const icloudBridge = {
  status: () => call<IcloudStatus>("icloud_status"),
  /** Opens account.apple.com, where app-specific passwords are made. */
  openPage: () => attempt<void>("icloud_open_page"),
  /** Checks the Apple ID and the app-specific password with iCloud and keeps the password in the system's secret store. */
  connect: (account: string, password: string) => attempt<{ account: string; calendars: IcloudCalendar[] }>("icloud_connect", { account, password }),
  /** Finds the calendars again (keeps the choices). */
  reload: () => attempt<IcloudCalendar[]>("icloud_reload"),
  disconnect: () => attempt<void>("icloud_disconnect"),
  /** «Elegir carpeta…» for iCloud Photos; null if cancelled. */
  pickPhotos: () => attempt<string | null>("icloud_photos_pick"),
};

// ── Sound page (crates/astra-app/src/sound.rs) ─────────────────────────────────

export interface AppSound {
  id: string;
  pid: number;
  name: string;
  exe: string | null;
  /** Windows' own sounds. */
  system: boolean;
  volume: number;
  muted: boolean;
  /** Making sound now. */
  active: boolean;
}

export interface MixerView {
  volume: number;
  muted: boolean;
  /** null: no microphone. */
  micMuted: boolean | null;
  apps: AppSound[];
  /** Program file → icon (`data:` URL). */
  icons: Record<string, string>;
}

/** A device the sound can go out through (crates/astra-platform audio.rs). */
export interface SoundOutput {
  /** The system's id for it: what `setOutput` takes. */
  id: string;
  /** As a person knows it ("AirPods Pro", "Altavoces (Realtek(R) Audio)"). */
  name: string;
  kind: "speakers" | "headphones" | "display" | "other";
  /** The sound goes out through it now. */
  current: boolean;
}

export const soundBridge = {
  mixer: () => call<MixerView>("sound_mixer"),
  setApp: (id: string, volume?: number, muted?: boolean) => call<void>("sound_set_app", { id, volume, muted }),
  setMain: (volume?: number, muted?: boolean) => call<void>("sound_set_main", { volume, muted }),
  setMic: (muted: boolean) => call<boolean>("sound_set_mic", { muted }),
  /** The active outputs (null: none to read, or the feature is off). */
  outputs: () => call<SoundOutput[]>("sound_outputs"),
  /** Makes one of them the default; the outputs as they are after. */
  setOutput: (id: string) => attempt<SoundOutput[]>("sound_set_output", { id }),
};

export const chatBridge = {
  keyPresent: () => call<boolean>("ai_key_present"),
  /** `turn` is chosen here, so no reply event can arrive before the UI knows it.
   *  `spoken`: said to «Oye ASTRA» (its harmless actions run without a card). */
  send: (text: string, files: string[], turn: number, spoken = false) => attempt<number>("chat_send", { text, files, turn, spoken }),
  /** About text selected in another app (its id): what to do with it, or a question. */
  askSelection: (id: number, instruction: string, turn: number) => attempt<number>("chat_ask_selection", { id, instruction, turn }),
  /** Stops `turn`'s answer (never the one to a later question). */
  cancel: (turn: number) => call<void>("chat_cancel", { turn }),
  reset: () => call<void>("chat_reset"),
  /** The conversation kept so far, and the turn still being answered. */
  history: () => call<{ lines: ChatLine[]; turn: number | null }>("chat_history"),
  /** The system's Open dialog. */
  pickFiles: () => attempt<Attached[]>("chat_pick_files"),
  /** A picture of the drop's monitor, without ASTRA. */
  capture: () => attempt<Attached>("chat_capture"),
  /** A capture taken out of the field before sending is deleted. */
  discard: (path: string) => call<void>("chat_discard", { path }),
  /** The last question again, of the same AIs or of `provider` first. */
  retry: (turn: number, provider: AiProviderId | null) => attempt<number>("chat_retry", { turn, provider }),
  /** The last question with new words (its files stay), answered again. */
  edit: (text: string, turn: number) => attempt<number>("chat_edit", { text, turn }),
  /** Files given to the chat, described (kind, size, a small picture). */
  describe: (paths: string[]) => call<Attached[]>("chat_describe", { paths }),
  /** A file a search found, added to the field. */
  attachFound: (path: string) => attempt<Attached>("chat_attach_found", { path }),
  /** Text from the chat to the clipboard. */
  copy: (text: string) => call<boolean>("chat_copy", { text }),
  /** The user's answer on an action's card. */
  answerAction: (id: string, answer: "once" | "always" | "no") => attempt<void>("chat_action_answer", { id, answer }),
  /** Opens (or shows in its folder) a file a search found. */
  openFound: (path: string, reveal: boolean) => attempt<void>("chat_open_found", { path, reveal }),
  /** A link in an answer, clicked: web pages and e-mail only. */
  openLink: (url: string) => call<void>("chat_open_link", { url }),
  /** The drop takes the keyboard (to type) or gives it back. */
  setFocusable: (focusable: boolean) => call<void>("surface_set_focusable", { focusable }),
};

export type EventName =
  | "astra://placement"
  | "astra://cursor"
  | "astra://tap"
  | "astra://outside-press"
  | "astra://reveal"
  | "astra://fade"
  | "astra://media"
  | "astra://lyrics"
  | "astra://watching"
  | "astra://agents"
  | "astra://settings-changed"
  | "astra://settings-page"
  | "astra://update"
  | "astra://chat"
  | "astra://drag-files"
  | "astra://integrations"
  | "astra://live"
  | "astra://live-auth"
  | "astra://hotkey"
  | "astra://notice"
  | "astra://show-view"
  | "astra://automations-ran"
  | "astra://notifications"
  | "astra://digest"
  | "astra://timer"
  | "astra://stopwatch"
  | "astra://downloading"
  | "astra://steam"
  | "astra://printer"
  | "astra://dev"
  | "astra://swipe"
  | "astra://steam-news"
  | "astra://airpods"
  | "astra://airpods-noise"
  | "astra://home"
  | "astra://home-alert"
  | "astra://shortcut"
  | "astra://siri"
  | "astra://iphone-files"
  | "astra://shortcuts"
  | "astra://iphone"
  | "astra://low-battery"
  | "astra://reminders"
  | "astra://files"
  | "astra://files-changed"
  | "astra://shot"
  | "astra://recording"
  | "astra://today"
  | "astra://phone"
  | "astra://dictation"
  | "astra://dictation-level"
  | "astra://dictation-result"
  | "astra://voice"
  | "astra://voice-status"
  | "astra://in-use"
  | "astra://hud"
  | "astra://mode"
  | "astra://hud-try"
  | "astra://achievement"
  | "astra://selection"
  | "astra://back";

export async function on<T>(name: EventName, handler: (payload: T) => void): Promise<() => void> {
  if (!IS_TAURI) return () => {};
  return listen<T>(name, (e) => handler(e.payload));
}

/** Steam downloading or updating a game (crates/astra-app/src/steam.rs). */
export interface SteamNow {
  appId: number;
  name: string;
  /** 0–1. */
  progress: number;
  /** Bytes a second (0 until known). */
  speed: number;
  bytesDone: number;
  bytesTotal: number;
  /** An update (else a new game). */
  update: boolean;
  /** More games queued beyond this one. */
  more: number;
  /** The game's cover (a data URL), when Steam has one. */
  cover: string | null;
}

/** Something Steam did, told once: a game ready to play, or played. */
export type SteamTold =
  | { kind: "ready"; appId: number; name: string; update: boolean; cover: string | null }
  | { kind: "played"; appId: number; name: string; minutes: number; cover: string | null };

/** A local development server (crates/astra-core/src/dev/servers.rs `Server`). */
export interface DevServer {
  pid: number;
  port: number;
  ports: number[];
  name: string;
  runtime: "node" | "bun" | "deno" | "python" | "ruby" | "php" | "java" | "dotnet" | "go" | "rust" | "hugo";
  project: string | null;
  /** The page's title, when it answered. */
  title: string | null;
  /** Reachable from the network too (bound to every interface). */
  onNetwork: boolean;
  sinceMs: number;
}

export type DevBuildState = "running" | "ok" | "failed" | "stopped" | "ended";

/** One error or warning `astra run` read (crates/astra-core/src/dev/diagnostics.rs). */
export interface DevDiagnostic {
  file: string;
  line: number | null;
  col: number | null;
  message: string;
  code: string | null;
  severity: "error" | "warning";
}

/** A build or test run (crates/astra-core/src/dev/builds.rs `Build`). */
export interface DevBuild {
  id: string;
  pid: number;
  tool: string;
  action: "build" | "test" | "lint";
  command: string;
  project: string | null;
  startedMs: number;
  state: DevBuildState;
  endedMs: number | null;
  code: number | null;
  /** Through `astra run`: progress and errors known. */
  detailed: boolean;
  progress: [number, number] | null;
  errors: number;
  warnings: number;
  diagnostics: DevDiagnostic[];
}

export interface DevNow {
  servers: DevServer[];
  builds: DevBuild[];
}

export interface DevHelperStatus {
  installed: boolean;
  onPath: boolean | null;
  folder: string;
}

/** «Para programar» (crates/astra-app/src/dev.rs). */
export const codeBridge = {
  now: () => call<DevNow>("dev_now"),
  open: (port: number) => attempt<void>("dev_open", { port }),
  copy: (port: number) => attempt<boolean>("dev_copy", { port }),
  stop: (pid: number, port: number) => attempt<void>("dev_stop", { pid, port }),
  openError: (id: string, index: number) => attempt<void>("dev_open_error", { id, index }),
  helperStatus: () => call<DevHelperStatus>("dev_helper_status"),
  addToPath: () => attempt<boolean>("dev_helper_add_to_path"),
};
