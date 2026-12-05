// Settings › Casa: Home Assistant on the island. The switch (off until asked
// for), the address and a long-lived access token (into the system's
// credential store; tested before it is saved), up to eight tiles picked
// from a searchable list, the sensors that alert, and plainly why Google
// Home is not here (it has no local or public API for this).

import { createMemo, createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";
import {
  DEFAULT_HOME,
  homeBridge,
  IS_TAURI,
  NOT_IN_ASTRA,
  on,
  type HomeConfig,
  type HomeEntity,
  type HomeStatus,
} from "../shared/bridge";
import type { Args } from "../shared/i18n";
import { Button, Group, HowTo, Page, Row, Toggle } from "./controls";
import { choose, entityMatches, moveChosen } from "../state/home";
import type { SettingsStore } from "./store";

type P = { store: SettingsStore };

const MAX_TILES = 8;
const MAX_ALERTS = 8;

/** The browser preview (`?home`): a house to pick from. */
const PREVIEW_ENTITIES: HomeEntity[] = [
  { id: "camera.puerta", name: "Cámara puerta", domain: "camera", state: "idle", tile: "camera", alert: null },
  { id: "light.cocina", name: "Cocina", domain: "light", state: "off", tile: "light", alert: null },
  { id: "switch.enchufe_tele", name: "Enchufe tele", domain: "switch", state: "on", tile: "switch", alert: null },
  { id: "light.salon", name: "Luz salón", domain: "light", state: "on", tile: "light", alert: null },
  { id: "scene.noche", name: "Noche", domain: "scene", state: "", tile: "scene", alert: null },
  { id: "cover.persiana", name: "Persiana", domain: "cover", state: "open", tile: "cover", alert: null },
  { id: "script.regar", name: "Regar plantas", domain: "script", state: "off", tile: "script", alert: null },
  { id: "climate.termostato", name: "Termostato", domain: "climate", state: "heat", tile: "climate", alert: null },
  { id: "binary_sensor.movimiento_pasillo", name: "Movimiento pasillo", domain: "binary_sensor", state: "off", tile: null, alert: "motion" },
  { id: "binary_sensor.puerta_entrada", name: "Puerta de entrada", domain: "binary_sensor", state: "off", tile: null, alert: "door" },
  { id: "event.timbre", name: "Timbre", domain: "event", state: "", tile: null, alert: "doorbell" },
  { id: "binary_sensor.ventana_cocina", name: "Ventana cocina", domain: "binary_sensor", state: "off", tile: null, alert: "window" },
];
const PREVIEW_STATUS: HomeStatus = { on: true, configured: true, url: "http://homeassistant.local:8123", link: "live", error: null, version: "2026.11.3", tiles: [] };

export function SmartHomePage(props: P): JSX.Element {
  const t = (k: string, a?: Args) => props.store.catalog().t(`settings.smartHome.${k}`, a);
  const s = () => props.store.snap()!;
  const home = (): HomeConfig => ({ ...DEFAULT_HOME, ...s().integrations.home });
  const enabled = () => s().features.smartHome;
  const preview = !IS_TAURI && new URLSearchParams(location.search).has("home");

  const [status, setStatus] = createSignal<HomeStatus | null>(preview ? PREVIEW_STATUS : null);
  const [url, setUrl] = createSignal(home().url);
  const [token, setToken] = createSignal("");
  const [note, setNote] = createSignal<{ ok: boolean; text: string } | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [entities, setEntities] = createSignal<HomeEntity[] | null>(preview ? PREVIEW_ENTITIES : null);
  const [listError, setListError] = createSignal<string | null>(null);
  const [query, setQuery] = createSignal("");

  const configured = () => !!home().url && (status()?.configured ?? preview);
  const loadEntities = async () => {
    if (!IS_TAURI) return;
    const r = await homeBridge.entities();
    if (r.ok) {
      setEntities(r.value);
      setListError(null);
    } else setListError(r.error);
  };
  onMount(() => {
    void homeBridge.status().then((v) => {
      if (!v) return;
      setStatus(v);
      if (v.configured) void loadEntities();
    });
    const off = on<HomeStatus>("astra://home", (v) => {
      const was = status()?.configured;
      setStatus(v);
      if (v.configured && !was) void loadEntities();
    });
    onCleanup(() => void off.then((f) => f()));
  });

  const errorText = (code: string) => (props.store.catalog().has(`settings.smartHome.error.${code}`) ? t(`error.${code}`) : t("error.error"));
  const run = async (save: boolean) => {
    setBusy(true);
    setNote(null);
    const typed = token().trim() || null;
    const r = save ? await homeBridge.save(url(), typed) : await homeBridge.test(url(), typed);
    setBusy(false);
    if (r.ok) {
      setNote({ ok: true, text: t(save ? "saved" : "tested", { name: r.value.name, version: r.value.version }) });
      if (save) {
        setToken("");
        void loadEntities();
      }
    } else if (r.error === NOT_IN_ASTRA) setNote({ ok: true, text: t("tested", { name: "Casa", version: "2026.11.3" }) });
    else setNote({ ok: false, text: errorText(r.error) });
  };
  const forget = async () => {
    const r = await homeBridge.forget();
    if (r.ok || r.error === NOT_IN_ASTRA) {
      setUrl("");
      setToken("");
      setEntities(null);
      setNote({ ok: true, text: t("forgotten") });
    } else setNote({ ok: false, text: errorText(r.error) });
  };
  const setHome = (patch: Partial<HomeConfig>) => void props.store.update("integrations", { home: { ...home(), ...patch } });

  const stateLine = () => {
    const v = status();
    if (!enabled()) return { state: "off", text: t("stateOff") };
    if (!home().url || !v?.configured) return { state: "off", text: t("stateNone") };
    if (v.link === "error") return { state: "problem", text: errorText(v.error ?? "error") };
    const where = v.version ? t("stateVersion", { url: v.url, version: v.version }) : v.url;
    return { state: v.link === "live" ? "on" : "stale", text: `${t(`link.${v.link}`)} · ${where}` };
  };

  const byId = createMemo(() => new Map((entities() ?? []).map((e) => [e.id, e])));
  const tilesList = createMemo(() => (entities() ?? []).filter((e) => e.tile && entityMatches(e, query())));
  const sensors = createMemo(() => (entities() ?? []).filter((e) => e.alert));
  const kindName = (e: HomeEntity) => t(`kind.${e.tile ?? e.alert ?? "other"}`);

  return (
    <Page title={t("title")} subtitle={t("subtitle")}>
      <Group>
        <Row label={t("feature")} description={t("featureHint")} info={t("featureInfo")}>
          <Toggle label={t("feature")} checked={enabled()} onChange={(v) => void props.store.update("features", { smartHome: v })} />
        </Row>
      </Group>

      <Show when={enabled()}>
        <Group title={t("connectTitle")} note={t("connectNote")}>
          <Row label={t("state")} description={stateLine().text}>
            <span class="status" data-state={stateLine().state}>
              {t(`stateBadge.${stateLine().state}`)}
            </span>
          </Row>
          <Row label={t("url")} description={t("urlHint")} />
          <div class="row">
            <input
              class="field"
              type="url"
              autocomplete="off"
              spellcheck={false}
              aria-label={t("url")}
              placeholder="http://homeassistant.local:8123"
              value={url()}
              onInput={(e) => setUrl(e.currentTarget.value)}
            />
          </div>
          <Row label={t("token")} description={home().url ? t("tokenSaved") : t("tokenHint")} info={t("tokenInfo")} />
          <div class="row">
            <input
              class="field"
              type="password"
              autocomplete="off"
              spellcheck={false}
              aria-label={t("token")}
              placeholder={home().url ? t("tokenReplace") : t("tokenPlaceholder")}
              value={token()}
              onInput={(e) => setToken(e.currentTarget.value)}
              onKeyDown={(e) => e.key === "Enter" && url().trim() && void run(true)}
            />
            <Button disabled={busy() || !url().trim()} onClick={() => void run(false)}>
              {t("test")}
            </Button>
            <Button kind="primary" disabled={busy() || !url().trim()} onClick={() => void run(true)}>
              {t("save")}
            </Button>
            <Show when={home().url}>
              <Button kind="danger" onClick={() => void forget()}>
                {t("forget")}
              </Button>
            </Show>
          </div>
          <Show when={note()}>
            {(n) => (
              <p class="sh-note" data-ok={n().ok ? "" : undefined} role="status">
                {n().text}
              </p>
            )}
          </Show>
        </Group>

        <Show when={configured()}>
          <Group title={t("tilesTitle", { count: home().entities.length, max: MAX_TILES })} note={t("tilesNote")}>
            <Show when={home().entities.length > 0}>
              <ul class="sh-chosen" role="list">
                <For each={home().entities}>
                  {(id, i) => (
                    <li class="sh-chosen-row">
                      <span class="sh-chosen-name">{byId().get(id)?.name ?? id}</span>
                      <span class="sh-chosen-kind">{byId().get(id) ? kindName(byId().get(id)!) : id}</span>
                      <Button label={t("up")} disabled={i() === 0} onClick={() => setHome({ entities: moveChosen(home().entities, id, -1) })}>
                        ↑
                      </Button>
                      <Button label={t("down")} disabled={i() === home().entities.length - 1} onClick={() => setHome({ entities: moveChosen(home().entities, id, 1) })}>
                        ↓
                      </Button>
                      <Button label={t("remove")} onClick={() => setHome({ entities: choose(home().entities, id, false, MAX_TILES) })}>
                        ✕
                      </Button>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
            <div class="row">
              <input
                class="field"
                type="search"
                autocomplete="off"
                spellcheck={false}
                aria-label={t("search")}
                placeholder={t("search")}
                value={query()}
                onInput={(e) => setQuery(e.currentTarget.value)}
              />
              <Button onClick={() => void loadEntities()}>{t("reload")}</Button>
            </div>
            <Show when={listError()}>{(e) => <p class="sh-note">{errorText(e())}</p>}</Show>
            <ul class="sh-pick" role="list">
              <For each={tilesList()} fallback={<li class="sh-empty">{entities() ? t("noMatch") : t("loading")}</li>}>
                {(e) => {
                  const chosen = () => home().entities.includes(e.id);
                  const full = () => !chosen() && home().entities.length >= MAX_TILES;
                  return (
                    <li class="sh-pick-row" data-on={chosen() ? "" : undefined}>
                      <label class="sh-check" data-full={full() ? "" : undefined}>
                        <input type="checkbox" checked={chosen()} disabled={full()} onChange={(ev) => setHome({ entities: choose(home().entities, e.id, ev.currentTarget.checked, MAX_TILES) })} />
                        <span class="sh-pick-name">{e.name}</span>
                        <span class="sh-pick-kind">{kindName(e)}</span>
                        <span class="sh-pick-id">{e.id}</span>
                      </label>
                    </li>
                  );
                }}
              </For>
            </ul>
          </Group>

          <Group title={t("alertsTitle")} note={t("alertsNote")}>
            <ul class="sh-pick" role="list">
              <For each={sensors()} fallback={<li class="sh-empty">{entities() ? t("noSensors") : t("loading")}</li>}>
                {(e) => {
                  const chosen = () => home().alerts.includes(e.id);
                  const full = () => !chosen() && home().alerts.length >= MAX_ALERTS;
                  return (
                    <li class="sh-pick-row" data-on={chosen() ? "" : undefined}>
                      <label class="sh-check" data-full={full() ? "" : undefined}>
                        <input type="checkbox" checked={chosen()} disabled={full()} onChange={(ev) => setHome({ alerts: choose(home().alerts, e.id, ev.currentTarget.checked, MAX_ALERTS) })} />
                        <span class="sh-pick-name">{e.name}</span>
                        <span class="sh-pick-kind">{kindName(e)}</span>
                        <span class="sh-pick-id">{e.id}</span>
                      </label>
                    </li>
                  );
                }}
              </For>
            </ul>
          </Group>
        </Show>

        <HowTo title={t("howTitle")}>
          <For each={[1, 2, 3, 4]}>{(n) => <Row label={t(`how${n}`)} description={t(`how${n}Hint`)} />}</For>
        </HowTo>
      </Show>

      <Group title={t("googleTitle")}>
        <Row label={t("google")} description={t("googleHint")} info={t("googleInfo")} />
      </Group>
    </Page>
  );
}
