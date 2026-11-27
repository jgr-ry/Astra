// Matching for the command palette: every word typed must appear (ignoring
// case and accents); words that start a word in the target rank higher.

import type { CalcAnswer, ClipItem } from "../shared/bridge";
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
    const atStart = i === 0 || /[\s·/\-(]/.test(t[i - 1]);
    total += atStart ? 3 : 1;
  }
  return total + (t.startsWith(q) ? 5 : 0);
}

/** The items that match, best first (stable for equal scores). */
export function rank<T>(query: string, items: T[], text: (item: T) => string): T[] {
  return items
    .map((item, i) => ({ item, i, s: score(query, text(item)) }))
    .filter((x) => x.s > 0)
    .sort((a, b) => b.s - a.s || a.i - b.i)
    .map((x) => x.item);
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
  | { kind: "ask"; text: string };

/** Rows the palette lists at most (the list scrolls past what fits). */
export const MAX_ROWS = 7;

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
  const out: PaletteRow[] = [...calc, ...head, ...cl.map((clip) => ({ kind: "clip" as const, clip }))];
  if (looksLikeReminder(q)) out.push({ kind: "remind", text: q.trim() });
  if (q.trim() && o.canAsk) out.push({ kind: "ask", text: q.trim() });
  // What was typed (a question, about the selection or not, or a reminder)
  // always has its row; matches give way to it.
  return { rows: fitRows(out, (r) => r.kind === "calc" || r.kind === "ask" || r.kind === "selAsk" || r.kind === "remind", MAX_ROWS), total: out.length };
}
