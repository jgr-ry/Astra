// The smart home (crates/astra-app/src/smart_home.rs): Home Assistant's
// tiles for the island's Casa page (`astra://home`, live over Home
// Assistant's WebSocket, polled every 10 s when it is down) and alerts from
// the sensors the user chose (`astra://home-alert`: a door opened, the
// doorbell, with the first chosen camera's picture a moment later).
//
// A tap answers at once (optimistic) and Home Assistant's own state follows.
//
// In a plain browser `?home` fakes a house; `?home=alert` (a door) and
// `?home=doorbell` also show an alert card; `?home=polling`, `?home=error`.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { homeBridge, IS_TAURI, on, type HomeAction, type HomeAlert, type HomeEntity, type HomeStatus, type HomeTile } from "../shared/bridge";

export interface HomeStore {
  status: Accessor<HomeStatus | null>;
  /** The tiles as shown (with a tap's answer before Home Assistant's). */
  tiles: Accessor<HomeTile[]>;
  alert: Accessor<HomeAlert | null>;
  clearAlert(): void;
  act(tile: HomeTile, action: HomeAction, value?: number): void;
  /** A tap failed: why (`home.error.<code>`), for a moment. */
  failed: Accessor<string | null>;
}

/** What a tap on the tile does (null: nothing, it only shows). */
export function tapAction(t: HomeTile): HomeAction | null {
  if (!t.available) return null;
  switch (t.kind) {
    case "scene":
    case "script":
      return "run";
    case "camera":
      return null;
    default:
      return "toggle";
  }
}

/** The tile as it will be after `action`, before Home Assistant says so. */
export function optimistic(t: HomeTile, action: HomeAction, value?: number): HomeTile {
  switch (action) {
    case "toggle":
      return t.on === null ? t : { ...t, on: !t.on, brightness: t.on ? null : t.brightness, state: t.on ? "off" : "on" };
    case "on":
    case "open":
      return t.on === null ? t : { ...t, on: true };
    case "off":
    case "close":
      return t.on === null ? t : { ...t, on: false, brightness: null };
    case "brightness": {
      const b = Math.max(0, Math.min(100, Math.round(value ?? 0)));
      return b === 0 ? { ...t, on: false, brightness: null } : { ...t, on: true, brightness: b };
    }
    case "warmer":
    case "cooler":
      return t.targetTemp === null ? t : { ...t, targetTemp: Math.round((t.targetTemp + (action === "warmer" ? 0.5 : -0.5)) * 2) / 2 };
    default:
      return t;
  }
}

/** An alert's next state: an update of the card on show adds its picture;
 *  an update of a card already gone is not a new card. */
export function nextAlert(current: HomeAlert | null, incoming: HomeAlert): { alert: HomeAlert | null; isNew: boolean } {
  if (incoming.update) return { alert: current && current.id === incoming.id ? incoming : current, isNew: false };
  return { alert: incoming, isNew: true };
}

/** A temperature as the user reads it ("19,5°"). */
export function degrees(n: number, locale: string): string {
  return `${n.toLocaleString(locale, { maximumFractionDigits: 1 })}°`;
}

/** What a tile says under its name: `t` is the catalogue's `home.state.*`. */
export function tileStateText(tile: HomeTile, t: (k: string, a?: Record<string, string | number>) => string, locale: string): string {
  if (!tile.available) return t("unavailable");
  switch (tile.kind) {
    case "light":
      return tile.on ? (tile.brightness !== null ? t("onAt", { value: tile.brightness }) : t("lightOn")) : t("lightOff");
    case "switch":
    case "fan":
      return tile.on ? t("on") : t("off");
    case "cover":
      if (tile.state === "opening" || tile.state === "closing") return t(tile.state);
      return tile.on ? (tile.position !== null && tile.position < 100 ? t("openAt", { value: tile.position }) : t("open")) : t("closed");
    case "climate":
      // The temperature asked for is beside the − and + (the tile's top).
      if (tile.currentTemp !== null) return t("now", { value: degrees(tile.currentTemp, locale) });
      return tile.on ? t("on") : t("off");
    case "scene":
      return t("scene");
    case "script":
      return tile.state === "on" ? t("running") : t("script");
    case "camera":
      return t("camera");
  }
}

