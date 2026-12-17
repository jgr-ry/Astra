// Quick alerts (M-6): a second or two in the closed notch or island — the
// volume, the microphone, a Bluetooth device, the sound moving to another
// output, Caps Lock or Num Lock, Do not disturb on or off, a screenshot gone
// to Files, "Copied", the internet gone or back, a VPN up or down, a Focus
// on the iPhone (and what the PC did for it), the iPhone's battery low or
// charging, «Hola de nuevo» after unlocking (the time away and what
// arrived meanwhile), «Te quedaste en T2E5 · 31:20» — then
// back to whatever was showing. The newest one
// replaces the one on show. Rust decides what may show
// (crates/astra-app quick.rs: each alert's switch, Do not disturb, full
// screen); the drop leaves them out while its panel is open.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { on, type AirPodsSeen, type AstraMode, type DevBuildState, type FocusDid, type HudEvent, type SiriActionId, type WelcomeCard } from "../shared/bridge";
import type { PillWidth } from "../bodies/bubble/layout";

export type Hud =
  | { kind: "volume"; volume: number; muted: boolean }
  | { kind: "mic"; muted: boolean }
  | { kind: "bluetooth"; name: string; connected: boolean }
  /** The sound now goes out through `name`. */
  | { kind: "output"; name: string }
  | { kind: "lockKey"; key: "caps" | "num"; on: boolean }
  | { kind: "doNotDisturb"; on: boolean }
  /** The new screenshot's thumbnail (null when there is none yet). */
  | { kind: "screenshot"; thumb: string | null }
  | { kind: "copied" }
  /** The internet is gone (for a few seconds already: Rust waits). */
  | { kind: "offline" }
  /** The internet is back, through this Wi-Fi when it is one. */
  | { kind: "online"; wifi: string | null }
  /** A VPN came up or went down (its name when known). */
  | { kind: "vpn"; on: boolean; name: string | null }
  /** A mode switched with one touch (Trabajo, Juego, Noche, Normal). */
  | { kind: "mode"; mode: AstraMode }
  /** An achievement just earned: a trophy, confetti and its name. */
  | { kind: "achievement"; id: string }
  /** A Focus came on or went off on the iPhone (`focus` empty: whichever),
   *  and what the PC did («Trabajo en el iPhone → Modo Trabajo»). */
  | { kind: "iphoneFocus"; focus: string; on: boolean; did: FocusDid }
  /** The iPhone's battery: low (red), or it started charging (green). */
  | { kind: "iphoneBattery"; percent: number; charging: boolean; low: boolean }
  /** «Oye Siri» or the Apple Watch asked the PC for an action («Siri: Pausa»);
   *  `value`: the volume it was left at. */
  | { kind: "siri"; action: SiriActionId; value: number | null }
  /** «Copiado del iPhone»: text or a picture on the PC's clipboard. */
  | { kind: "iphoneClipboard"; image: boolean }
  /** A note now waits for the iPhone's Notes (`pending` in all). */
  | { kind: "iphoneNote"; pending: number }
  /** «AirPods conectados»: the model and each bud's and the case's battery. */
  | ({ kind: "airpods" } & AirPodsSeen)
  /** «Sonido en tus AirPods»: the sound moved to the AirPods (`undo`: a tap
   *  on the island undoes it), or back to `name` (`back`). */
  | { kind: "airpodsRoute"; name: string; back: boolean; undo: boolean }
  /** «Aviso de volumen alto»: the week's estimated dose past the WHO's limit. */
  | { kind: "airpodsLoud"; percent: number; lowered: number | null }
  /** «Olvidaste los AirPods»: back at the PC, they were heard next to it. */
  | { kind: "airpodsLeft"; model: string }
  /** «Hola de nuevo»: back after a while locked, with what arrived meanwhile. */
  | ({ kind: "welcome" } & WelcomeCard)
  /** «Te quedaste en T2E5 · 31:20»: the same show started again, the player behind. */
  | { kind: "watching"; show: string; season: number | null; episode: number | null; positionMs: number }
  /** «Tu web está en localhost:5173»: a local development server came up. */
  | { kind: "devServer"; name: string; port: number; project: string | null }
  /** A development server stopped by itself (red). */
  | { kind: "devServerDown"; name: string; port: number; code: number }
  /** A build or test run ended: «✓ Listo en 1:12», «✗ 3 errores». */
  | { kind: "build"; label: string; state: DevBuildState; elapsedMs: number; errors: number; warnings: number };

