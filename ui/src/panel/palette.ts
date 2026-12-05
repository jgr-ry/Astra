// Matching for the command palette: every word typed must appear (ignoring
// case and accents); words that start a word in the target rank higher.

import type { CalcAnswer, Carrier, ClipItem, FileSource, PaletteApp, RecentFile, Tracking } from "../shared/bridge";
import { inEveryLanguage, type Catalog } from "../shared/i18n";
import { PAGES } from "../settings/meta";
import type { PaletteAction } from "./actions";
import type { SelectionAction } from "./selectionActions";

export function fold(s: string): string {
  return s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase();
}

/** 0 = no match; higher is better. */
export function score(query: string, target: string): number {
  const q = fold(query).trim();
  if (!q) return 1;
  const t = fold(target);
  let total = 0;
  for (const word of q.split(/\s+/)) {
    const i = t.indexOf(word);
    if (i < 0) return 0;
    // A file's name has its words apart with "_" and "." too ("IMG_2041.jpg").
    const atStart = i === 0 || /[\s·/\-(_.]/.test(t[i - 1]);
    total += atStart ? 3 : 1;
  }
  return total + (t.startsWith(q) ? 5 : 0);
}

/** The items that match with their scores, best first (stable for equal scores). */
function scored<T>(query: string, items: T[], text: (item: T) => string): { item: T; s: number }[] {
  return items
    .map((item, i) => ({ item, i, s: score(query, text(item)) }))
    .filter((x) => x.s > 0)
    .sort((a, b) => b.s - a.s || a.i - b.i);
}

/** The items that match, best first (stable for equal scores). */
export function rank<T>(query: string, items: T[], text: (item: T) => string): T[] {
  return scored(query, items, text).map((x) => x.item);
}

/**
 * Whether what was typed reads as a reminder — a delay ("en 20 min", "in an
 * hour"), a time ("a las 17:30", "at 5pm"), a day ("mañana", "tomorrow",
 * "demà"), or the word for it. Rust reads the phrase for real; this only
 * decides whether to offer it.
 */
export function looksLikeReminder(query: string): boolean {
  const q = ` ${fold(query).trim()} `;
  if (q.trim().length < 4) return false;
  const delay = /\s(en|in|dentro de|d'aqui a|d'aqui|dins de|dintre de)\s+(\d+|un|una|uno|an|a|dos|tres|two|three|dues|media|half|mitja)\s*(s|seg|min|minuto|minut|minute|h|hr|hora|hour|hores|dia|day)/;
  const clock = /\s(a las?|a les|at|hacia las|sobre las)\s+(\d{1,2}([:.h]\d{0,2})?|una|one|noon|mediodia|migdia|medianoche|midnight)/;
  const day = /\s(manana|tomorrow|dema|pasado manana|lunes|martes|miercoles|jueves|viernes|sabado|domingo|monday|tuesday|wednesday|thursday|friday|saturday|sunday|dilluns|dimarts|dimecres|dijous|divendres|dissabte|diumenge)\s/;
  const word = /^\s(recuerdame|recordarme|recordatorio|avisame|remind me|reminder|recorda'm|recordam|avisa'm)\b/;
  return delay.test(q) || clock.test(q) || day.test(q) || word.test(q);
}

/**
 * The rows that fit, in their order: the ones that must stay (what was typed,
 * as a question or a reminder: the way out when nothing else is wanted) are
 * kept first, then the others fill what is left. Cutting the list's tail
 * instead dropped "Ask the AI" whenever enough actions and copied texts
 * matched.
 */
export function fitRows<T>(rows: T[], keep: (row: T) => boolean, max: number): T[] {
  const kept = rows.filter(keep).slice(0, max);
  let room = max - kept.length;
  const chosen = new Set<T>(kept);
  for (const r of rows) {
    if (room <= 0) break;
    if (!chosen.has(r)) {
      chosen.add(r);
      room--;
    }
  }
  return rows.filter((r) => chosen.has(r));
}

/** A page of Windows Settings (Rust's table) or of ASTRA's own Settings. */
export interface PaletteSetting {
  where: "windows" | "astra";
  /** Rust's id for a Windows page; the page's id for ASTRA's. */
  id: string;
  label: string;
  /** What finds it, in every language ASTRA speaks. */
  keywords: string;
}

/** What the palette finds on the PC without an AI. */
export interface PaletteFinds {
  apps: PaletteApp[];
  /** The Files page's files, newest first. */
  files: RecentFile[];
  settings: PaletteSetting[];
  /** Words a file is also found by, from where it came ("captura", "descarga"). */
  sourceWords?: Partial<Record<FileSource, string>>;
}

/** One row of the palette's list. */
export type PaletteRow =
  | { kind: "action"; action: PaletteAction }
  /** Something to do with the selected text. */
  | { kind: "sel"; act: SelectionAction }
  /** What was typed, as a question about the selected text. */
  | { kind: "selAsk"; text: string }
  | { kind: "clip"; clip: ClipItem }
  /** What was typed, as a reminder (it reads like one). */
  | { kind: "remind"; text: string }
  /** What was typed is a sum or a conversion: its result (Enter copies it). */
  | { kind: "calc"; text: string; answer: CalcAnswer }
  /** What was typed is a tracking number: its carrier's page (one row per
   *  carrier it may be from). */
  | { kind: "track"; number: string; carrier: Carrier }
  /** An installed app (Enter starts it). */
  | { kind: "app"; app: PaletteApp }
  /** A file of the Files page (Enter opens it). */
  | { kind: "file"; file: RecentFile }
  /** A page of Windows Settings or of ASTRA's (Enter opens it). */
  | { kind: "setting"; setting: PaletteSetting }
  | { kind: "ask"; text: string };

/** Rows the palette shows at once (its height); a longer list scrolls. */
export const MAX_ROWS = 7;
/** Rows the palette lists at most. */
export const MAX_LISTED = 12;
/** Of what it finds on the PC, at most this many of each. */
export const FIND_CAPS = { app: 5, file: 4, setting: 4 } as const;

/** The same words once, in their order. */
const once = (words: string[]) => words.filter((w, i, all) => w && all.indexOf(w) === i).join(" ");

/** ASTRA's Settings pages, as its sidebar lists them (Battery only on a
 *  laptop, or while it is not known yet), and About. */
export function astraPages(device: "portable" | "desktop" | null | undefined): string[] {
  return [...PAGES.filter((p) => p !== "system" || device !== "desktop"), "about"];
}

/**
 * The Settings pages the palette can open: Windows' (the ids Rust offers
 * here) and ASTRA's own (`pages`), each found by its name and search words in
 * every language ASTRA speaks, the interface's first.
 */
export function settingsFinds(catalog: Catalog, windows: string[], pages: readonly string[]): PaletteSetting[] {
  const every = (k: string) => once([catalog.t(k), ...inEveryLanguage(k, catalog.tag)]);
  return [
    ...windows.map((id) => ({
      where: "windows" as const,
      id,
      label: catalog.t(`palette.windowsSettings.${id}`),
      keywords: once([every(`palette.windowsSettings.${id}`), every(`palette.windowsKeywords.${id}`)]),
    })),
    ...pages.map((id) => ({
      where: "astra" as const,
      id,
      label: catalog.t(`settings.${id}.title`),
      keywords: once([every(`settings.${id}.title`), every(`settings.${id}.keywords`)]),
    })),
  ];
}

/**
 * What was found on the PC for what was typed: apps, Settings pages and
 * recent files, each kind capped, the best match first (on a tie: apps, then
 * Settings, then files). Nothing for an empty query. An ASTRA page an action
 * already opens ("Open integrations settings") is not offered twice.
 */
export function findRows(query: string, finds: PaletteFinds | null | undefined, actions: PaletteAction[] = []): PaletteRow[] {
  const q = query.trim();
  if (!q || !finds) return [];
  const opened = new Set(actions.map((a) => a.page).filter(Boolean));
  const words = finds.sourceWords ?? {};
  const groups: { s: number; row: PaletteRow }[][] = [
    scored(q, finds.apps, (a) => a.name)
      .slice(0, FIND_CAPS.app)
      .map(({ item, s }) => ({ s, row: { kind: "app", app: item } })),
    scored(
      q,
      finds.settings.filter((x) => !(x.where === "astra" && opened.has(x.id))),
      (x) => `${x.label} ${x.keywords}`,
    )
      .slice(0, FIND_CAPS.setting)
      .map(({ item, s }) => ({ s, row: { kind: "setting", setting: item } })),
    scored(q, finds.files, (f) => `${f.name} ${words[f.source] ?? ""}`)
      .slice(0, FIND_CAPS.file)
      .map(({ item, s }) => ({ s, row: { kind: "file", file: item } })),
  ];
  return groups
    .flatMap((g, group) => g.map((x, i) => ({ ...x, group, i })))
    .sort((a, b) => b.s - a.s || a.group - b.group || a.i - b.i)
    .map((x) => x.row);
}

/**
 * The palette's rows for what was typed. With a selection, what acts on it
 * comes first. Without an AI to answer (the chat switched off) nothing is
 * offered that would only go to it: no question, nothing about the selection.
 */
export function paletteRows(o: {
  query: string;
  actions: PaletteAction[];
  clips: ClipItem[];
  /** The selected text's actions, when there is a selection. */
  selection: SelectionAction[] | null;
  canAsk: boolean;
  /** What the query comes to, when it is a sum (Rust reads it). */
  calc?: CalcAnswer | null;
  /** Apps, recent files and Settings pages to find, without an AI. */
  finds?: PaletteFinds | null;
  /** What the query is as a tracking number (Rust reads it). */
  track?: Tracking | null;
}): { rows: PaletteRow[]; total: number } {
  const q = o.query;
  const sel = o.canAsk ? o.selection : null;
  const selActs: PaletteRow[] = sel ? rank(q, sel, (a) => `${a.label} ${a.keywords}`).map((act) => ({ kind: "sel" as const, act })) : [];
  const selAsk: PaletteRow[] = sel && q.trim() ? [{ kind: "selAsk" as const, text: q.trim() }] : [];
  const acts = rank(q, o.actions, (a) => `${a.label} ${a.keywords ?? ""}`).slice(0, sel ? (q ? 3 : 2) : q ? 5 : 6);
  // Copied text only shows when searched for: a password copied a minute
  // ago never appears just by opening the palette.
  const cl = q ? rank(q, o.clips, (c) => c.text).slice(0, 3) : [];
  // A sum's result comes first: it is what was asked for, and Enter copies it.
  const calc: PaletteRow[] = o.calc && q.trim() ? [{ kind: "calc", text: q.trim(), answer: o.calc }] : [];
  // With a selection: what acts on it first; then, when what was typed names
  // one of the palette's actions ("nota", "ajustes"), that action — ahead of
  // asking about the selection, which Enter would otherwise do with "nota".
  const named = q.trim() !== "" && selActs.length === 0 && acts.length > 0;
  const actRows: PaletteRow[] = acts.map((action) => ({ kind: "action" as const, action }));
  const head: PaletteRow[] = named ? [...actRows, ...selAsk] : [...selActs, ...selAsk, ...actRows];
  // What is on the PC (apps, Settings pages, recent files) after what was
  // named, before copied texts and before asking the AI.
  const found = findRows(q, o.finds, o.actions);
  // A tracking number: its carrier's page (at most three it may be from).
  const track: PaletteRow[] = o.track && q.trim() ? o.track.carriers.slice(0, 3).map((carrier) => ({ kind: "track" as const, number: o.track!.number, carrier })) : [];
  const out: PaletteRow[] = [...calc, ...track, ...head, ...found, ...cl.map((clip) => ({ kind: "clip" as const, clip }))];
  if (looksLikeReminder(q)) out.push({ kind: "remind", text: q.trim() });
  if (q.trim() && o.canAsk) out.push({ kind: "ask", text: q.trim() });
  // What was typed (a question, about the selection or not, or a reminder)
  // always has its row; matches give way to it.
  const rows = fitRows(out, (r) => r.kind === "calc" || r.kind === "track" || r.kind === "ask" || r.kind === "selAsk" || r.kind === "remind", MAX_LISTED);
  return { rows, total: rows.length };
}