/** What the palette offers for each tile: the change it would make
 *  ("Encender Luz salón" when it is off), a scene or script to run, a cover
 *  to open or close. Labels from `home.palette.*`. */
export function homePaletteItems(tiles: HomeTile[], t: (k: string, a?: Record<string, string>) => string): { id: string; label: string; tile: HomeTile; action: HomeAction }[] {
  const out: { id: string; label: string; tile: HomeTile; action: HomeAction }[] = [];
  for (const tile of tiles) {
    if (!tile.available) continue;
    const name = { name: tile.name };
    const add = (action: HomeAction, key: string) => out.push({ id: `home-${action}-${tile.id}`, label: t(key, name), tile, action });
    switch (tile.kind) {
      case "light":
      case "switch":
      case "fan":
      case "climate":
        // The change it would make first; the other one too, further down.
        if (tile.on) add("off", "turnOff");
        else add("on", "turnOn");
        if (tile.on) add("on", "turnOn");
        else add("off", "turnOff");
        break;
      case "cover":
        add(tile.on ? "close" : "open", tile.on ? "close" : "open");
        break;
      case "scene":
        add("run", "scene");
        break;
      case "script":
        add("run", "script");
        break;
      case "camera":
        break;
    }
  }
  return out;
}

// Settings › Casa's picker.

/** Matches what was typed: every word in the name or the id (accents aside). */
export function entityMatches(e: HomeEntity, query: string): boolean {
  const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
  const hay = fold(`${e.name} ${e.id}`);
  return fold(query)
    .split(/\s+/)
    .filter(Boolean)
    .every((w) => hay.includes(w));
}

/** The chosen list with `id` switched on (at the end, while there is room) or off. */
export function choose(list: string[], id: string, onOff: boolean, max: number): string[] {
  if (!onOff) return list.filter((x) => x !== id);
  if (list.includes(id) || list.length >= max) return list;
  return [...list, id];
}

/** `id` moved one place up (-1) or down (+1). */
export function moveChosen(list: string[], id: string, by: -1 | 1): string[] {
  const i = list.indexOf(id);
  const j = i + by;
  if (i < 0 || j < 0 || j >= list.length) return list;
  const out = [...list];
  [out[i], out[j]] = [out[j], out[i]];
  return out;
}

const tile = (t: Partial<HomeTile> & Pick<HomeTile, "id" | "kind" | "name">): HomeTile => ({
  state: "on",
  on: null,
  available: true,
  dimmable: false,
  brightness: null,
  position: null,
  currentTemp: null,
  targetTemp: null,
  plug: false,
  ...t,
});

/** A house for the browser preview (and the tests). */
export function sampleStatus(kind: string | null): HomeStatus | null {
  if (kind === null) return null;
  return {
    on: true,
    configured: true,
    url: "http://homeassistant.local:8123",
    link: kind === "polling" ? "polling" : kind === "error" ? "error" : "live",
    error: kind === "error" ? "network" : null,
    version: "2026.11.3",
    tiles: [
      tile({ id: "light.salon", kind: "light", name: "Luz salón", on: true, dimmable: true, brightness: 60 }),
      tile({ id: "light.cocina", kind: "light", name: "Cocina", on: false, state: "off", dimmable: true }),
      tile({ id: "switch.enchufe_tele", kind: "switch", name: "Enchufe tele", on: true, plug: true }),
      tile({ id: "climate.termostato", kind: "climate", name: "Termostato", on: true, state: "heat", currentTemp: 19.5, targetTemp: 21 }),
      tile({ id: "cover.persiana", kind: "cover", name: "Persiana", on: true, state: "open", position: 62 }),
      tile({ id: "scene.noche", kind: "scene", name: "Noche", state: "2026-12-04T22:00:00+00:00" }),
      tile({ id: "script.regar", kind: "script", name: "Regar plantas", state: "off" }),
      tile({ id: "camera.puerta", kind: "camera", name: "Cámara puerta", state: "idle" }),
    ],
  };
}

