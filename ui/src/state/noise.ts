// The AirPods' listening mode (crates/astra-app airpods.rs, experimental):
// «Cancelación de ruido», «Transparencia», «Adaptativo», «Desactivado», for
// the Sound page and the palette — only where ASTRA can talk to the AirPods
// (Linux; Windows offers no way without a driver) and once they said their
// mode (`astra://airpods-noise`). A tap shows the new mode at once; the
// AirPods' echo (or its absence) settles it.
//
// In a plain browser `?noise` fakes AirPods Pro 2 in noise cancellation.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { airpodsBridge, IS_TAURI, on, type NoiseMode, type NoiseStatus } from "../shared/bridge";

export interface NoiseStore {
  /** The status while it can be used (on, connected, modes known); else null. */
  ready: Accessor<NoiseStatus | null>;
  refresh(): Promise<void>;
  set(mode: NoiseMode): Promise<boolean>;
}

/** The modes in the order an iPhone shows them. */
export const NOISE_ORDER: NoiseMode[] = ["off", "transparency", "adaptive", "anc"];

/** Whether the status offers a choice now. */
export function usable(s: NoiseStatus | null): s is NoiseStatus {
  return !!s && s.supported && s.on && !!s.device && s.modes.length > 1;
}

/** The modes to show, in order. */
export function shownModes(s: NoiseStatus): NoiseMode[] {
  return NOISE_ORDER.filter((m) => s.modes.includes(m));
}

export function sampleNoise(): NoiseStatus {
  return { supported: true, on: true, device: "AirPods Pro de Jose", mode: "anc", modes: ["off", "anc", "transparency", "adaptive"] };
}

export function createNoiseStore(enabled: Accessor<boolean>): NoiseStore {
  const preview = !IS_TAURI && /[?&]noise\b/.test(location.search);
  const [status, setStatus] = createSignal<NoiseStatus | null>(preview ? sampleNoise() : null);
  const off = on<NoiseStatus>("astra://airpods-noise", (s) => setStatus(s));
  onCleanup(() => void off.then((f) => f()));
  const refresh = async () => {
    if (preview || !enabled()) return;
    const s = await airpodsBridge.noise();
    if (s) setStatus(s);
  };
  const set = async (mode: NoiseMode) => {
    const s = status();
    if (!usable(s) || !s.modes.includes(mode)) return false;
    setStatus({ ...s, mode });
    if (preview) return true;
    const r = await airpodsBridge.setNoise(mode);
    if (!r.ok) void refresh();
    return r.ok;
  };
  return { ready: () => (enabled() && usable(status()) ? status() : null), refresh, set };
}
