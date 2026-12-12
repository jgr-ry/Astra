// «Programación» (Settings › Agentes de código): «Tus servidores» and
// «Compilaciones y tests» on the island (crates/astra-app/src/dev.rs), each
// off until switched on; how long a build must run before it shows; and
// `astra run`, with «Añadir a la terminal» (the helper's folder on the
// user's own PATH, only when pressed).

import { createResource, createSignal, Show, type JSX } from "solid-js";
import { DEFAULT_DEV, DEV_MIN_SECS, codeBridge, IS_TAURI, type DevSettings } from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { Reveal } from "./apple";
import { Button, Group, HowTo, Row, Select, Toggle } from "./controls";
import type { SettingsStore } from "./store";

export function DevGroup(props: { store: SettingsStore }): JSX.Element {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.dev.${k}`, a);
  const dev = (): DevSettings => props.store.snap()?.general.dev ?? DEFAULT_DEV;
  const set = (change: Partial<DevSettings>) => void props.store.update("general", { dev: { ...dev(), ...change } });
  const [helper, { refetch }] = createResource(
    () => dev().builds,
    async (on) => (on && IS_TAURI ? await codeBridge.helperStatus() : null),
  );
  const [added, setAdded] = createSignal<"ok" | "failed" | null>(null);
  const add = async () => {
    const r = await codeBridge.addToPath();
    setAdded(r.ok ? "ok" : "failed");
    void refetch();
  };
  const onPath = () => helper()?.onPath === true || added() === "ok";
  return (
    <>
      <Group title={t("title")} note={t("note")}>
        <Row label={t("servers")} description={t("serversHint")} info={t("serversInfo")}>
          <Toggle label={t("servers")} checked={dev().servers} onChange={(v) => set({ servers: v })} />
        </Row>
        <Row label={t("builds")} description={t("buildsHint")} info={t("buildsInfo")}>
          <Toggle label={t("builds")} checked={dev().builds} onChange={(v) => set({ builds: v })} />
        </Row>
        <Reveal when={dev().builds}>
          <Row label={t("minSecs")} description={t("minSecsHint")}>
            <Select
              label={t("minSecs")}
              value={String(dev().buildMinSecs)}
              options={DEV_MIN_SECS.map((n) => ({ value: String(n), label: t("seconds", { count: n }) }))}
              onChange={(v) => set({ buildMinSecs: Number(v) })}
            />
          </Row>
          <Row label={t("terminal")} description={onPath() ? t("terminalReady", { folder: helper()?.folder ?? "" }) : added() === "failed" ? t("terminalFailed") : t("terminalHint")}>
            <Show when={!onPath()} fallback={<span class="dev-on">{t("terminalOn")}</span>}>
              <Button onClick={() => void add()}>{t("terminalAdd")}</Button>
            </Show>
          </Row>
        </Reveal>
      </Group>
      <HowTo title={t("howTitle")}>
        <div class="howto">
          <p>{t("how1")}</p>
          <p>
            <code>astra run cargo build</code> · <code>astra run npm test</code> · <code>astra run dotnet build</code>
          </p>
          <p>{t("how2")}</p>
          <p>{t("how3")}</p>
        </div>
      </HowTo>
    </>
  );
}
