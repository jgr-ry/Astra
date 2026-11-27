// Automations in words, and the rules a new one starts from. Pure, so the
// sentences are tested rather than eyeballed.

import type { Condition, Rule, RuleAction, Trigger } from "../shared/bridge";

export type T = (key: string, args?: Record<string, string>) => string;

export const TRIGGERS: Trigger["kind"][] = [
  "started",
  "at",
  "mediaStarted",
  "mediaStopped",
  "agentFinished",
  "agentNeedsYou",
  "fullscreenEntered",
  "fullscreenLeft",
  "batteryBelow",
  "integration",
];
export const CONDITIONS: Condition["kind"][] = ["between", "days", "doNotDisturb", "fullscreen", "mediaPlaying", "charging"];
export const ACTIONS: RuleAction["kind"][] = ["doNotDisturb", "media", "show", "notify", "openUrl"];
export const VIEWS = ["clock", "media", "system", "integrations", "chat", "agent"];
export const PROVIDERS: Record<string, string> = {
  stripe: "Stripe",
  vercel: "Vercel",
  github: "GitHub",
  calcom: "Cal.com",
  n8n: "n8n",
  resend: "Resend",
  notion: "Notion",
};

export function newId(now = Date.now(), salt = Math.random()): string {
  return `r-${now.toString(36)}${Math.floor(salt * 1296)
    .toString(36)
    .padStart(2, "0")}`;
}

export function defaultTrigger(kind: Trigger["kind"]): Trigger {
  switch (kind) {
    case "at":
      return { kind, time: "09:00", days: [] };
    case "batteryBelow":
      return { kind, percent: 20 };
    case "integration":
      return { kind, provider: null };
    default:
      return { kind } as Trigger;
  }
}

export function defaultCondition(kind: Condition["kind"]): Condition {
  switch (kind) {
    case "between":
      return { kind, from: "22:00", to: "07:00" };
    case "days":
      return { kind, days: [1, 2, 3, 4, 5] };
    default:
      return { kind, on: true };
  }
}

export function defaultAction(kind: RuleAction["kind"]): RuleAction {
  switch (kind) {
    case "doNotDisturb":
      return { kind, on: true };
    case "media":
      return { kind, command: "toggle" };
    case "show":
      return { kind, view: "clock" };
    case "notify":
      return { kind, text: "" };
    case "openUrl":
      return { kind, url: "https://" };
  }
}

/** Short weekday names for ISO days 1–7 (Monday first) in `locale`. */
export function weekdayNames(locale: string, width: "short" | "narrow" | "long" = "short"): string[] {
  const f = new Intl.DateTimeFormat(locale, { weekday: width, timeZone: "UTC" });
  // 2024-01-01 was a Monday.
  return [1, 2, 3, 4, 5, 6, 7].map((d) => f.format(new Date(Date.UTC(2024, 0, d))));
}

/** Whether a rule needs a battery (hidden on a desktop PC unless already in use). */
export function usesBattery(r: Rule): boolean {
  return r.when.kind === "batteryBelow" || r.if.some((c) => c.kind === "charging");
}

/** What rule texts need to write times, percentages and lists the user's way
 *  (the i18n Catalog fits). */
export interface Fmt {
  readonly tag: string;
  clock(hhmm: string): string;
  percent(value: number): string;
  list(items: string[]): string;
}

/** "every day", "weekdays", "weekends" or the list of days. */
export function daysText(days: number[], t: T, fmt: Fmt): string {
  const set = [...new Set(days)].sort((a, b) => a - b);
  if (set.length === 0 || set.length === 7) return t("automations.days.every");
  if (set.join() === "1,2,3,4,5") return t("automations.days.weekdays");
  if (set.join() === "6,7") return t("automations.days.weekends");
  const names = weekdayNames(fmt.tag);
  return fmt.list(set.map((d) => names[d - 1]));
}