/** One alert on show: `seq` changes only for a new one (it slides in); the
 *  same kind again (the volume still moving) updates it in place. */
export interface ShownHud {
  hud: Hud;
  seq: number;
  /** When it goes (ms). */
  until: number;
}

/** «Sonido en tus AirPods» stays this long: its «Deshacer» is taken until
 *  then (Rust takes it a little longer: airpods_switch.rs `UNDO_MS`). */
export const ROUTE_MS = 6000;

/** How long each one stays (ms): a little longer for what has words to read. */
export const HUD_MS: Record<Hud["kind"], number> = {
  volume: 1600,
  mic: 1800,
  bluetooth: 2400,
  output: 2000,
  lockKey: 1500,
  doNotDisturb: 1600,
  screenshot: 2000,
  copied: 1300,
  offline: 2400,
  online: 2000,
  vpn: 1800,
  mode: 1900,
  achievement: 3400,
  iphoneFocus: 2600,
  iphoneBattery: 2600,
  siri: 2200,
  iphoneClipboard: 1800,
  iphoneNote: 2200,
  airpods: 3800,
  welcome: 6500,
  airpodsRoute: ROUTE_MS,
  airpodsLoud: 5200,
  airpodsLeft: 4600,
  watching: 4200,
  devServer: 4200,
  devServerDown: 5200,
  build: 4200,
};

/** «Hola de nuevo · todo tranquilo» has less to read. */
export const WELCOME_QUIET_MS = 3200;

/** How long this one stays (ms). */
export function hudMs(h: Hud): number {
  return h.kind === "welcome" && h.quiet ? WELCOME_QUIET_MS : HUD_MS[h.kind];
}

/** How long an alert takes to leave before its time is up (the AirPods pill
 *  goes the way it came: the reverse of its entrance). */
export const HUD_LEAVE_MS = 320;

/** The ones that leave on their own (`data-leaving`, HUD_LEAVE_MS before
 *  their time): AirPodsPill.tsx, WelcomePill.tsx, AirPodsAlerts.tsx. */
const LEAVES = new Set<Hud["kind"]>(["airpods", "welcome", "airpodsRoute", "airpodsLoud", "airpodsLeft"]);

/** The same alert again (updated in place, no new entrance): the same kind,
 *  and for a device or a lock key the same one — another device, or Num Lock
 *  after Caps Lock, is another alert. */
function sameAlert(a: Hud, b: Hud): boolean {
  if (a.kind === "bluetooth" && b.kind === "bluetooth") return a.name === b.name;
  if (a.kind === "output" && b.kind === "output") return a.name === b.name;
  if (a.kind === "lockKey" && b.kind === "lockKey") return a.key === b.key;
  if (a.kind === "airpods" && b.kind === "airpods") return a.model.id === b.model.id;
  if (a.kind === "airpodsRoute" && b.kind === "airpodsRoute") return a.name === b.name && a.back === b.back;
  return a.kind === b.kind;
}

/** What shows once `incoming` arrives at `at`, with `current` on show. */
export function nextHud(current: ShownHud | null, incoming: Hud, at: number): ShownHud {
  const live = current && current.until > at ? current : null;
  // A pill that leaves the way it came is already on its way out in its
  // last moment: the update comes in anew rather than popping it back.
  const leaving = live !== null && LEAVES.has(live.hud.kind) && at >= live.until - HUD_LEAVE_MS;
  const same = live !== null && !leaving && sameAlert(live.hud, incoming);
  // The volume keeps changing: the same alert, its time starting again.
  return { hud: incoming, seq: same ? live.seq : (current?.seq ?? 0) + 1, until: at + hudMs(incoming) };
}

/** How wide the pill grows for it: a device's name needs the most room. */
export function hudWidth(h: Hud): PillWidth {
  if (h.kind === "output" || h.kind === "offline") return "lyric";
  if (h.kind === "online") return h.wifi ? "lyric" : "label";
  if (h.kind === "vpn") return h.name ? "lyric" : "label";
  if (h.kind === "watching" || h.kind === "devServer" || h.kind === "devServerDown" || h.kind === "build") return "lyric";
  if (h.kind === "achievement" || h.kind === "airpods" || h.kind === "airpodsRoute" || h.kind === "airpodsLoud" || h.kind === "airpodsLeft") return "lyric";
  if (h.kind === "welcome") return h.quiet ? "label" : "lyric";
  if (h.kind === "iphoneFocus") return h.did === "nothing" ? "label" : "lyric";
  if (h.kind === "iphoneBattery") return "label";
  if (h.kind === "siri" || h.kind === "iphoneNote") return "lyric";
  if (h.kind === "iphoneClipboard") return "label";
  if (h.kind === "mode") return "label";
  return h.kind === "copied" || h.kind === "screenshot" ? "activity" : "label";
}

