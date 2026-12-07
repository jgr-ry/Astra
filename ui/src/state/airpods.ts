// AirPods as on the iPhone (crates/astra-app/src/airpods.rs): when their
// case opens near the PC, or they connect, a card with each bud's and the
// case's battery (`astra://airpods`); updates of the card on show change it
// in place.
//
// In a plain browser `?airpods` fakes AirPods Pro with the case charging;
// `?airpods=max`, `?airpods=gen3`, `?airpods=beats`, `?airpods=low`, `?airpods=old`
// (the case heard 12 minutes ago, a bud in the case charging).

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, type AirPodsCard, type AirPodsSeen } from "../shared/bridge";

export interface AirPodsStore {
  card: Accessor<AirPodsCard | null>;
  clear(): void;
}

/** What comes next on show: an update of the card on show changes it; an
 *  update of another one (gone already) is not a new card. */
export function nextCard(current: AirPodsCard | null, incoming: AirPodsCard): { card: AirPodsCard | null; isNew: boolean } {
  if (incoming.update) return current && current.id === incoming.id ? { card: incoming, isNew: false } : { card: current, isNew: false };
  return { card: incoming, isNew: true };
}

export interface Battery {
  id: "left" | "right" | "case" | "single";
  percent: number | null;
  charging: boolean;
  /** Heard this many minutes ago (kept from before); null: now. */
  age: number | null;
}

/** The batteries to draw, in order: left, right, case — or the one battery
 *  of headphones. Unknown ones stay (drawn empty) so the layout keeps still;
 *  one heard a while ago keeps its age («hace 5 min»). */
export function batteriesOf(c: AirPodsSeen): Battery[] {
  const age = (id: Battery["id"]) => c.ages?.[id] ?? null;
  if (c.single || (!c.left && !c.right)) return [{ id: "single", percent: c.single?.percent ?? null, charging: c.single?.charging ?? false, age: age("single") }];
  const b = (id: "left" | "right" | "case", l: { percent: number; charging: boolean } | null | undefined): Battery => ({ id, percent: l?.percent ?? null, charging: l?.charging ?? false, age: age(id) });
  return [b("left", c.left?.level), b("right", c.right?.level), b("case", c.case)];
}

const level = (percent: number, charging = false) => ({ percent, charging });

export function sampleCard(kind: string | null): AirPodsCard | null {
  const base: AirPodsCard = {
    id: 1,
    update: false,
    model: { id: 0x2014, name: "AirPods Pro 2", shape: "airPodsPro" },
    left: { level: level(100, true), inEar: false },
    right: { level: level(90, true), inEar: false },
    case: level(60, true),
    single: null,
    lidOpen: true,
    bothInCase: true,
    color: 0,
  };
  switch (kind) {
    case null:
      return null;
    case "max":
      return { ...base, model: { id: 0x200a, name: "AirPods Max", shape: "headphones" }, left: null, right: null, case: null, single: level(70), lidOpen: false };
    case "gen3":
      return { ...base, model: { id: 0x2013, name: "AirPods (3.ª gen.)", shape: "airPods" }, left: { level: level(80), inEar: true }, right: { level: null, inEar: false }, case: level(40) };
    case "beats":
      return { ...base, model: { id: 0x2012, name: "Beats Fit Pro", shape: "beats" }, case: level(100) };
    case "low":
      return { ...base, left: { level: level(10), inEar: false }, right: { level: level(20), inEar: false }, case: level(10) };
    case "old":
      return {
        ...base,
        left: { level: level(70), inEar: true },
        right: { level: level(100, true), inEar: false },
        case: level(50),
        lidOpen: false,
        bothInCase: false,
        ages: { left: null, right: null, case: 12, single: null },
      };
    default:
      return base;
  }
}

export function createAirPodsStore(onShow: () => void): AirPodsStore {
  const [card, setCard] = createSignal<AirPodsCard | null>(null);
  const off = on<AirPodsCard>("astra://airpods", (c) => {
    const next = nextCard(card(), c);
    setCard(next.card);
    if (next.isNew) onShow();
  });
  onCleanup(() => void off.then((f) => f()));
  if (!IS_TAURI) {
    const q = new URLSearchParams(location.search);
    const fake = q.has("airpods") ? sampleCard(q.get("airpods") || "pro") : null;
    if (fake) {
      setCard(fake);
      queueMicrotask(onShow);
    }
  }
  return { card, clear: () => setCard(null) };
}
