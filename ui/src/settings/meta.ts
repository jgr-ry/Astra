// What Settings is made of, as plain data (tested against the catalogues, so
// every page, feature and error has its words in every language).

import type { FeatureId } from "../shared/bridge";

/** Sidebar pages, top to bottom ("about" sits apart, at the bottom). Each
 *  setting has exactly one home (docs/adr/0011). */
export const PAGES = [
  "general",
  "features",
  "drop",
  "panel",
  "today",
  "notifications",
  "sounds",
  "ai",
  "claude",
  "integrations",
  "phone",
  "dictation",
  "automations",
  "shortcuts",
  "appearance",
  "accessibility",
  "system",
  "privacy",
  "backups",
  "updates",
  "developer",
] as const;

/** The sidebar's sections: a title shows above the first page of each one.
 *  The drop (its top, its panel, Today), alerts, tools, how it looks, your PC. */
export const SECTION_OF: Record<(typeof PAGES)[number], string | null> = {
  general: null,
  features: null,
  drop: "look",
  panel: "look",
  today: "look",
  notifications: "alerts",
  sounds: "alerts",
  ai: "tools",
  claude: "tools",
  integrations: "tools",
  phone: "tools",
  dictation: "tools",
  automations: "tools",
  shortcuts: "tools",
  appearance: "style",
  accessibility: "style",
  system: "pc",
  privacy: "pc",
  backups: "pc",
  updates: "pc",
  developer: "pc",
};

/** Pages that moved: an old link opens their new home. */
export const MOVED: Record<string, (typeof PAGES)[number]> = {
  motion: "accessibility",
  media: "features",
  clipboard: "shortcuts",
  plugins: "features",
};

export type PageId = (typeof PAGES)[number];

/** What can be switched off entirely, in the order Features lists it. */
export const FEATURES: FeatureId[] = ["media", "lyrics", "agents", "chat", "dictation", "integrations", "inUse", "away", "morning", "notifications", "screenshots", "downloads", "phone", "clipboard", "palette", "selection", "system", "automations"];

/** Codes Rust answers Settings with (crates/astra-app/src/settings.rs and friends). */
/** Errors from connecting an account (connect.rs) with words of their own; the rest are ERROR_CODES. */
export const CONNECT_ERRORS = ["notFound", "ghSignedOut", "timeout", "denied", "network", "api", "open"] as const;

export const ERROR_CODES = ["invalid", "invalidShortcut", "unknownModel", "readOnly", "disk", "autostart", "keyStore"];

/** Why the phone (LocalSend) did not start (crates/astra-app/src/phone.rs). */
export const PHONE_ERRORS = ["port", "certificate", "network"] as const;

/** Why a city or a calendar can't be used (crates/astra-app/src/today.rs). */
export const TODAY_ERRORS = ["badLink", "notFound", "notCalendar", "tooBig", "keyStore", "network", "noLink", "weather"] as const;

/** Why a backup can't be made or restored (crates/astra-core/src/backup.rs, astra-app/src/backup.rs). */
export const BACKUP_ERRORS = ["invalid", "disk", "tooLarge", "notABackup", "fromFuture", "badFile", "nothing"];

/** What Settings › Updates can be told went wrong (crates/astra-app/src/updates.rs). */
export const UPDATE_ERRORS = ["network", "server", "noBuild", "signature", "install", "busy", "notConfigured", "unsupported", "noUpdate"];