/** From what Rust sends: the screenshot's path becomes its thumbnail. */
export function hudOf(e: HudEvent, thumb: (path: string) => string | null): Hud {
  return e.kind === "screenshot" ? { kind: "screenshot", thumb: thumb(e.path) } : e;
}

/** The AirPods pill's sample (`?hud=airpods`, `airpods-max`, `airpods-old`):
 *  AirPods Pro 2 with the case charging; the Max; the case heard 12 min ago. */
export function sampleAirPodsHud(kind: string): Hud {
  const lv = (percent: number, charging = false) => ({ percent, charging });
  const base: Extract<Hud, { kind: "airpods" }> = {
    kind: "airpods",
    model: { id: 0x2024, name: "AirPods Pro 2", shape: "airPodsPro" },
    left: { level: lv(90), inEar: true },
    right: { level: lv(80), inEar: true },
    case: lv(60, true),
    single: null,
    lidOpen: false,
    bothInCase: false,
    color: 0,
    ages: { left: null, right: null, case: null, single: null },
  };
  if (kind === "airpods-max") return { ...base, model: { id: 0x200a, name: "AirPods Max", shape: "headphones" }, left: null, right: null, case: null, single: lv(70) };
  if (kind === "airpods-old") return { ...base, case: lv(50), ages: { left: null, right: null, case: 12, single: null } };
  if (kind === "airpods-low") return { ...base, left: { level: lv(10), inEar: true }, right: { level: lv(20), inEar: true }, case: lv(10) };
  return base;
}

/** «Hola de nuevo»'s sample (`?hud=welcome`, `welcome-quiet`, `welcome-noname`):
 *  42 min away, three notifications, a missed call, an agent waiting, two downloads. */
export function sampleWelcomeHud(kind: string, now = Date.now()): Hud {
  const quiet = kind === "welcome-quiet";
  return {
    kind: "welcome",
    name: kind === "welcome-noname" ? null : "Jose",
    since: now - 42 * 60_000,
    until: now,
    quiet,
    summary: quiet
      ? { notifications: 0, apps: [], missedCalls: 0, agentsWaiting: 0, agentsFinished: 0, downloads: 0 }
      : { notifications: 3, apps: ["WhatsApp", "Discord"], missedCalls: 1, agentsWaiting: 1, agentsFinished: 0, downloads: 2 },
  };
}

/** «Sonido en tus AirPods» on show and still undoable at `at` (a tap on
 *  the island then undoes instead of opening the panel). */
export function undoableRoute(shown: ShownHud | null, at: number): boolean {
  return !!shown && shown.hud.kind === "airpodsRoute" && shown.hud.undo && shown.until > at;
}

/** A sample of each, for the browser preview
 *  (`?hud=volume|mute|mic|bt|output|caps|num|dnd|shot|copied|offline|online|vpn|vpnoff|airpods`,
 *  the iPhone's: `focus|focusdnd|focusoff|iphonelow|iphonecharging|siri|sirivolume|iphoneclip|iphoneclipimage|iphonenote`, and the
 *  smarter AirPods': `route|routeback|loud|loudlow|left`). */
