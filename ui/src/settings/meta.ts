// What Settings is made of, as plain data (tested against the catalogues, so
// every page, feature and error has its words in every language).

import type { ActionKind, FeatureId, PlatformInfo, SoundEvent } from "../shared/bridge";
import type { Cue } from "../shared/sound";

/** Settings' pages ("about" apart); CATEGORIES says where each one shows. Each
 *  setting has exactly one home (docs/adr/0011); Home only gathers shortcuts
 *  to a few of them (HOME_SWITCHES) and is where Settings opens. */
export const PAGES = [
  "home",
  "general",
  "features",
  "drop",
  "panel",
  "files",
  "today",
  "appearance",
  "personality",
  "notifications",
  "sounds",
  "ai",
  "claude",
  "dictation",
  "automations",
  "integrations",
  "phone",
  "apple",
  "smartHome",
  "shortcuts",
  "accessibility",
  "system",
  "privacy",
  "backups",
  "updates",
  "developer",
] as const;

/** The sidebar: a few categories, each with its pages as tabs at the top of
 *  the window (Settings.tsx; ADR 0025). Every page is in exactly one; a
 *  category opens on its first page and takes its tile's look. "astra" sits
 *  apart, at the bottom. */
export const CATEGORIES: { id: string; pages: readonly [PageId | "about", ...(PageId | "about")[]] }[] = [
  { id: "home", pages: ["home"] },
  { id: "features", pages: ["features"] },
  { id: "island", pages: ["drop", "panel", "files", "today"] },
  { id: "look", pages: ["appearance", "personality", "accessibility"] },
  { id: "alerts", pages: ["notifications", "sounds"] },
  { id: "ai", pages: ["ai", "dictation", "claude", "automations"] },
  { id: "phone", pages: ["apple", "phone"] },
  { id: "connect", pages: ["integrations", "smartHome"] },
  { id: "general", pages: ["general", "shortcuts", "system"] },
  { id: "privacy", pages: ["privacy", "backups"] },
  { id: "astra", pages: ["updates", "about", "developer"] },
];

/** The category a page is in. */
export const categoryOf = (page: PageId | "about") => CATEGORIES.find((c) => c.pages.includes(page)) ?? CATEGORIES[0];

/** Pages that moved: an old link opens their new home. */
export const MOVED: Record<string, (typeof PAGES)[number]> = {
  motion: "accessibility",
  media: "features",
  clipboard: "shortcuts",
  plugins: "features",
};

export type PageId = (typeof PAGES)[number];

/** The page to show for a name from a link: the page itself, the new home
 *  of one that moved, or Home (no name: Settings opened from the tray; an
 *  unknown one: a typo, a page of a newer ASTRA). */
export function pagePick(page: string | null | undefined): PageId | "about" {
  if (!page) return "home";
  if (page === "about" || (PAGES as readonly string[]).includes(page)) return page as PageId | "about";
  return MOVED[page] ?? "home";
}

/** What can be switched off entirely, in the order Features lists it. */
export const FEATURES: FeatureId[] = ["media", "lyrics", "watching", "agents", "chat", "dictation", "wakeWord", "screenLook", "integrations", "inUse", "presentation", "away", "morning", "steam", "printer", "output", "screenTime", "notifications", "screenshots", "record", "downloads", "phone", "airpods", "shortcuts", "remote", "smartHome", "clipboard", "palette", "selection", "system", "automations"];

/** Features → Funciones, in themed groups (every feature in exactly one;
 *  tested): what you hear and see, AI and voice, what tells you things, what
 *  ASTRA connects to, and the desk tools. */
export const FEATURE_GROUPS: { id: string; items: FeatureId[] }[] = [
  { id: "media", items: ["media", "lyrics", "watching", "output", "screenshots", "record"] },
  { id: "ai", items: ["chat", "dictation", "wakeWord", "screenLook", "selection", "agents", "automations"] },
  { id: "alerts", items: ["notifications", "inUse", "presentation", "away", "morning", "downloads", "printer"] },
  { id: "connect", items: ["integrations", "phone", "remote", "airpods", "smartHome", "steam"] },
  { id: "desk", items: ["palette", "clipboard", "shortcuts", "system", "screenTime"] },
];

/** What can make a sound, with the sound it makes (Settings › Sounds). */
export const SOUND_EVENTS: { id: SoundEvent; cue: Cue }[] = [
  { id: "agentNeeds", cue: "attention" },
  { id: "agentFinished", cue: "finished" },
  { id: "agentError", cue: "error" },
  { id: "chatReply", cue: "message" },
  { id: "chatAsk", cue: "attention" },
  { id: "chatAction", cue: "action" },
  { id: "chatFiles", cue: "drop" },
  { id: "notification", cue: "notification" },
  { id: "notice", cue: "notice" },
  { id: "integration", cue: "success" },
  { id: "timerDone", cue: "timer" },
  { id: "fileArrived", cue: "drop" },
  { id: "eventSoon", cue: "notice" },
  { id: "reminder", cue: "notice" },
];

