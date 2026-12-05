// The smart home on the island (Home Assistant, crates/astra-app/src/smart_home.rs):
// up to eight tiles in the user's order — a tap switches a light, a plug,
// a fan, opens or closes a cover, runs a scene or a script; a light that
// dims has its brightness as a bar to drag across the tile (like the
// iPhone's Control Centre), a thermostat its − and +, a camera its picture
// (fetched again every 10 s while the page is on show). And the alert card:
// a door opened, the doorbell — with the first chosen camera's picture.

import { createSignal, For, Match, onCleanup, onMount, Show, Switch, type JSX } from "solid-js";
import { homeBridge, IS_TAURI, type HomeAlertKind, type HomeTile, type HomeTileKind } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { degrees, SAMPLE_SNAPSHOT, tapAction, tileStateText, type HomeStore } from "../../state/home";
import type { ViewSpec } from "../Panel";
import "./home.css";

const WIDTH = 500;
const TILE_H = 92;
const GAP = 8;
/** The camera's picture is asked again this often while on show. */
const SNAPSHOT_EVERY = 10_000;

/** Line icons (24×24, stroked). */
const ICON: Record<HomeTileKind | "plug", string> = {
  light: "M9 18h6M10 21h4M12 3a6 6 0 0 0-3.6 10.8c.7.6 1.1 1.3 1.1 2.2h5c0-.9.4-1.6 1.1-2.2A6 6 0 0 0 12 3Z",
  switch: "M7 7h10a5 5 0 0 1 0 10H7A5 5 0 0 1 7 7ZM16 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5Z",
  plug: "M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0ZM12 17v4",
  fan: "M12 12c-1-4 0-8 3-8s3 4-3 8Zm0 0c4-1 8 0 8 3s-4 3-8-3Zm0 0c1 4 0 8-3 8s-3-4 3-8Zm0 0c-4 1-8 0-8-3s4-3 8 3Z",
  scene: "M12 3.5l1.9 4.6 4.6 1.9-4.6 1.9L12 16.5l-1.9-4.6L5.5 10l4.6-1.9ZM18.5 15.5l.8 1.9 1.9.8-1.9.8-.8 1.9-.8-1.9-1.9-.8 1.9-.8Z",
  script: "M8 5.5v13l10-6.5Z",
  cover: "M4.5 4h15M5.5 4v16M18.5 4v16M5.5 8h13M5.5 12h13M5.5 16h13",
  climate: "M10 4a2 2 0 0 1 4 0v9.5a4 4 0 1 1-4 0ZM12 10v6",
  camera: "M3.5 7.5h11v9h-11ZM14.5 10.5l6-3v9l-6-3Z",
};

const ALERT_ICON: Record<HomeAlertKind, string> = {
  door: "M6 20V4h9l3 1v15M6 20h12M13 12h.01M15 4v16",
  window: "M5 4h14v16H5ZM12 4v16M5 12h14",
  garage: "M3.5 10 12 4l8.5 6V20h-17ZM7 20v-7h10v7M7 15.5h10",
  doorbell: "M12 4a5 5 0 0 0-5 5v4l-2 3h14l-2-3V9a5 5 0 0 0-5-5ZM10 19a2 2 0 0 0 4 0",
  motion: "M13 4.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3ZM9 21l2.5-6 2.5 2v4M8 12l2-3.5 4 .5 2 3 2.5.5M11.5 15 10 9",
  smoke: "M12 3c3 4 5 6 5 9.5a5 5 0 0 1-10 0C7 10 9 8 9.5 6c1 1.5 1.5 2.5 2.5 3Z",
  leak: "M12 3.5s6 6.5 6 10.5a6 6 0 0 1-12 0c0-4 6-10.5 6-10.5Z",
  other: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16ZM12 8v5M12 16h.01",
};

export function smartHomeView(catalog: Catalog, store: HomeStore): ViewSpec {
  return {
    id: "smartHome",
    get size() {
      const n = Math.max(1, store.tiles().length);
      const rows = Math.ceil(n / 4);
      return { width: WIDTH, height: 46 + rows * TILE_H + (rows - 1) * GAP + 28 };
    },
    render: () => <Home catalog={catalog} store={store} />,
  };
}

export function homeAlertView(catalog: Catalog, store: HomeStore, openHome: () => void, close: () => void): ViewSpec {
  return {
    id: "homeAlert",
    size: { width: 440, height: 184 },
    render: () => <AlertCard catalog={catalog} store={store} openHome={openHome} close={close} />,
  };
}

function Glyph(props: { d: string }): JSX.Element {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d={props.d} />
    </svg>
  );
}

function Home(props: { catalog: Catalog; store: HomeStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`home.${k}`, a);
  const link = () => props.store.status()?.link ?? "off";
  return (
    <div class="home">
      <div class="home-head">
        <span class="home-title">{t("title")}</span>
        <span class="home-link" data-link={link()} title={props.store.status()?.error ? t(`error.${props.store.status()!.error}`) : undefined}>
          <i />
          {t(`link.${link()}`)}
        </span>
        <Show when={props.store.failed()}>{(e) => <span class="home-failed">{t(`error.${e()}`)}</span>}</Show>
      </div>
      <div class="home-grid">
        <For each={props.store.tiles()}>{(tile, i) => <TileView catalog={props.catalog} store={props.store} tile={tile} index={i()} />}</For>
      </div>
    </div>
  );
}

