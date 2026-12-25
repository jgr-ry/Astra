// What the Files page shows and offers (ADR 0026), pure so it is tested: the
// filters that make sense for what is there, the days, the selection, and what
// can be done with what is chosen. What it does is state/files.ts.

import type { EntryKind, FileEntry } from "../shared/bridge";

export type Filter = "all" | "pins" | EntryKind;

const KINDS: EntryKind[] = ["image", "document", "video", "audio", "archive", "program", "other"];

/** The filters worth showing: the kinds there are (one kind alone filters
 *  nothing), and what is pinned (always: that is where a folder is pinned). */
export function filtersFor(files: FileEntry[]): Filter[] {
  const kinds = KINDS.filter((k) => files.some((f) => f.kind === k));
  return ["all", "pins", ...(kinds.length > 1 ? kinds : [])];
}

/** Text as it is searched: no capitals, no accents. */
export function plain(text: string): string {
  return text
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .trim();
}

/** Every word typed is somewhere in the name (or in its folder's). */
export function matches(f: FileEntry, query: string): boolean {
  const name = plain(`${f.name} ${f.folder}`);
  return plain(query)
    .split(/\s+/)
    .every((w) => name.includes(w));
}

export type Day = "today" | "yesterday" | "week" | `${number}-${number}`;

/** The day a file came, as the list groups them: the last week by itself, then by month. */
export function dayOf(at: number, now: number): Day {
  const midnight = new Date(now);
  midnight.setHours(0, 0, 0, 0);
  const back = (days: number) => {
    const d = new Date(midnight);
    d.setDate(d.getDate() - days);
    return d.getTime();
  };
  // A date in the future (a clock put right since) is today's.
  if (at >= midnight.getTime()) return "today";
  if (at >= back(1)) return "yesterday";
  if (at >= back(6)) return "week";
  const d = new Date(at);
  return `${d.getFullYear()}-${d.getMonth()}`;
}

/** The list cut in days, in its order. */
export function byDay(files: FileEntry[], now: number): { day: Day; files: FileEntry[] }[] {
  const out: { day: Day; files: FileEntry[] }[] = [];
  for (const f of files) {
    const day = dayOf(f.at, now);
    const last = out[out.length - 1];
    if (last?.day === day) last.files.push(f);
    else out.push({ day, files: [f] });
  }
  return out;
}

/** What is chosen, and where a range starts. */
export interface Selection {
  paths: string[];
  from: string | null;
}
export const NOTHING: Selection = { paths: [], from: null };

/** One more or one less. */
export function toggle(s: Selection, path: string): Selection {
  return s.paths.includes(path) ? { paths: s.paths.filter((p) => p !== path), from: path } : { paths: [...s.paths, path], from: path };
}

/** From where the last one was chosen to here (Shift), added to what is chosen. */
export function extend(s: Selection, path: string, order: string[]): Selection {
  const a = s.from === null ? -1 : order.indexOf(s.from);
  const b = order.indexOf(path);
  if (a < 0 || b < 0) return toggle({ ...s, paths: s.paths.filter((p) => p !== path) }, path);
  const range = order.slice(Math.min(a, b), Math.max(a, b) + 1);
  return { paths: [...s.paths.filter((p) => !range.includes(p)), ...range], from: s.from };
}

/** Only what is still listed stays chosen. */
export function still(s: Selection, order: string[]): Selection {
  const paths = s.paths.filter((p) => order.includes(p));
  return paths.length === s.paths.length ? s : { paths, from: s.from !== null && order.includes(s.from) ? s.from : null };
}

/** Name and extension, as renaming splits them ("informe", ".pdf"). */
export function splitName(name: string): [string, string] {
  const dot = name.lastIndexOf(".");
  return dot > 0 && dot < name.length - 1 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
}

export type Action =
  | "open"
  | "openWith"
  | "reveal"
  | "tray"
  | "untray"
  | "pin"
  | "unpin"
  | "copy"
  | "copyPath"
  | "rename"
  | "move"
  | "zip"
  | "unzip"
  | "text"
  | "ask"
  | "send"
  | "trash";

export interface Can {
  copy: boolean;
  openWith: boolean;
  ocr: boolean;
  chat: boolean;
  phone: boolean;
  tray: boolean;
  inTray(path: string): boolean;
  pinned(path: string): boolean;
}

/** What can be done with what is chosen, in the order it is offered. A folder
 *  is never renamed, moved or deleted from here; a program is only shown in
 *  its folder; what is only in the cloud is not moved, deleted nor read (it
 *  would come down); what is gone can only be taken off where it was kept. */
export function actionsFor(files: FileEntry[], can: Can): Action[] {
  if (files.length === 0) return [];
  const every = (p: (f: FileEntry) => boolean) => files.every(p);
  const kept: Action[] = [
    ...(can.tray || every((f) => can.inTray(f.path)) ? [every((f) => can.inTray(f.path)) ? ("untray" as const) : ("tray" as const)] : []),
    every((f) => can.pinned(f.path)) ? "unpin" : "pin",
  ];
  if (files.some((f) => f.missing)) return kept.filter((a) => a === "untray" || a === "unpin");
  const one = files.length === 1 ? files[0]! : null;
  const out: Action[] = [];
  if (one) {
    if (!one.program) out.push("open");
    if (!one.program && !one.dir && can.openWith) out.push("openWith");
    out.push("reveal");
  }
  out.push(...kept);
  if (can.copy) out.push("copy");
  out.push("copyPath");
  if (every((f) => !f.dir)) {
    if (one) out.push("rename");
    if (every((f) => !f.cloud)) out.push("move");
  }
  if (every((f) => !f.cloud)) out.push(one && /\.zip$/i.test(one.name) && !one.dir ? "unzip" : "zip");
  if (one?.image && !one.cloud && can.ocr) out.push("text");
  if (one && !one.dir && !one.program && can.chat) out.push("ask");
  if (every((f) => !f.dir) && can.phone) out.push("send");
  if (every((f) => !f.dir && !f.cloud)) out.push("trash");
  return out;
}