/** The chat's actions, in the order Settings › AI lists them. */
export const ACTION_KINDS: ActionKind[] = [
  "openApp",
  "openSettings",
  "openLink",
  "searchFiles",
  "openFile",
  "readFile",
  "media",
  "volume",
  "doNotDisturb",
  "screenshot",
  "clipboard",
  "remind",
];

/** A switch on Home: the same setting as on its own page (`page`), a click
 *  closer. `needs` is what the system must be able to do for it to work. */
export interface HomeSwitch {
  id: string;
  domain: "general" | "features" | "personality";
  key: string;
  page: (typeof PAGES)[number];
  needs?: keyof Omit<PlatformInfo, "os" | "capture">;
}

/** Home's quick switches, in order: the most used ones. */
export const HOME_SWITCHES: HomeSwitch[] = [
  { id: "dnd", domain: "general", key: "doNotDisturb", page: "notifications" },
  { id: "sounds", domain: "general", key: "sounds", page: "sounds" },
  { id: "gameMode", domain: "general", key: "gameMode", page: "notifications", needs: "fullscreen" },
  { id: "media", domain: "features", key: "media", page: "features" },
  { id: "chat", domain: "features", key: "chat", page: "ai" },
  { id: "agents", domain: "features", key: "agents", page: "claude" },
  { id: "notifications", domain: "features", key: "notifications", page: "notifications", needs: "notifications" },
  { id: "dictation", domain: "features", key: "dictation", page: "dictation" },
  { id: "clipboard", domain: "features", key: "clipboard", page: "shortcuts", needs: "clipboard" },
];

/** Home's switches this system can work (Linux has no Windows notifications,
 *  clipboard history or full-screen detection yet). A missing `platform` (an
 *  older snapshot, the browser demo) is Windows: all of them. */
export function homeSwitches(platform: Partial<PlatformInfo> | null | undefined): HomeSwitch[] {
  return HOME_SWITCHES.filter((s) => !s.needs || (platform?.[s.needs] ?? true) !== false);
}

/** Codes Rust answers Settings with (crates/astra-app/src/settings.rs and friends). */
/** Errors from connecting an account (connect.rs) with words of their own; the rest are ERROR_CODES. */
/** What a live sign-in or "Conectar" can end with (crates/astra-app/src/live.rs,
 *  astra-core live::oauth and live::keys): `settings.integrations.live.error.<code>`. */
export const LIVE_ERRORS = [
  "noClientId",
  "noClientSecret",
  "portBusy",
  "open",
  "network",
  "api",
  "bad_response",
  "timeout",
  "expired",
  "denied",
  "access_denied",
  "disabled",
  "bad_client",
  "invalid_client",
  "unauthorized_client",
  "invalid_grant",
  "keyStore",
  "signedOut",
  "invalid",
  "other",
  // "Conectar" with a key (crates/astra-core/src/live/keys.rs).
  "badKey",
  "noPermission",
  "missingScope",
  "keyShape",
  "keyPublishable",
  "keyOtherService",
  "rateLimited",
] as const;

/** The four live integrations and how many steps "Conectar" shows for each
 *  (`settings.integrations.live.steps.<id>.<n>`). */
export const LIVE_STEPS = { github: 2, vercel: 2, stripe: 3, calcom: 2 } as const;

export const CONNECT_ERRORS = ["notFound", "ghSignedOut", "timeout", "denied", "network", "api", "open"] as const;

export const ERROR_CODES = ["invalid", "invalidShortcut", "unknownModel", "readOnly", "disk", "autostart", "keyStore"];

/** Why the phone (LocalSend) did not start (crates/astra-app/src/phone.rs). */
export const PHONE_ERRORS = ["port", "certificate", "network"] as const;

/** Why a city or a calendar can't be used (crates/astra-app/src/today.rs). */
/** How many steps iCloud's «Conectar» shows (settings.apple.icloudSteps.N). */
export const ICLOUD_STEPS = 4;

export const TODAY_ERRORS = [
  "badLink",
  "notFound",
  "notCalendar",
  "tooBig",
  "keyStore",
  "network",
  "noLink",
  "weather",
  // The iCloud calendar (crates/astra-app/src/icloud.rs).
  "icloudAuth",
  "icloudNotAppPassword",
  "icloudNoPassword",
  "icloudBadId",
  "icloudBad",
  "icloudNotFound",
  "icloudNotConnected",
] as const;

/** Why a backup can't be made or restored (crates/astra-core/src/backup.rs, astra-app/src/backup.rs). */
export const BACKUP_ERRORS = ["invalid", "disk", "tooLarge", "notABackup", "fromFuture", "badFile", "nothing"];

/** What Settings › Updates can be told went wrong (crates/astra-app/src/updates.rs). */
export const UPDATE_ERRORS = ["network", "server", "noBuild", "corrupt", "disk", "install", "busy", "unsupported", "noUpdate"];

/** «Hola de nuevo»'s minimum time away: the choices, with a hand-edited value kept among them. */
export function welcomeMinutes(current: number): number[] {
  const base = [1, 2, 5, 10, 15, 30, 60];
  return base.includes(current) ? base : [...base, current].sort((a, b) => a - b);
}