/** A camera's picture for the preview: a porch drawn in SVG. */
export const SAMPLE_SNAPSHOT =
  "data:image/svg+xml;utf8," +
  encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3b4a63"/><stop offset="1" stop-color="#1c2230"/></linearGradient></defs><rect width="320" height="180" fill="url(#s)"/><rect x="0" y="128" width="320" height="52" fill="#2a2f38"/><rect x="118" y="40" width="84" height="110" rx="3" fill="#6b4b33"/><circle cx="188" cy="98" r="3.5" fill="#d8b25a"/><rect x="214" y="58" width="40" height="40" rx="2" fill="#f2c46b" opacity=".75"/><circle cx="76" cy="96" r="13" fill="#c9ced8"/><rect x="62" y="110" width="28" height="44" rx="10" fill="#8aa0c8"/><text x="160" y="18" text-anchor="middle" font-family="monospace" font-size="11" fill="#ffffffaa">10:42:07</text></svg>`,
  );

export function sampleAlert(kind: string | null): HomeAlert | null {
  if (kind === "alert") return { id: 1, update: false, entity: "binary_sensor.puerta_entrada", name: "Puerta de entrada", kind: "door", snapshot: SAMPLE_SNAPSHOT };
  if (kind === "doorbell") return { id: 1, update: false, entity: "event.timbre", name: "Timbre", kind: "doorbell", snapshot: SAMPLE_SNAPSHOT };
  return null;
}

export function createHomeStore(onAlert: () => void): HomeStore {
  const [status, setStatus] = createSignal<HomeStatus | null>(null);
  const [alert, setAlert] = createSignal<HomeAlert | null>(null);
  // A tap's answer, until Home Assistant's own state arrives (or 4 s pass).
  const [pending, setPending] = createSignal<Record<string, HomeTile>>({});
  const [failed, setFailed] = createSignal<string | null>(null);
  const timers = new Map<string, number>();
  let failedTimer = 0;

  const offStatus = on<HomeStatus>("astra://home", (s) => {
    setStatus(s);
    setPending({});
  });
  const offAlert = on<HomeAlert>("astra://home-alert", (a) => {
    const next = nextAlert(alert(), a);
    setAlert(next.alert);
    if (next.isNew) onAlert();
  });
  onCleanup(() => {
    void offStatus.then((f) => f());
    void offAlert.then((f) => f());
    for (const t of timers.values()) window.clearTimeout(t);
    window.clearTimeout(failedTimer);
  });
  void homeBridge.status().then((s) => s && setStatus(s));

  if (!IS_TAURI) {
    const q = new URLSearchParams(location.search);
    if (q.has("home")) {
      const kind = q.get("home") || "house";
      setStatus(sampleStatus(kind));
      const a = sampleAlert(kind);
      if (a) {
        setAlert(a);
        queueMicrotask(onAlert);
      }
    }
  }

  const tiles = () => {
    const p = pending();
    return (status()?.tiles ?? []).map((t) => p[t.id] ?? t);
  };

  return {
    status,
    tiles,
    alert,
    clearAlert: () => setAlert(null),
    failed,
    act(t, action, value) {
      const shown = pending()[t.id] ?? t;
      setPending((p) => ({ ...p, [t.id]: optimistic(shown, action, value) }));
      window.clearTimeout(timers.get(t.id));
      timers.set(
        t.id,
        window.setTimeout(() => {
          setPending((p) => {
            const { [t.id]: _gone, ...rest } = p;
            return rest;
          });
        }, 4000),
      );
      if (!IS_TAURI) return;
      void homeBridge.act(t.id, action, value).then((r) => {
        if (r.ok) return;
        setPending((p) => {
          const { [t.id]: _gone, ...rest } = p;
          return rest;
        });
        setFailed(r.error);
        window.clearTimeout(failedTimer);
        failedTimer = window.setTimeout(() => setFailed(null), 3000);
      });
    },
  };
}
