// Steam told something (crates/astra-app/src/steam.rs): a game ready to play
// — its cover, "Listo para jugar" and Jugar — or how long one was just
// played. One page, shown once; it closes on its own like an arrival.

import { createSignal, Show, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import { playedFor, type SteamStore } from "../../state/steam";
import type { ViewSpec } from "../Panel";
import "./game.css";

export function gameView(catalog: Catalog, steam: SteamStore, close: () => void): ViewSpec {
  return {
    id: "game",
    size: { width: 440, height: 124 },
    render: () => <Game catalog={catalog} steam={steam} close={close} />,
  };
}

function Game(props: { catalog: Catalog; steam: SteamStore; close: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`steam.${k}`, a);
  const [failed, setFailed] = createSignal(false);
  return (
    <Show when={props.steam.told()}>
      {(n) => {
        const ready = () => n().kind === "ready";
        const line = () => {
          const told = n();
          if (told.kind === "ready") return t(told.update ? "updated" : "installed");
          return t("played", { time: playedFor(told.minutes, (k, a) => props.catalog.t(k, a)) });
        };
        const play = async () => {
          if (await props.steam.play(n().appId)) {
            props.steam.clearTold();
            props.close();
          } else setFailed(true);
        };
        return (
          <div class="game" data-kind={n().kind}>
            <div class="game-cover" aria-hidden="true">
              <Show when={n().cover} fallback={<span class="game-cover-none">{n().name.slice(0, 1)}</span>}>
                {(src) => <img src={src()} alt="" />}
              </Show>
              <Show when={ready()}>
                <span class="game-check">
                  <svg viewBox="0 0 24 24">
                    <path d="M6.5 12.5l3.6 3.6 7.4-8" />
                  </svg>
                </span>
              </Show>
            </div>
            <div class="game-text">
              <span class="game-line">{failed() ? t("cantPlay") : line()}</span>
              <strong class="game-name">{n().name}</strong>
            </div>
            <Show when={ready()}>
              <button class="game-play" onClick={() => void play()}>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M8 5.6v12.8a.8.8 0 0 0 1.2.7l10.2-6.4a.8.8 0 0 0 0-1.4L9.2 4.9A.8.8 0 0 0 8 5.6Z" />
                </svg>
                {t("play")}
              </button>
            </Show>
          </div>
        );
      }}
    </Show>
  );
}
