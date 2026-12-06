// Steam on the island (crates/astra-app/src/steam.rs): the game downloading or
// updating now (`astra://steam`), and what it just did, told once
// (`astra://steam-news`): a game ready to play, or how long one was played.
//
// In a plain browser `?steam` fakes a download that grows, `?steam=ready` a
// game ready, `?steam=played` a session that just ended.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, steamBridge, type SteamNow, type SteamTold } from "../shared/bridge";

export interface SteamStore {
  now: Accessor<SteamNow | null>;
  /** The last thing told, until its page goes. */
  told: Accessor<SteamTold | null>;
  clearTold(): void;
  /** Starts the game through Steam; false when it cannot be done. */
  play(appId: number): Promise<boolean>;
}

/** "1 h 23 min", "45 min" — how long a game was played. */
export function playedFor(minutes: number, t: (k: string, a?: Record<string, string | number>) => string): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (h === 0) return t("steam.minutes", { m });
  return m === 0 ? t("steam.hours", { h }) : t("steam.hoursMinutes", { h, m });
}

/** A download update without its cover keeps the cover of the same game's last one. */
export function withCover(next: SteamNow | null, prev: SteamNow | null): SteamNow | null {
  if (next && !next.cover && prev?.cover && prev.appId === next.appId) return { ...next, cover: prev.cover };
  return next;
}

export function createSteamStore(onTold: () => void): SteamStore {
  const [now, setNow] = createSignal<SteamNow | null>(null);
  const [told, setTold] = createSignal<SteamTold | null>(null);
  // The cover comes with a game's first update only (steam.rs): later ones,
  // every couple of seconds, keep the one already here.
  const offNow = on<SteamNow | null>("astra://steam", (s) => setNow((prev) => withCover(s, prev)));
  const offNews = on<SteamTold>("astra://steam-news", (n) => {
    setTold(n);
    onTold();
  });
  if (IS_TAURI) void steamBridge.now().then((s) => s && setNow(s));
  onCleanup(() => {
    void offNow.then((f) => f());
    void offNews.then((f) => f());
  });

  const fake = !IS_TAURI ? new URLSearchParams(location.search).get("steam") : null;
  if (fake !== null) {
    const cover = `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 92 43"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#7b2ff7"/><stop offset="1" stop-color="#f107a3"/></linearGradient></defs><rect width="92" height="43" fill="url(#g)"/><text x="46" y="28" font-family="sans-serif" font-size="14" font-weight="700" fill="#fff" text-anchor="middle">HADES II</text></svg>')}`;
    if (fake === "ready") setTold({ kind: "ready", appId: 1145350, name: "Hades II", update: true, cover });
    else if (fake === "played") setTold({ kind: "played", appId: 1145350, name: "Hades II", minutes: 83, cover });
    if (fake === "ready" || fake === "played") queueMicrotask(onTold);
    else {
      const total = 12.4 * 1024 ** 3;
      let done = total * 0.37;
      const speed = 38 * 1024 ** 2;
      const tick = () => setNow({ appId: 1145350, name: "Hades II", progress: done / total, speed, bytesDone: done, bytesTotal: total, update: false, more: 1, cover });
      tick();
      const id = window.setInterval(() => {
        done = Math.min(total, done + speed * 2);
        tick();
      }, 2000);
      onCleanup(() => clearInterval(id));
    }
  }

  return {
    now,
    told,
    clearTold: () => setTold(null),
    async play(appId) {
      if (!IS_TAURI) return true;
      return (await steamBridge.play(appId)) === true;
    },
  };
}