export function triggerText(w: Trigger, t: T, fmt: Fmt): string {
  switch (w.kind) {
    case "at":
      return t("automations.when.atText", { time: fmt.clock(w.time), days: daysText(w.days, t, fmt) });
    case "batteryBelow":
      return t("automations.when.batteryText", { percent: fmt.percent(w.percent) });
    case "integration":
      return w.provider ? t("automations.when.integrationText", { provider: PROVIDERS[w.provider] ?? w.provider }) : t("automations.when.integration");
    default:
      return t(`automations.when.${w.kind}`);
  }
}

export function conditionText(c: Condition, t: T, fmt: Fmt): string {
  switch (c.kind) {
    case "between":
      return t("automations.if.betweenText", { from: fmt.clock(c.from), to: fmt.clock(c.to) });
    case "days":
      return daysText(c.days, t, fmt);
    default:
      return t(`automations.if.${c.kind}.${c.on ? "on" : "off"}`);
  }
}

function host(url: string): string {
  return url.replace(/^https:\/\//, "").split(/[/?#]/)[0] || url;
}

export function actionText(a: RuleAction, t: T): string {
  switch (a.kind) {
    case "doNotDisturb":
      return t(`automations.then.dnd.${a.on ? "on" : "off"}`);
    case "media":
      return t(`automations.then.media.${a.command}`);
    case "show":
      return t("automations.then.showText", { view: t(`automations.views.${a.view}`) });
    case "notify":
      return t("automations.then.notifyText", { text: a.text });
    case "openUrl":
      return t("automations.then.openText", { host: host(a.url) });
  }
}

/** The whole rule as one line: "At 23:00 every day · if … → Turn on Do not disturb". */
export function ruleText(r: Rule, t: T, fmt: Fmt): string {
  const when = triggerText(r.when, t, fmt);
  const conds = r.if.map((c) => conditionText(c, t, fmt));
  const then = r.then.map((a) => actionText(a, t)).join(", ");
  return conds.length ? `${when}, ${conds.join(", ")} → ${then}` : `${when} → ${then}`;
}

/** Rules to start from. */
export function templates(t: T): Rule[] {
  const make = (key: string, when: Trigger, cond: Condition[], then: RuleAction[]): Rule => ({
    id: key,
    name: t(`automations.templates.${key}`),
    enabled: true,
    when,
    if: cond,
    then,
  });
  return [
    make("night", { kind: "at", time: "23:00", days: [] }, [], [{ kind: "doNotDisturb", on: true }]),
    make("morning", { kind: "at", time: "08:00", days: [1, 2, 3, 4, 5] }, [], [{ kind: "doNotDisturb", on: false }]),
    make("game", { kind: "fullscreenEntered" }, [{ kind: "mediaPlaying", on: true }], [{ kind: "media", command: "toggle" }]),
    make(
      "battery",
      { kind: "batteryBelow", percent: 20 },
      [{ kind: "charging", on: false }],
      [{ kind: "notify", text: t("automations.templates.batteryText") }],
    ),
  ];
}

/** Whether one of `rules` already does what `tpl` does (the same trigger,
 *  conditions and actions, whatever its name): a template added once is not
 *  offered again. */
export function alreadyHas(rules: Rule[], tpl: Rule): boolean {
  const key = (r: Rule) => JSON.stringify([r.when, r.if, r.then]);
  return rules.some((r) => key(r) === key(tpl));
}

/** Whether a rule is ready to save, and which part is not. */
export function problem(r: Rule): "name" | "when" | "if" | "then" | null {
  const time = /^([01]\d|2[0-3]):[0-5]\d$/;
  if (!r.name.trim() || r.name.length > 60) return "name";
  if (r.when.kind === "at" && !time.test(r.when.time)) return "when";
  if (r.when.kind === "batteryBelow" && !(r.when.percent >= 1 && r.when.percent <= 99)) return "when";
  for (const c of r.if) {
    if (c.kind === "between" && (!time.test(c.from) || !time.test(c.to))) return "if";
    if (c.kind === "days" && c.days.length === 0) return "if";
  }
  if (r.then.length === 0) return "then";
  for (const a of r.then) {
    if (a.kind === "notify" && (!a.text.trim() || a.text.length > 140)) return "then";
    if (a.kind === "openUrl" && !/^https:\/\/[^\s/?#"]+/.test(a.url)) return "then";
  }
  return null;
}
