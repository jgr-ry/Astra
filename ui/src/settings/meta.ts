// What Settings is made of, as plain data (tested against the catalogues, so
// every page, feature and error has its words in every language).

import type { FeatureId } from "../shared/bridge";

/** Sidebar pages, top to bottom ("about" sits apart, at the bottom). */
export const PAGES = [
  "general",
  "features",
  "appearance",
  "motion",
  "drop",
  "notifications",
  "media",
  "claude",
  "integrations",
  "ai",
  "automations",
  "plugins",
  "shortcuts",
  "clipboard",
  "system",
  "privacy",
  "backups",
  "updates",
  "developer",
] as const;
export type PageId = (typeof PAGES)[number];

/** What can be switched off entirely, in the order Features lists it. */
export const FEATURES: FeatureId[] = ["media", "agents", "chat", "integrations", "notifications", "clipboard", "palette", "system", "automations"];

/** Codes Rust answers Settings with (crates/astra-app/src/settings.rs and friends). */
export const ERROR_CODES = ["invalid", "invalidShortcut", "unknownModel", "readOnly", "disk", "autostart", "keyStore"];

/** Why a backup can't be made or restored (crates/astra-core/src/backup.rs, astra-app/src/backup.rs). */
export const BACKUP_ERRORS = ["invalid", "disk", "tooLarge", "notABackup", "fromFuture", "badFile", "nothing"];
