// Localisation: the same locales/*.json files the Rust side embeds.
// Fallback chain: exact tag → same language → en-US → the key itself.
//
// The catalog is reactive: `setTag` swaps the language live and every `t()`
// read inside a Solid scope redraws (no page reload). Plurals use
// Intl.PluralRules: a message with `{ "one": …, "other": … }` and a numeric
// `count` picks the right form. Numbers, percentages, sizes, times and lists
// go through Intl in the UI language; the 12/24-hour clock follows Windows'
// regional format.

import { createSignal } from "solid-js";
import enUS from "@locales/en-US.json";
import esES from "@locales/es-ES.json";
import caES from "@locales/ca-ES.json";

type Tree = { [key: string]: string | Tree };
export type Args = Record<string, string | number>;

const BUNDLED: Record<string, Tree> = { "en-US": enUS as Tree, "es-ES": esES as Tree, "ca-ES": caES as Tree };
export const FALLBACK = "en-US";
const PLURAL_FORMS = ["zero", "one", "two", "few", "many", "other"];

function flatten(tree: Tree, prefix = "", out: Record<string, string> = {}): Record<string, string> {
  for (const [k, v] of Object.entries(tree)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (typeof v === "string") out[key] = v;
    else flatten(v, key, out);
  }
  return out;
}

/** One key in every bundled language, the catalog's own first: words a
 *  search should know whatever language the interface is in (a person with
 *  Windows in English still types "ajustes"). */
export function inEveryLanguage(key: string, first?: string): string[] {
  const out: string[] = [];
  for (const tag of [first, ...Object.keys(BUNDLED)]) {
    if (!tag || !BUNDLED[tag]) continue;
    let node: Tree | string | undefined = BUNDLED[tag];
    for (const part of key.split(".")) node = typeof node === "object" && node ? (node as Record<string, Tree | string>)[part] : undefined;
    if (typeof node === "string" && !out.includes(node)) out.push(node);
  }
  return out;
}

export function matchTag(wanted: string, supported = Object.keys(BUNDLED)): string | null {
  const w = wanted.replaceAll("_", "-").toLowerCase();
  const exact = supported.find((s) => s.toLowerCase() === w);
  if (exact) return exact;
  const lang = w.split("-")[0];
  return supported.find((s) => s.toLowerCase().split("-")[0] === lang) ?? null;
}

/** WebKitGTK on Linux (not jsdom, whose agent says "linux" in lower case). */
const LINUX = typeof navigator !== "undefined" && /\bLinux\b/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);

/** The few messages that name Windows have Linux words under `linux.*`
 * ("Start with the session", "system keyring"…): on Linux those win. */
export function forSystem(messages: Record<string, string>, linux = LINUX): Record<string, string> {
  if (!linux) return messages;
  for (const [k, v] of Object.entries(messages)) if (k.startsWith("linux.")) messages[k.slice("linux.".length)] = v;
  return messages;
}

const fallbackMessages = forSystem(flatten(BUNDLED[FALLBACK]));

export class Catalog {
  private state: { tag: string; messages: Record<string, string>; hour12: boolean | undefined };
  private readonly version: () => number;
  private readonly bump: (f: (v: number) => number) => void;

  constructor(tag: string, region?: string) {
    const [version, setVersion] = createSignal(0);
    this.version = version;
    this.bump = setVersion;
    this.state = Catalog.load(tag, region);
  }

  private static load(tag: string, region?: string) {
    const t = matchTag(tag) ?? FALLBACK;
    let hour12: boolean | undefined;
    if (region) {
      try {
        const cycle = new Intl.DateTimeFormat(region, { hour: "numeric" }).resolvedOptions().hourCycle;
        hour12 = cycle === "h11" || cycle === "h12";
      } catch {
        hour12 = undefined;
      }
    }
    return { tag: t, messages: forSystem(flatten(BUNDLED[t])), hour12 };
  }

  /** The language in use (reactive). */
  get tag(): string {
    this.version();
    return this.state.tag;
  }

  /** Switches language (and regional clock) live. */
  setTag(tag: string, region?: string): void {
    const next = Catalog.load(tag, region);
    if (next.tag === this.state.tag && next.hour12 === this.state.hour12) return;
    this.state = next;
    this.bump((v) => v + 1);
  }

  has(key: string): boolean {
    return key in this.state.messages || key in fallbackMessages;
  }

