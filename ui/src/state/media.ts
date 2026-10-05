// What is playing, as a Solid store fed by Rust (`astra://media`).
//
// In a plain browser (`npm run dev`), `?media` fakes a session so the Now
// Playing view can be iterated on without the app.

import { createSignal, type Accessor } from "solid-js";
import { bridge, IS_TAURI, on, type MediaAction, type MediaInfo, type MediaPayload } from "../shared/bridge";
import { accentFromPixels, positionAt } from "./mediaTime";

export interface MediaStore {
  info: Accessor<MediaInfo | null>;
  artwork: Accessor<string | null>;
  /** Tint from the cover art, readable on black. */
  accent: Accessor<string>;
  /** Where the track is at `nowMs`. */
  position(nowMs: number): number | null;
  command(action: MediaAction): void;
  dispose(): void;
}

const NEUTRAL = "hsl(0 0% 88%)";

export function createMediaStore(): MediaStore {
  const [info, setInfo] = createSignal<MediaInfo | null>(null);
  const [artwork, setArtwork] = createSignal<string | null>(null);
  const [accent, setAccent] = createSignal(NEUTRAL);
  let receivedAt = Date.now();
  let artworkId = 0;

  const apply = (p: MediaPayload) => {
    receivedAt = Date.now();
    setInfo(p.info);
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
  if (!IS_TAURI && new URLSearchParams(location.search).has("media")) void demo().then(apply);

  return {
    info,
    artwork,
    accent,
    position: (now) => {
      const i = info();
      return i ? positionAt(i, receivedAt, now) : null;
    },
    command(action) {
      const i = info();
      // Answer the click at once; the player's own report follows.
      if (action === "toggle" && i) {
        const now = Date.now();
        setInfo({ ...i, playing: !i.playing, positionMs: positionAt(i, receivedAt, now), updatedAtMs: now });
        receivedAt = now;
      }
      void bridge.mediaCommand(action);
    },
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
  return {
    info: {
      appId: "Spotify.exe",
      app: "Spotify",
      title: "Midnight City Lights",
      artist: "The Demo Ensemble",
      album: "Preview",
      playing: true,
      canToggle: true,
      canNext: true,
      canPrevious: true,
      positionMs: 64_000,
      durationMs: 231_000,
      updatedAtMs: Date.now(),
      artworkId: 1,
    },
    artwork: canvas.toDataURL("image/png"),
  };
}
