// The iPhone's battery as its Shortcuts told it (crates/astra-app/src/iphone.rs,
// `astra://iphone`): a row on the System page, and — low and not charging,
// told in the last two hours — the closed island's device-battery item,
// beside the Bluetooth devices low on battery.
//
// In a plain browser `?iphone` fakes 64 % charging; `?iphone=low` 15 %.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { iphoneBridge, IS_TAURI, on, type FocusRule, type IphoneBattery, type IphoneStatus, type LowDevice } from "../shared/bridge";

/** Older than this, it no longer shows in the closed island (Rust: `BATTERY_FRESH_MS`). */
export const ISLAND_FRESH_MS = 2 * 60 * 60 * 1000;
/** Older than this, a reading shows its age ("hace 40 minutos"). */
export const SAY_AGE_MS = 15 * 60 * 1000;

export interface IphoneStore {
  battery: Accessor<IphoneBattery | null>;
}

/** The iPhone as a device low on battery, for the closed island: at or
 *  under `threshold`, not charging, and recent. */
export function iphoneLow(b: IphoneBattery | null, threshold: number, now: number, name = "iPhone"): LowDevice | null {
  if (!b || b.charging || b.percent > threshold || now - b.at > ISLAND_FRESH_MS) return null;
  return { name, percent: b.percent };
}

/** The lowest of the devices low on battery (the island shows one). */
export function lowest(list: (LowDevice | null | undefined)[]): LowDevice | null {
  return list.reduce<LowDevice | null>((low, d) => (d && (!low || d.percent < low.percent) ? d : low), null);
}

/** At most this many Focus rules (crates/astra-core/src/iphone.rs `MAX_RULES`). */
export const MAX_RULES = 12;

/** The same Focus name (case, accents and spaces aside), as Rust matches them. */
export function sameFocus(a: string, b: string): boolean {
  const fold = (s: string) =>
    s
      .trim()
      .toLowerCase()
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/\s+/g, " ");
  return fold(a) === fold(b);
}

/** Settings' table with `rule` added: the same list back (unchanged) if its
 *  name is empty, already there, or the table is full. */
export function withRule(rules: FocusRule[], rule: FocusRule): FocusRule[] {
  const name = rule.name.trim().slice(0, 40);
  if (!name || rules.length >= MAX_RULES || rules.some((r) => sameFocus(r.name, name))) return rules;
  return [...rules, { name, action: rule.action }];
}

export function sampleBattery(kind: string | null, now = Date.now()): IphoneBattery | null {
  if (kind === null) return null;
  return kind === "low" ? { percent: 15, charging: false, at: now - 3 * 60_000 } : { percent: 64, charging: true, at: now - 40 * 60_000 };
}

export function createIphoneStore(): IphoneStore {
  const [battery, setBattery] = createSignal<IphoneBattery | null>(null);
  const follow = (s: IphoneStatus | null) => s && setBattery(s.battery);
  const off = on<IphoneStatus>("astra://iphone", follow);
  void iphoneBridge.status().then(follow);
  onCleanup(() => void off.then((f) => f()));
  if (!IS_TAURI) {
    const q = new URLSearchParams(location.search);
    if (q.has("iphone")) setBattery(sampleBattery(q.get("iphone") || "charging"));
  }
  return { battery };
}
