// What is playing, as a Solid store fed by Rust (`astra://media`).
//
// In a plain browser (`npm run dev`), `?media` fakes a session so the Now
// Playing view can be iterated on without the app.

import { createSignal, type Accessor } from "solid-js";
import { bridge, IS_TAURI, on, type MediaAction, type MediaInfo, type MediaPayload } from "../shared/bridge";
import { accentFromPixels, keepSeek, positionAt, SEEK_GRACE_MS, type Seek } from "./mediaTime";

export interface MediaStore {
  info: Accessor<MediaInfo | null>;
  artwork: Accessor<string | null>;
  /** Tint from the cover art, readable on black. */
  accent: Accessor<string>;
  /** Where the track is at `nowMs`. */
  position(nowMs: number): number | null;
  command(action: MediaAction): void;
  /** Go to this point of the track (ms); the bar moves at once. */
  seek(positionMs: number): void;
  /** Which way the last change of track went: back after "previous" (for a few
   *  seconds), forward otherwise (a track that ends, "next"). */
  skipDir(): 1 | -1;
  dispose(): void;
}

/** How long "previous" decides the way the next new track comes in. */
const SKIP_WINDOW_MS = 6000;

const NEUTRAL = "hsl(0 0% 88%)";

export function createMediaStore(): MediaStore {
  const [info, setInfo] = createSignal<MediaInfo | null>(null);
  const [artwork, setArtwork] = createSignal<string | null>(null);
  const [accent, setAccent] = createSignal(NEUTRAL);
  let receivedAt = Date.now();
  let artworkId = 0;
  let lastSeek: Seek | null = null;
  let lastBack = 0;

  const apply = (p: MediaPayload) => {
    const now = Date.now();
    receivedAt = now;
    if (lastSeek && now - lastSeek.atMs > SEEK_GRACE_MS) lastSeek = null;
    setInfo(p.info && keepSeek(p.info, lastSeek, now));
    const id = p.info?.artworkId ?? 0;
    if (p.artwork) {
      artworkId = id;
      setArtwork(p.artwork);
      void tint(p.artwork).then((c) => artworkId === id && setAccent(c));
    } else if (id !== artworkId) {
      // No art, or art we were not sent: show none rather than the old one.
      artworkId = id;
      setArtwork(null);
      setAccent(NEUTRAL);
    }
  };

  const unlisten = on<MediaPayload>("astra://media", apply);
  void bridge.mediaSnapshot().then((p) => p && apply(p));
  // `?media` fakes a session; `?media=1500` makes it start that many ms in
  // (to watch what a track's arrival does to the notch or the island).
  const fake = IS_TAURI ? null : new URLSearchParams(location.search).get("media");
  if (fake !== null) window.setTimeout(() => void demo().then(apply), Number(fake) || 0);
  // `&mediaend=4000`: the session ends then (to watch the notch close).
  const end = IS_TAURI ? null : new URLSearchParams(location.search).get("mediaend");
  if (fake !== null && end !== null) window.setTimeout(() => apply({ info: null, artwork: null } as MediaPayload), Number(end) || 0);

  return {
    info,
    artwork,
    accent,
    position: (now) => {
      const i = info();
      return i ? positionAt(i, receivedAt, now) : null;
    },
    command(action) {
      if (action === "previous") lastBack = Date.now();
      else if (action === "next") lastBack = 0;
      const i = info();
      // Answer the click at once; the player's own report follows.
      if (action === "toggle" && i) {
        const now = Date.now();
        setInfo({ ...i, playing: !i.playing, positionMs: positionAt(i, receivedAt, now), updatedAtMs: now });
        receivedAt = now;
      }
      void bridge.mediaCommand(action);
    },
    seek(positionMs) {
      const i = info();
      if (!i?.canSeek || i.durationMs === null) return;
      const target = Math.round(Math.min(Math.max(0, positionMs), Math.max(0, i.durationMs - 1)));
      const now = Date.now();
      lastSeek = { positionMs: target, atMs: now };
      setInfo({ ...i, positionMs: target, updatedAtMs: now });
      receivedAt = now;
      void bridge.mediaSeek(target);
    },
    skipDir: () => (Date.now() - lastBack < SKIP_WINDOW_MS ? -1 : 1),
    dispose: () => void unlisten.then((f) => f()),
  };
}

async function tint(src: string): Promise<string> {
  try {
    const img = new Image();
    img.src = src;
    await img.decode();
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 12;
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    if (!ctx) return NEUTRAL;
    ctx.drawImage(img, 0, 0, 12, 12);
    return accentFromPixels(ctx.getImageData(0, 0, 12, 12).data);
  } catch {
    return NEUTRAL;
  }
}

/** A made-up session for the browser preview. */
async function demo(): Promise<MediaPayload> {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 120;
  const ctx = canvas.getContext("2d")!;
  const g = ctx.createLinearGradient(0, 0, 120, 120);
  g.addColorStop(0, "#ff5f6d");
  g.addColorStop(1, "#5b2a86");
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, 120, 120);
  ctx.fillStyle = "rgba(255,255,255,0.85)";
  ctx.beginPath();
  ctx.arc(84, 40, 18, 0, Math.PI * 2);
  ctx.fill();
  // `&applemusic`: the session is Apple Music for Windows' (its ♥, state/musicFavorite.ts).
  const apple = new URLSearchParams(location.search).has("applemusic");
  return {
    info: {
      appId: apple ? "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App" : "Spotify.exe",
      app: apple ? "Apple Music" : "Spotify",
      title: "Midnight City Lights",
      artist: "The Demo Ensemble",
      album: "Preview",
      playing: true,
      canToggle: true,
      canNext: true,
      canPrevious: true,
      canSeek: true,
      positionMs: 64_000,
      durationMs: 231_000,
      updatedAtMs: Date.now(),
      artworkId: 1,
    },
    artwork: canvas.toDataURL("image/png"),
  };
}
