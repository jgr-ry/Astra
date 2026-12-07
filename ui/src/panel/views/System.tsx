// The machine at a glance: CPU (with its last minute), memory, battery, disk,
// and the iPhone's battery when its Shortcut tells it (state/iphone.ts).
// Sampled once a second (every 3 s while saving battery), only while this view
// is on screen. The CPU line outlives the page (it is built again each time it
// opens): back within a minute, it goes on from where it was.

import { createEffect, createSignal, For, onCleanup, Show, untrack, type Accessor, type JSX } from "solid-js";
import { IS_TAURI, systemBridge, type IphoneBattery, type SystemSample } from "../../shared/bridge";
import { SAY_AGE_MS } from "../../state/iphone";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import "./system.css";

const HISTORY = 40;
/** Away from the page longer than this, the CPU line starts again (an old one
 *  would join across the gap as if it were the last seconds). */
export const KEEP_HISTORY_MS = 60_000;

/** The CPU line to start the page with: the one it had, if it is recent. */
export function keptHistory(h: number[], lastAt: number, now: number): number[] {
  return now - lastAt <= KEEP_HISTORY_MS ? h : [];
}

interface CpuLine {
  values: Accessor<number[]>;
  set: (f: (h: number[]) => number[]) => void;
  /** When the last value came (ms). */
  at: number;
}

export function systemView(catalog: Catalog, open: Accessor<boolean>, saving: Accessor<boolean>, iphone: Accessor<IphoneBattery | null> = () => null): ViewSpec {
  const [values, set] = createSignal<number[]>([]);
  const line: CpuLine = { values, set, at: 0 };
  return {
    id: "system",
    // One more row for the iPhone's battery, when there is one.
    get size() {
      return { width: 440, height: iphone() ? 192 : 150 };
    },
    render: () => <SystemPanel catalog={catalog} open={open} saving={saving} line={line} iphone={iphone} />,
  };
}

function demo(prev: SystemSample | null): SystemSample {
  const cpu = Math.max(2, Math.min(96, (prev?.cpu ?? 18) + (Math.random() - 0.5) * 14));
  return { cpu, memoryUsed: 11.2 * 1024 ** 3, memoryTotal: 32 * 1024 ** 3, battery: 76, charging: true, diskFree: 312 * 1024 ** 3, diskTotal: 931 * 1024 ** 3 };
}

function SystemPanel(props: { catalog: Catalog; open: Accessor<boolean>; saving: Accessor<boolean>; line: CpuLine; iphone: Accessor<IphoneBattery | null> }): JSX.Element {
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string>) => c.t(`system.${k}`, a);
  const [sample, setSample] = createSignal<SystemSample | null>(null);
  const line = props.line;
  const cpu = line.values;
  line.set((h) => keptHistory(h, line.at, Date.now()));

  const take = async () => {
    const s = IS_TAURI ? await systemBridge.sample() : demo(sample());
    if (!s) return;
    setSample(s);
    if (s.cpu !== null) {
      line.at = Date.now();
      line.set((h) => [...h, s.cpu!].slice(-HISTORY));
    }
  };

  createEffect(() => {
    if (!props.open()) return;
    // Untracked: the preview's sample reads `sample()`, and setting what the
    // effect read would run it again at once, without end.
    void untrack(take);
    const timer = window.setInterval(() => void take(), props.saving() ? 3000 : 1000);
    onCleanup(() => window.clearInterval(timer));
  });

  const spark = () => {
    const h = cpu();
    if (h.length < 2) return "";
    const step = 120 / (HISTORY - 1);
    const x0 = 120 - (h.length - 1) * step;
    return h.map((v, i) => `${i ? "L" : "M"}${(x0 + i * step).toFixed(1)} ${(34 - (v / 100) * 32).toFixed(1)}`).join("");
  };

  const mem = () => {
    const s = sample();
    return s && s.memoryTotal ? s.memoryUsed / s.memoryTotal : 0;
  };
  const disk = () => {
    const s = sample();
    return s && s.diskTotal ? 1 - s.diskFree / s.diskTotal : 0;
  };

  return (
    <div class="sys">
      <div class="sys-cpu">
        <div class="sys-label">{t("cpu")}</div>
        <div class="sys-big" aria-live="off">{sample()?.cpu != null ? c.percent(sample()!.cpu!) : "—"}</div>
        <svg class="sys-spark" viewBox="0 0 120 36" preserveAspectRatio="none" aria-hidden="true">
          <path d={spark()} />
        </svg>
      </div>
      <div class="sys-rows">
        <For
          each={[
            { k: "memory", v: mem, text: () => (sample() ? t("of", { a: c.bytes(sample()!.memoryUsed), b: c.bytes(sample()!.memoryTotal) }) : "—") },
            { k: "disk", v: disk, text: () => (sample() ? t("free", { a: c.bytes(sample()!.diskFree) }) : "—") },
          ]}
        >
          {(r) => (
            <div class="sys-row">
              <div class="sys-row-head">
                <span class="sys-label">{t(r.k)}</span>
                <span class="sys-value">{r.text()}</span>
              </div>
              <div class="sys-bar" data-high={r.v() > 0.85 ? "" : undefined}>
                <div style={{ transform: `scaleX(${r.v()})` }} />
              </div>
            </div>
          )}
        </For>
        <Show when={sample()?.battery != null}>
          <div class="sys-row">
            <div class="sys-row-head">
              <span class="sys-label">{t("battery")}</span>
              <span class="sys-value">
                {sample()!.charging ? t("batteryCharging", { level: c.percent(sample()!.battery!) }) : c.percent(sample()!.battery!)}
              </span>
            </div>
            <div class="sys-bar" data-low={sample()!.battery! < 20 ? "" : undefined}>
              <div style={{ transform: `scaleX(${sample()!.battery! / 100})` }} />
            </div>
          </div>
        </Show>
        <Show when={props.iphone()}>
          {(b) => (
            <div class="sys-row sys-iphone">
              <div class="sys-row-head">
                <span class="sys-label">{t("iphone")}</span>
                <span class="sys-value">
                  {b().charging ? t("batteryCharging", { level: c.percent(b().percent) }) : c.percent(b().percent)}
                  <Show when={Date.now() - b().at > SAY_AGE_MS}>
                    <span class="sys-ago"> · {c.ago(b().at, Date.now(), "short")}</span>
                  </Show>
                </span>
              </div>
              <div class="sys-bar" data-low={b().percent < 20 && !b().charging ? "" : undefined} data-charging={b().charging ? "" : undefined}>
                <div style={{ transform: `scaleX(${b().percent / 100})` }} />
              </div>
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}
