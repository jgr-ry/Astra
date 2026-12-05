// Every setting's row, by the page it lives on, for the sidebar's search: a
// row is named by its label's key (under `settings.`); the search reads the
// label, its hint (`…Hint`) and its details (`…Info`) in the user's language
// and opens the page on that row (Settings.tsx). Each key lives on one page
// only (docs/adr/0011); Home gathers shortcuts and has none of its own.
// Tested against the catalogues (keys.test.ts).

import { DEFAULT_NOTCH } from "../panel/notch";
import { DEFAULT_PAGES } from "../panel/router";
import { ACTION_KINDS, FEATURES, SOUND_EVENTS, type PageId } from "./meta";

export const ROWS: Record<PageId | "about", string[]> = {
  home: [],
  general: ["general.language", "general.autostart", "general.setupAgain", "general.quit"],
  features: FEATURES.map((f) => `features.${f}`),
  drop: [
    "drop.mode",
    "drop.screen",
    "drop.grab",
    "drop.gap",
    "drop.notchTitle",
    "drop.notchMax",
    ...DEFAULT_NOTCH.map((n) => `drop.notchItem.${n.id}`),
    "drop.shotsTitle",
    "drop.shotAfter",
    "drop.quickTitle",
    "drop.quickSound",
    "drop.quickReplaceOsd",
    "drop.quickBluetooth",
    "drop.quickOutput",
    "drop.quickLockKeys",
    "drop.quickDnd",
    "drop.quickNetwork",
    "drop.quickVpn",
    "drop.quickScreenshot",
    "drop.quickCopied",
  ],
  panel: ["drop.tapOpens", "drop.autoClose", "drop.pagesTitle", ...DEFAULT_PAGES.map((p) => `drop.page.${p.id}`)],
  today: ["today.city", "today.units", "today.calendars", "today.addCalendar", "today.remind", "today.countdownTitle"],
  appearance: ["appearance.theme", "appearance.tone", "appearance.accent"],
  personality: [
    "personality.mascot",
    "personality.mascotSize",
    "personality.mascotNight",
    "personality.modes",
    "personality.modeNow",
    "personality.knobsTitle",
    "personality.achievements",
  ],
  notifications: [
    "general.dnd",
    "notifications.followWindows",
    "general.fullscreen",
    "system.gameMode",
    "notifications.access",
    "notifications.arrival",
    "notifications.otp",
    "notifications.otpClear",
    "notifications.hideBanners",
    "notifications.keepTitle",
    "notifications.appsTitle",
  ],
  sounds: ["notifications.sounds", "notifications.volume", ...SOUND_EVENTS.map((e) => `notifications.what.${e.id}`)],
  ai: ["ai.active", "ai.fallback", "ai.keep", "ai.actions", ...ACTION_KINDS.map((k) => `ai.action.${k}`), "ai.model", "ai.webSearch", "ai.sentTitle"],
  claude: ["claude.tool.claude", "claude.tool.codex", "claude.tool.cursor", "claude.connection", "notifications.agentFinished"],
  dictation: ["dictation.model"],
  automations: ["automations.new", "automations.startFrom"],
  integrations: [
    "integrations.announce",
    "integrations.live.title",
    "integrations.live.intro",
    ...(["github", "vercel", "stripe", "calcom"] as const).map((p) => `integrations.live.name.${p}`),
    "integrations.cardsTitle",
  ],
  phone: ["phone.state", "phone.name", "phone.folder", "phone.pin"],
  shortcuts: ["shortcuts.palette", "shortcuts.media", "shortcuts.quickNote", "clipboard.history"],
  accessibility: [
    "accessibility.textSize",
    "accessibility.contrast",
    "accessibility.followContrast",
    "accessibility.transparency",
    "accessibility.followTransparency",
    "motion.preset",
    "motion.followSystem",
  ],
  system: ["system.batterySaver", "system.batteryNow"],
  privacy: ["privacy.neverTitle", "privacy.leavesTitle", "privacy.keepsTitle", "privacy.readsTitle", "privacy.securityTitle", "privacy.deleteTitle"],
  backups: ["backups.create", "backups.export", "backups.import", "backups.local"],
  updates: ["updates.current", "updates.auto", "updates.releases"],
  developer: ["developer.outline", "developer.verbose", "developer.logsTitle", "developer.eventsTitle"],
  about: ["about.madeBy", "about.updates", "about.license", "about.openSource", "about.weatherData"],
};