  private lookup(key: string, count: number | undefined): string | undefined {
    const { messages } = this.state;
    if (count !== undefined) {
      const form = new Intl.PluralRules(this.state.tag).select(count);
      const pick = messages[`${key}.${form}`] ?? messages[`${key}.other`];
      if (pick !== undefined) return pick;
      const fb = fallbackMessages[`${key}.${new Intl.PluralRules(FALLBACK).select(count)}`] ?? fallbackMessages[`${key}.other`];
      if (fb !== undefined) return fb;
    }
    return messages[key] ?? fallbackMessages[key];
  }

  t(key: string, args: Args = {}): string {
    this.version();
    const count = typeof args.count === "number" ? args.count : undefined;
    const raw = this.lookup(key, count);
    if (raw === undefined) return key;
    return raw.replace(/\{(\w+)\}/g, (m, name: string) => {
      const v = args[name];
      if (v === undefined) return m;
      return typeof v === "number" ? this.number(v) : v;
    });
  }

  number(n: number, options?: Intl.NumberFormatOptions): string {
    this.version();
    return new Intl.NumberFormat(this.state.tag, options).format(n);
  }

  /** 0–100 → "76 %" / "76%", as the language writes it. */
  percent(value: number): string {
    return this.number(value / 100, { style: "percent", maximumFractionDigits: 0 });
  }

  /** A size ("11,2 GB"). Counted in 1024s, labelled GB and shown with three
   *  significant digits, as Windows (Explorer) shows sizes, so they match. */
  bytes(n: number): string {
    const units = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"];
    let i = 0;
    let v = n;
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024;
      i++;
    }
    return this.number(v, { style: "unit", unit: units[i], unitDisplay: "short", maximumFractionDigits: v < 10 ? 2 : v < 100 ? 1 : 0 });
  }

  /** A time of day, 12- or 24-hour as Windows' regional format says. */
  time(d: Date | number, withDay = false): string {
    this.version();
    const options: Intl.DateTimeFormatOptions = { hour: "numeric", minute: "2-digit" };
    if (this.state.hour12 !== undefined) options.hour12 = this.state.hour12;
    if (withDay) options.weekday = "short";
    return new Intl.DateTimeFormat(this.state.tag, options).format(d);
  }

  /** "HH:MM" (how rules store times) shown the user's way. */
  clock(hhmm: string): string {
    const m = /^(\d{2}):(\d{2})$/.exec(hhmm);
    if (!m) return hhmm;
    return this.time(new Date(2024, 0, 1, Number(m[1]), Number(m[2])));
  }

  date(d: Date | number, options: Intl.DateTimeFormatOptions): string {
    this.version();
    const o = { ...options };
    if ((o.hour !== undefined || o.timeStyle !== undefined) && this.state.hour12 !== undefined) o.hour12 = this.state.hour12;
    return new Intl.DateTimeFormat(this.state.tag, o).format(d);
  }

  /** "a, b and c" / "a, b y c". */
  list(items: string[]): string {
    this.version();
    return new Intl.ListFormat(this.state.tag, { style: "long", type: "conjunction" }).format(items);
  }

  /** How long ago `ms` was: "now", "3 min ago", "yesterday", "2 days ago". */
  ago(ms: number, now = Date.now(), style: Intl.RelativeTimeFormatStyle = "long"): string {
    this.version();
    // A date a service sent malformed (Date.parse → NaN) says nothing, rather
    // than throwing a RangeError from Intl and taking the view down with it.
    if (!Number.isFinite(ms) || !Number.isFinite(now)) return "";
    const f = new Intl.RelativeTimeFormat(this.state.tag, { numeric: "auto", style });
    const s = Math.round((ms - now) / 1000);
    const a = Math.abs(s);
    if (a < 45) return f.format(0, "second");
    if (a < 3600) return f.format(Math.round(s / 60), "minute");
    if (a < 86_400) return f.format(Math.round(s / 3600), "hour");
    if (a < 30 * 86_400) return f.format(Math.round(s / 86_400), "day");
    return this.date(ms, { day: "numeric", month: "short" });
  }

  /** A language's own name for a tag ("Español", "日本語"), or the tag. */
  languageName(tag: string): string {
    try {
      return new Intl.DisplayNames([tag], { type: "language" }).of(tag) ?? tag;
    } catch {
      return tag;
    }
  }
}

export { PLURAL_FORMS };
