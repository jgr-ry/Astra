// Every alert of the island has its own switch (Settings › Arriba): the
// quick ones there already (volume, Bluetooth, Caps Lock…), and here the
// rest — the iPhone's, the AirPods', «Hola de nuevo», «Te quedaste en…»,
// Programación's, a mode switched, an achievement. Each is also behind its
// own feature (iPhone, AirPods…): both must be on. «▶» shows its sample in
// the island now, whatever the switch (crates/astra-app quick.rs `quick_try`).

import { createSignal, For, type JSX } from "solid-js";
import { DEFAULT_QUICK, IS_TAURI, quickBridge, type QuickAlerts } from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { Group, Row, Toggle } from "./controls";
import type { SettingsStore } from "./store";

type Key = keyof QuickAlerts;

/** One row: the switch, the words' key and the island's sample (ui/src/state/hud.ts `sampleHud`). */
interface AlertRow {
  id: Key;
  sample: string;
}

const GROUPS: { title: string; rows: AlertRow[] }[] = [
  {
    title: "iphone",
    rows: [
      { id: "iphoneFocus", sample: "focus" },
      { id: "iphoneBattery", sample: "iphonelow" },
      { id: "siri", sample: "siri" },
      { id: "iphoneClipboard", sample: "iphoneclip" },
      { id: "iphoneNote", sample: "iphonenote" },
    ],
  },
  {
    title: "airpods",
    rows: [
      { id: "airpods", sample: "airpods" },
      { id: "airpodsRoute", sample: "route" },
      { id: "airpodsLoud", sample: "loud" },
      { id: "airpodsLeft", sample: "left" },
    ],
  },
  {
    title: "more",
    rows: [
      { id: "welcome", sample: "welcome" },
      { id: "watching", sample: "watching" },
      { id: "mode", sample: "mode" },
      { id: "achievement", sample: "achievement" },
      { id: "devServer", sample: "dev-server" },
      { id: "devServerDown", sample: "dev-down" },
      { id: "build", sample: "build-ok" },
    ],
  },
];

/** «▶»: the alert's sample in the island now (a short pop when pressed). */
export function TryButton(props: { sample: string; label: string }): JSX.Element {
  const [shown, setShown] = createSignal(false);
  return (
    <button
      type="button"
      class="try-alert"
      data-shown={shown() ? "" : undefined}
      aria-label={props.label}
      title={props.label}
      disabled={!IS_TAURI}
      onClick={() => {
        void quickBridge.try(props.sample);
        setShown(true);
        window.setTimeout(() => setShown(false), 600);
      }}
    >
      <svg viewBox="0 0 16 16" aria-hidden="true">
        <path d="M5 3.2v9.6L12.6 8z" />
      </svg>
    </button>
  );
}

export function IslandAlertsGroups(props: { store: SettingsStore }): JSX.Element {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.drop.alert.${k}`, a);
  const quick = (): QuickAlerts => ({ ...DEFAULT_QUICK, ...props.store.snap()?.general.quick });
  const set = (patch: Partial<QuickAlerts>) => void props.store.update("general", { quick: { ...quick(), ...patch } });
  return (
    <For each={GROUPS}>
      {(g) => (
        <Group
          title={t(`group.${g.title}`)}
          fold="closed"
          summary={props.store.catalog().t("settings.inUse", { on: String(g.rows.filter((r) => quick()[r.id] !== false).length), total: String(g.rows.length) })}
          note={g.title === "more" ? t("note") : undefined}>
          <For each={g.rows}>
            {(r) => (
              <Row label={t(`${r.id}.label`)} description={t(`${r.id}.hint`)}>
                <span class="try-row">
                  <TryButton sample={r.sample} label={t("try", { name: t(`${r.id}.label`) })} />
                  <Toggle label={t(`${r.id}.label`)} checked={quick()[r.id] !== false} onChange={(v) => set({ [r.id]: v })} />
                </span>
              </Row>
            )}
          </For>
        </Group>
      )}
    </For>
  );
}