function TileView(props: { catalog: Catalog; store: HomeStore; tile: HomeTile; index: number }): JSX.Element {
  const st = (k: string, a?: Record<string, string | number>) => props.catalog.t(`home.state.${k}`, a);
  const tile = () => props.tile;
  const icon = () => (tile().plug ? ICON.plug : ICON[tile().kind]);
  const tap = () => {
    const a = tapAction(tile());
    if (a) props.store.act(tile(), a);
  };
  return (
    <div
      class="home-tile"
      data-kind={tile().kind}
      data-on={tile().on ? "" : undefined}
      data-off={!tile().available ? "" : undefined}
      style={{ "--k": props.index }}
    >
      <Switch>
        <Match when={tile().kind === "camera"}>
          <Camera tile={tile()} catalog={props.catalog} />
        </Match>
        <Match when={true}>
          <button
            class="home-tap"
            disabled={!tapAction(tile())}
            aria-pressed={tile().on === null ? undefined : !!tile().on}
            aria-label={`${tile().name}: ${tileStateText(tile(), st, props.catalog.tag)}`}
            onClick={tap}
          >
            <span class="home-icon">
              <Glyph d={icon()} />
            </span>
            <span class="home-name">{tile().name}</span>
            <span class="home-state">{tileStateText(tile(), st, props.catalog.tag)}</span>
          </button>
          <Show when={tile().kind === "light" && tile().dimmable && tile().available}>
            <Dimmer tile={tile()} store={props.store} label={props.catalog.t("home.brightness", { name: tile().name })} />
          </Show>
          <Show when={tile().kind === "climate" && tile().available && tile().targetTemp !== null}>
            <div class="home-temp">
              <button class="home-step" aria-label={props.catalog.t("home.cooler")} onClick={() => props.store.act(tile(), "cooler")}>
                −
              </button>
              <span>{degrees(tile().targetTemp!, props.catalog.tag)}</span>
              <button class="home-step" aria-label={props.catalog.t("home.warmer")} onClick={() => props.store.act(tile(), "warmer")}>
                +
              </button>
            </div>
          </Show>
        </Match>
      </Switch>
    </div>
  );
}

/** The light's brightness as a bar along the tile's foot: drag to set it
 *  (sent when let go), arrow keys step 10 %. */
function Dimmer(props: { tile: HomeTile; store: HomeStore; label: string }): JSX.Element {
  const [drag, setDrag] = createSignal<number | null>(null);
  let bar!: HTMLDivElement;
  const value = () => drag() ?? (props.tile.on ? (props.tile.brightness ?? 100) : 0);
  const at = (x: number) => {
    const r = bar.getBoundingClientRect();
    return Math.round(Math.max(0, Math.min(1, (x - r.left) / r.width)) * 100);
  };
  const send = (v: number) => props.store.act(props.tile, "brightness", v);
  return (
    <div
      ref={bar}
      class="home-dim"
      role="slider"
      tabindex="0"
      aria-label={props.label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={value()}
      data-dragging={drag() !== null ? "" : undefined}
      onPointerDown={(e) => {
        e.stopPropagation();
        bar.setPointerCapture(e.pointerId);
        setDrag(at(e.clientX));
      }}
      onPointerMove={(e) => drag() !== null && setDrag(at(e.clientX))}
      onPointerUp={() => {
        const v = drag();
        setDrag(null);
        if (v !== null) send(v);
      }}
      onPointerCancel={() => setDrag(null)}
      onKeyDown={(e) => {
        const step = e.key === "ArrowRight" || e.key === "ArrowUp" ? 10 : e.key === "ArrowLeft" || e.key === "ArrowDown" ? -10 : 0;
        if (!step) return;
        e.preventDefault();
        send(Math.max(0, Math.min(100, value() + step)));
      }}
    >
      <i style={{ width: `${value()}%` }} />
    </div>
  );
}

/** A camera's picture, fetched again while on show (Rust asks Home Assistant). */
function Camera(props: { tile: HomeTile; catalog: Catalog }): JSX.Element {
  const [src, setSrc] = createSignal<string | null>(IS_TAURI ? null : SAMPLE_SNAPSHOT);
  const load = () => {
    if (!IS_TAURI || !props.tile.available) return;
    void homeBridge.snapshot(props.tile.id).then((r) => r.ok && setSrc(r.value));
  };
  onMount(() => {
    load();
    const id = window.setInterval(load, SNAPSHOT_EVERY);
    onCleanup(() => window.clearInterval(id));
  });
  return (
    <button class="home-tap home-camera" onClick={load} aria-label={props.tile.name}>
      <Show when={src()} fallback={<span class="home-icon"><Glyph d={ICON.camera} /></span>}>
        {(s) => <img src={s()} alt="" />}
      </Show>
      <span class="home-camera-name">
        <i />
        {props.tile.name}
      </span>
    </button>
  );
}

function AlertCard(props: { catalog: Catalog; store: HomeStore; openHome: () => void; close: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`home.${k}`, a);
  const [time] = createSignal(props.catalog.date(new Date(), { hour: "numeric", minute: "2-digit" }));
  return (
    <Show when={props.store.alert()}>
      {(a) => (
        <div class="home-alert" data-kind={a().kind} role="alert">
          <div class="home-alert-pic">
            <Show when={a().snapshot} fallback={<span class="home-alert-glyph"><Glyph d={ALERT_ICON[a().kind]} /></span>}>
              {(s) => <img src={s()} alt={t("alert.picture")} />}
            </Show>
          </div>
          <div class="home-alert-side">
            <span class="home-alert-badge">
              <Glyph d={ALERT_ICON[a().kind]} />
            </span>
            <strong class="home-alert-title">{t(`alert.${a().kind}`)}</strong>
            <span class="home-alert-name">
              {a().name} · {time()}
            </span>
            <div class="home-alert-actions">
              <button class="home-alert-button" data-primary="" onClick={() => props.openHome()}>
                {t("alert.open")}
              </button>
              <button class="home-alert-button" onClick={() => props.close()}>
                {t("alert.dismiss")}
              </button>
            </div>
          </div>
        </div>
      )}
    </Show>
  );
}
