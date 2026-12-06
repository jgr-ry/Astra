// The words of the song that plays, fed by Rust (`astra://lyrics`), and which
// line is being sung now, worked out from the track's position the way the
// progress bar does (state/mediaTime.ts). No polling: a timer is set for the
// moment the line changes, and set again when the player reports a change.
//
// Every payload carries Rust's sequence number: the snapshot asked for at load
// and an event on its way can arrive in either order, and the newer one wins
// (an older snapshot would otherwise put back the previous song's words, or
// leave "looking" on for good).
//
// In a plain browser (`npm run dev`), `?media` fakes a synced song too;
// `&lyrics=none` a song without words instead.

import { createEffect, createMemo, createSignal, onCleanup, type Accessor } from "solid-js";
import { bridge, IS_TAURI, on, type LyricLine, type LyricsPayload } from "../shared/bridge";
import type { MediaStore } from "./media";

/** A line lights up this long before it is sung (singers read ahead). */
export const LEAD_MS = 120;

/**
 * The line being sung at `positionMs`: the last one that has started. −1 before
 * the first. Lines are in time order (Rust sorts them).
 */
export function lineAt(lines: LyricLine[], positionMs: number, leadMs = LEAD_MS): number {
  const at = positionMs + leadMs;
  let lo = 0;
  let hi = lines.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid].t <= at) {
      found = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return found;
}

/** When the line changes next, as a position of the track (ms); null after the last line. */
export function nextChange(lines: LyricLine[], positionMs: number, leadMs = LEAD_MS): number | null {
  const i = lineAt(lines, positionMs, leadMs);
  const next = lines[i + 1];
  return next ? Math.max(positionMs + 1, next.t - leadMs) : null;
}

/** A line of a song shown in a few pixels: the text, or a note while nothing is sung. */
export function shownText(line: LyricLine | undefined, note = "♪"): string {
  const text = line?.text.trim() ?? "";
  return text || note;
}

/** Where the words of the track playing stand. */
export type LyricsStatus =
  /** Nothing to say: nothing plays, or the lyrics are off. */
  | "idle"
  /** Being looked up (or tried again after a failure). */
  | "pending"
  | "found"
  /** Looked up: this song has none in the catalogue. */
  | "missing"
  /** The lookup failed (no network, the service busy) and rests for now. */
  | "failed";

/** What a payload says, as a status. */
export function statusOf(p: LyricsPayload): LyricsStatus {
  if (!p.key) return "idle";
  if (p.pending) return "pending";
  if (p.lyrics && p.lyrics.lines.length > 0) return "found";
  return p.failed ? "failed" : "missing";
}

/** The note shown, with the lyrics on, where the words would be (its
 *  catalogue key); null when the words show, or there is nothing to say. */
export function lyricsNote(status: LyricsStatus, block: boolean): string | null {
  if (block) return null;
  switch (status) {
    case "pending":
      return "media.lyricsSearching";
    case "missing":
      return "media.lyricsNone";
    case "failed":
      return "media.lyricsFailed";
    default:
      return null;
  }
}

/** Whether `next` may replace `current`: not when it is older (a snapshot
 *  that left Rust before an event already applied). Payloads without a
 *  number (the browser preview) always do. */
export function newer(next: LyricsPayload, current: LyricsPayload): boolean {
  return next.seq === undefined || current.seq === undefined || next.seq >= current.seq;
}

export interface LyricsStore {
  payload: Accessor<LyricsPayload>;
  /** Where the words stand (for the button and its note in Music). */
  status: Accessor<LyricsStatus>;
  /** The lines of the track playing (empty when there are none, or none yet). */
  lines: Accessor<LyricLine[]>;
  /** The lines are timed: the roll follows the song. */
  synced: Accessor<boolean>;
  /** Being looked up right now. */
  pending: Accessor<boolean>;
  /** The words' block has its place: there are words, or the next track's are
   *  being looked up after a track that had some (the view does not shrink
   *  and grow back at every change of track). */
  block: Accessor<boolean>;
  /** The line being sung now (−1 before the first; −1 too when not synced). */
  index: Accessor<number>;
  /** The line being sung, as text, for the closed notch (null when there is nothing to say). */
  current: Accessor<string | null>;
  dispose(): void;
}

export function createLyricsStore(media: MediaStore): LyricsStore {
  const [payload, setPayload] = createSignal<LyricsPayload>({ key: "", lyrics: null, pending: false });
  const lines = createMemo(() => payload().lyrics?.lines ?? []);
  const synced = createMemo(() => !!payload().lyrics?.synced && lines().length > 0);
  const pending = () => payload().pending;
  const [hadLines, setHadLines] = createSignal(false);
  const apply = (p: LyricsPayload) => {
    if (!newer(p, payload())) return;
    setPayload(p);
    if (!p.pending) setHadLines(!!p.lyrics && p.lyrics.lines.length > 0);
  };
  const block = () => lines().length > 0 || (pending() && hadLines());

  // Which line: set when the lines or the player's report change, and again
  // at the moment the next line starts (while playing). Created in the app's
  // reactive scope, as the other stores are.
  const [index, setIndex] = createSignal(-1);
  createEffect(() => {
    const ls = lines();
    const info = media.info();
    if (!synced() || !info) {
      setIndex(-1);
      return;
    }
    let timer = 0;
    const tick = () => {
      const now = Date.now();
      const pos = media.position(now);
      if (pos === null) {
        setIndex(-1);
        return;
      }
      setIndex(lineAt(ls, pos));
      if (!info.playing) return;
      const at = nextChange(ls, pos);
      if (at === null) return;
      timer = window.setTimeout(tick, Math.max(16, at - pos));
    };
    tick();
    onCleanup(() => window.clearTimeout(timer));
  });

  const current = createMemo(() => {
    if (!synced()) return null;
    const i = index();
    if (i < 0) return null;
    return shownText(lines()[i]);
  });

  const unlisten = on<LyricsPayload>("astra://lyrics", apply);
  void bridge.lyricsSnapshot().then((p) => p && apply(p));
  const preview = new URLSearchParams(location.search);
  if (!IS_TAURI && preview.has("media"))
    apply(preview.get("lyrics") === "none" ? { key: "demo", lyrics: null, pending: false } : demo());

  return {
    payload,
    status: createMemo(() => statusOf(payload())),
    lines,
    synced,
    pending,
    block,
    index,
    current,
    dispose: () => void unlisten.then((f) => f()),
  };
}

/** A made-up song for the browser preview (state/media.ts fakes the player). */
function demo(): LyricsPayload {
  const words = [
    "Streetlights hum a tune I almost know",
    "Every window keeps a little glow while the whole city sleeps beneath the winter rain",
    "",
    "Midnight city, carry me along",
    "Turn the traffic into one long song that never ends, wherever the road takes us tonight",
    "I was counting all the lanes of gold",
    "You were laughing at the stories told",
    "",
    "Midnight city lights, don't let me down",
    "Paint the rain in colours all over town",
    "Hold the moment till the morning comes",
    "Let the engines be our quiet drums",
    "Streetlights hum a tune I almost know",
  ];
  const lines: LyricLine[] = words.map((text, i) => ({ t: 52_000 + i * 4_200, text }));
  return { key: "demo", lyrics: { synced: true, lines }, pending: false };
}
