// What «En curso» (views/Now.tsx) shows for each thing going on: built from
// what the stores know now (Steam's bytes and speed, the download, a live
// item, a parcel's notification) and the island's own activity for the
// rest. Pure (tested in nowDetails.test.ts); main.tsx gives it the sources
// and what the buttons do.

import type { Activity } from "../bodies/bubble/Activity";
import type { Downloading, LiveItem, SteamNow, WinNotification } from "../shared/bridge";
import type { NowAction, NowDetail } from "./views/Now";

type T = (k: string, a?: Record<string, string | number>) => string;

/** The things that open «En curso» when tapped (the rest have pages of their own). */
export const NOW_KINDS = ["steam", "download", "live", "parcel", "recording", "device"] as const;
export type NowKind = (typeof NOW_KINDS)[number];

export function isNowKind(k: string): k is NowKind {
  return (NOW_KINDS as readonly string[]).includes(k);
}

/** Which thing a tapped activity is (a live item by its id). */
export function nowKeyOf(a: Activity): string | null {
  if (!isNowKind(a.kind)) return null;
  return a.kind === "live" ? `live:${a.id}` : a.kind;
}

export interface NowSources {
  t: T;
  bytes: (n: number) => string;
  percent: (n: number) => string;
  steam: SteamNow | null;
  download: Downloading | null;
  live: LiveItem[];
  liveWords: (n: LiveItem) => { label: string; value: string | null };
  parcel: { n: WinNotification } | null;
  /** The island's activity of this kind now (its glyph, and the words it already has). */
  activityOf: (kind: Activity["kind"], key?: string) => Activity | null;
  act: {
    steamDownloads(): void;
    files(): void;
    openLive(id: string): void;
    openParcel(): void;
    notifications(): void;
    stopRecording(): void;
    system(): void;
  };
}

/** «3 min», «1 h 20 min», «menos de 1 min». */
export function timeLeft(seconds: number, t: T): string {
  if (seconds < 60) return t("now.lessThanMinute");
  const m = Math.round(seconds / 60);
  const h = Math.floor(m / 60);
  if (h === 0) return t("steam.minutes", { m });
  return m % 60 === 0 ? t("steam.hours", { h }) : t("steam.hoursMinutes", { h, m: m % 60 });
}

const act = (id: string, label: string, run: () => void, tone?: NowAction["tone"]): NowAction => ({ id, label, run, tone });

/** The card for `key` now, or null when it is not going on any more. */
export function nowDetailOf(key: string, s: NowSources): NowDetail | null {
  const { t } = s;
  if (key === "steam") {
    const g = s.steam;
    if (!g) return null;
    const facts = [{ label: t("now.steam.done"), value: `${s.bytes(g.bytesDone)} / ${s.bytes(g.bytesTotal)}` }];
    if (g.speed > 0) {
      facts.push({ label: t("now.speed"), value: t("now.perSecond", { size: s.bytes(g.speed) }) });
      facts.push({ label: t("now.left"), value: timeLeft(Math.max(0, g.bytesTotal - g.bytesDone) / g.speed, t) });
    }
    if (g.more > 0) facts.push({ label: t("now.steam.queue"), value: `+${g.more}` });
    return {
      key,
      activity: s.activityOf("steam"),
      title: g.name,
      status: t(g.update ? "now.steam.updating" : "now.steam.downloading", { percent: s.percent(Math.floor(g.progress * 100)) }),
      image: g.cover,
      progress: g.progress,
      facts: facts.slice(0, 3),
      actions: [act("steam", t("now.steam.open"), s.act.steamDownloads, "primary")],
    };
  }
  if (key === "download") {
    const d = s.download;
    if (!d) return null;
    const facts = [{ label: t("now.download.sofar"), value: s.bytes(d.bytes) }];
    if (!d.done && d.speed > 0) facts.push({ label: t("now.speed"), value: t("now.perSecond", { size: s.bytes(d.speed) }) });
    if (d.count > 1) facts.push({ label: t("now.download.count"), value: String(d.count) });
    return {
      key,
      activity: s.activityOf("download"),
      title: d.name || t("bubble.download.unnamed"),
      status: t(d.done ? "now.download.done" : "now.download.going"),
      // A browser does not say the size: the bar sweeps until it is done.
      progress: d.done ? 1 : null,
      facts,
      actions: [act("files", t("now.download.files"), s.act.files, "primary")],
      ended: d.done,
    };
  }
  if (key.startsWith("live:")) {
    const id = key.slice(5);
    const n = s.live.find((x) => x.id === id);
    if (!n) return null;
    const w = s.liveWords(n);
    return {
      key,
      activity: s.activityOf("live", key),
      title: w.label,
      status: w.value ?? n.detail ?? t("now.live.going"),
      progress: n.tone === "running" ? null : undefined,
      low: n.tone === "fail",
      facts: [],
      actions: [act("open", t("now.live.open"), () => s.act.openLive(id), "primary")],
    };
  }
  if (key === "parcel") {
    const a = s.activityOf("parcel");
    if (!a || a.kind !== "parcel") return null;
    const n = s.parcel?.n;
    return {
      key,
      activity: a,
      title: a.label,
      status: a.text,
      facts: n ? [{ label: n.app || a.label, value: n.title || n.body }] : [],
      actions: [act("open", t("now.parcel.open"), s.act.openParcel, "primary"), act("list", t("now.parcel.list"), s.act.notifications)],
    };
  }
  if (key === "recording") {
    const a = s.activityOf("recording");
    if (!a || a.kind !== "recording") return null;
    return {
      key,
      activity: a,
      title: t("now.recording.title"),
      status: a.saving ? t("now.recording.saving") : t("now.recording.going", { time: a.elapsed }),
      progress: a.saving ? null : undefined,
      facts: [],
      actions: a.saving ? [] : [act("stop", t("now.recording.stop"), s.act.stopRecording, "danger")],
    };
  }
  if (key === "device") {
    const a = s.activityOf("device");
    if (!a || a.kind !== "device") return null;
    return {
      key,
      activity: a,
      title: a.name,
      status: t("now.device.low", { percent: a.text }),
      progress: Math.max(0, Math.min(1, a.percent / 100)),
      low: a.percent <= 20,
      facts: [],
      actions: [act("system", t("now.device.system"), s.act.system)],
    };
  }
  return null;
}