export function sampleHud(name: string | null, thumb: string | null = null): Hud | null {
  switch (name) {
    case "volume":
      return { kind: "volume", volume: 64, muted: false };
    case "mute":
      return { kind: "volume", volume: 64, muted: true };
    case "mic":
      return { kind: "mic", muted: true };
    case "bt":
      return { kind: "bluetooth", name: "AirPods Pro", connected: true };
    case "output":
      return { kind: "output", name: "AirPods Pro" };
    case "caps":
      return { kind: "lockKey", key: "caps", on: true };
    case "num":
      return { kind: "lockKey", key: "num", on: false };
    case "dnd":
      return { kind: "doNotDisturb", on: true };
    case "shot":
      return { kind: "screenshot", thumb };
    case "copied":
      return { kind: "copied" };
    case "offline":
      return { kind: "offline" };
    case "online":
      return { kind: "online", wifi: "MOVISTAR_8C21" };
    case "vpn":
      return { kind: "vpn", on: true, name: "Trabajo" };
    case "vpnoff":
      return { kind: "vpn", on: false, name: "Trabajo" };
    case "focus":
      return { kind: "iphoneFocus", focus: "Trabajo", on: true, did: "work" };
    case "focusdnd":
      return { kind: "iphoneFocus", focus: "Dormir", on: true, did: "dnd" };
    case "focusoff":
      return { kind: "iphoneFocus", focus: "Trabajo", on: false, did: "back" };
    case "iphonelow":
      return { kind: "iphoneBattery", percent: 18, charging: false, low: true };
    case "iphonecharging":
      return { kind: "iphoneBattery", percent: 46, charging: true, low: false };
    case "route":
      return { kind: "airpodsRoute", name: "AirPods Pro de Jose", back: false, undo: true };
    case "routeback":
      return { kind: "airpodsRoute", name: "Altavoces (Realtek(R) Audio)", back: true, undo: false };
    case "loud":
      return { kind: "airpodsLoud", percent: 104, lowered: null };
    case "loudlow":
      return { kind: "airpodsLoud", percent: 104, lowered: 38 };
    case "left":
      return { kind: "airpodsLeft", model: "AirPods Pro 2" };
    case "siri":
      return { kind: "siri", action: "pause", value: null };
    case "sirivolume":
      return { kind: "siri", action: "volumeSet", value: 40 };
    case "iphoneclip":
      return { kind: "iphoneClipboard", image: false };
    case "iphoneclipimage":
      return { kind: "iphoneClipboard", image: true };
    case "iphonenote":
      return { kind: "iphoneNote", pending: 2 };
    case "airpods":
    case "airpods-max":
    case "airpods-old":
    case "airpods-low":
      return sampleAirPodsHud(name);
    case "welcome":
    case "welcome-quiet":
    case "welcome-noname":
      return sampleWelcomeHud(name);
    // «Te quedaste en T2E5 · 31:20»; `watching-film`: a film (no episode).
    case "watching":
      return { kind: "watching", show: "Stranger Things", season: 2, episode: 5, positionMs: 31 * 60_000 + 20_000 };
    case "watching-film":
      return { kind: "watching", show: "Dune: Parte dos", season: null, episode: null, positionMs: 81 * 60_000 + 4_000 };
    // «Para programar»: a server up or down, a build that ended.
    case "dev-server":
      return { kind: "devServer", name: "vite", port: 5173, project: "tienda" };
    case "dev-down":
      return { kind: "devServerDown", name: "next", port: 3000, code: 1 };
    case "build-ok":
      return { kind: "build", label: "cargo (astra)", state: "ok", elapsedMs: 72_000, errors: 0, warnings: 2 };
    case "build-failed":
      return { kind: "build", label: "cargo (astra)", state: "failed", elapsedMs: 41_000, errors: 3, warnings: 0 };
    case "mode":
      return { kind: "mode", mode: "game" };
    case "achievement":
      return { kind: "achievement", id: "firstAgent" };
    case "build-ended":
      return { kind: "build", label: "npm run build", state: "ended", elapsedMs: 18_000, errors: 0, warnings: 0 };
    default:
      return null;
  }
}

export interface HudStore {
  current: Accessor<ShownHud | null>;
  show(h: Hud): void;
  /** Gone at once (the panel opened). */
  clear(): void;
  /** Kept on show for ever (the browser preview). */
  pin(h: Hud): void;
}

/** `allowed`: whether one may show now (not with the panel open, only in
 *  notch and island modes). */
export function createHudStore(allowed: () => boolean, thumb: (path: string) => string | null): HudStore {
  const [current, setCurrent] = createSignal<ShownHud | null>(null);
  let timer = 0;
  let pinned = false;
  const clear = () => {
    if (pinned) return;
    window.clearTimeout(timer);
    setCurrent(null);
  };
  const show = (h: Hud) => {
    if (pinned || !allowed()) return;
    const at = Date.now();
    const next = nextHud(current(), h, at);
    setCurrent(next);
    window.clearTimeout(timer);
    timer = window.setTimeout(() => setCurrent(null), next.until - at);
  };
  const unlisten = on<HudEvent>("astra://hud", (e) => show(hudOf(e, thumb)));
  onCleanup(() => {
    window.clearTimeout(timer);
    void unlisten.then((f) => f());
  });
  return {
    current,
    show,
    clear,
    pin(h) {
      pinned = true;
      setCurrent({ hud: h, seq: 1, until: Number.POSITIVE_INFINITY });
    },
  };
}
