// «Te quedaste en…»: the series and films left half-watched, as Rust keeps
// them (crates/astra-app/src/watching.rs, `astra://watching`), and how a
// tile says them: «T2 · E5 · quedan 18 min», «Siguiente: T2 · E6».
//
// In a plain browser (`npm run dev`), `?watching` fills the list with
// samples so «Seguir viendo» can be iterated on without the app.

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, on, watchingBridge, type WatchingItem, type WatchingPayload } from "../shared/bridge";
import type { Catalog } from "../shared/i18n";

export interface WatchingStore {
  /** Newest first; what is being watched right now left out. */
  items: Accessor<WatchingItem[]>;
  remove(key: string): void;
  open(key: string): Promise<boolean>;
  dispose(): void;
}

/** The titles to show: what plays now is not «Seguir viendo». */
export function shownItems(p: WatchingPayload): WatchingItem[] {
  return p.items.filter((i) => i.key !== p.current);
}

export function createWatchingStore(enabled: Accessor<boolean>): WatchingStore {
  const [payload, setPayload] = createSignal<WatchingPayload>({ items: [], current: null });
  const unlisten = on<WatchingPayload>("astra://watching", setPayload);
  if (IS_TAURI) void watchingBridge.list().then((p) => p && setPayload(p));
  else if (new URLSearchParams(location.search).has("watching")) setPayload({ items: sampleWatching(Date.now()), current: null });
  return {
    items: () => (enabled() ? shownItems(payload()) : []),
    remove(key) {
      // Gone at once here; Rust's list follows.
      setPayload((p) => ({ ...p, items: p.items.filter((i) => i.key !== key) }));
      void watchingBridge.remove(key);
    },
    async open(key) {
      if (!IS_TAURI) return true;
      const r = await watchingBridge.open(key);
      return r.ok;
    },
    dispose: () => void unlisten.then((f) => f()),
  };
}

/** «T2 · E5» (es, ca) or «S2 · E5» (en); a season or an episode alone when
 *  only one is known; null when neither is. */
export function episodeLabel(c: Catalog, season: number | null, episode: number | null): string | null {
  if (season !== null && episode !== null) return c.t("watching.seasonEpisode", { season, episode });
  if (season !== null) return c.t("watching.season", { season });
  if (episode !== null) return c.t("watching.episode", { episode });
  return null;
}

/** «T2E5» for the island's hint. */
export function episodeShort(c: Catalog, season: number | null, episode: number | null): string | null {
  if (season !== null && episode !== null) return c.t("watching.seasonEpisodeShort", { season, episode });
  return episodeLabel(c, season, episode);
}

/** How much is left: «18 min», «1 h 05 min». */
export function timeLeft(c: Catalog, ms: number): string {
  const minutes = Math.max(1, Math.round(ms / 60_000));
  if (minutes < 60) return c.t("watching.minutes", { minutes });
  const h = Math.floor(minutes / 60);
  return c.t("watching.hours", { hours: h, minutes: String(minutes % 60).padStart(2, "0") });
}

/** The tile's second line: «T2 · E5 · quedan 18 min», «Siguiente: T2 · E6»,
 *  «Película · quedan 1 h 05 min», «Recetas de Ana · quedan 6 min». */
export function tileLine(c: Catalog, i: WatchingItem): string {
  if (i.next) {
    const [s, e] = i.next;
    return c.t("watching.next", { episode: episodeLabel(c, s, e) ?? "" });
  }
  const parts: string[] = [];
  const ep = episodeLabel(c, i.season, i.episode);
  if (ep) parts.push(ep);
  else if (i.kind === "film") parts.push(c.t("watching.film"));
  else if (i.kind === "video" && i.channel) parts.push(i.channel);
  const left = Math.max(0, i.durationMs - i.positionMs);
  parts.push(c.t("watching.left", { time: timeLeft(c, left), count: Math.max(1, Math.round(left / 60_000)) }));
  return parts.join(" · ");
}

/** How far along (0–1): a finished episode shows its bar full. */
export function progressOf(i: WatchingItem): number {
  if (i.finished || i.durationMs <= 0) return i.finished ? 1 : 0;
  return Math.min(1, Math.max(0, i.positionMs / i.durationMs));
}

/** Where it plays, as the tile names it («Netflix», «VLC»). */
export function serviceName(i: WatchingItem): string {
  const names: Record<WatchingItem["service"], string> = {
    netflix: "Netflix",
    primeVideo: "Prime Video",
    disneyPlus: "Disney+",
    max: "Max",
    appleTv: "Apple TV+",
    crunchyroll: "Crunchyroll",
    movistarPlus: "Movistar Plus+",
    filmin: "Filmin",
    skyShowtime: "SkyShowtime",
    youTube: "YouTube",
    twitch: "Twitch",
    local: i.player || "",
  };
  return names[i.service];
}

/** The browser preview's list: a series half-way, one whose episode ended
 *  (what comes next), a film, a file in VLC. */
export function sampleWatching(now: number): WatchingItem[] {
  const base = {
    channel: null,
    file: null,
    path: null,
    finished: false,
    next: null,
    resumable: true,
    player: "Chrome",
    episodeTitle: null,
  };
  return [
    { ...base, key: "stranger things", kind: "series", show: "Stranger Things", season: 2, episode: 5, episodeTitle: "Dig Dug", service: "netflix", positionMs: 31 * 60_000 + 20_000, durationMs: 49 * 60_000, updatedMs: now - 3 * 3600_000 },
    { ...base, key: "andor", kind: "series", show: "Andor", season: 2, episode: 3, service: "disneyPlus", positionMs: 47 * 60_000, durationMs: 50 * 60_000, finished: true, next: [2, 4], updatedMs: now - 26 * 3600_000 },
    { ...base, key: "dune part two", kind: "film", show: "Dune: Parte dos", season: null, episode: null, service: "primeVideo", positionMs: 61 * 60_000, durationMs: 166 * 60_000, updatedMs: now - 3 * 86400_000 },
    { ...base, key: "the bear", kind: "series", show: "The Bear", season: 3, episode: 4, episodeTitle: "Violet", service: "local", player: "VLC", file: "The.Bear.S03E04.Violet.1080p.mkv", positionMs: 12 * 60_000, durationMs: 34 * 60_000, updatedMs: now - 6 * 86400_000 },
  ];
}
