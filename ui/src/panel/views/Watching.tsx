// «Seguir viendo» (Music, with nothing playing and «Te quedaste en…» on):
// the series and films left half-watched, newest first. Each tile says what
// it is (its name, «T2 · E5 · quedan 18 min» or «Siguiente: T2 · E6», a bar
// with how far along), where it plays (a small original glyph, tinted per
// service, never a brand's logo; the service's name in words) and has
// «Seguir» — the service's page for it, or the file in VLC at that point —
// and a ✕ that takes it off the list. The tiles come in one after another
// on a spring; one taken off folds away (shared/leave.ts). With reduced
// motion, a short fade.

import { createSignal, For, Show, type JSX } from "solid-js";
import type { WatchingItem } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { leave } from "../../shared/leave";
import { progressOf, serviceName, tileLine, type WatchingStore } from "../../state/watching";
import "./watching.css";

/** One tile (watching.css `.cw-tile` with its gap). */
export const TILE_H = 62;
/** Tiles on show before the list scrolls. */
export const TILES_SHOWN = 3;
/** The heading and the padding around the list. */
export const LIST_CHROME_H = 70;

/** The view's height for `n` titles. */
export function watchingHeight(n: number): number {
  return LIST_CHROME_H + Math.min(Math.max(n, 1), TILES_SHOWN) * TILE_H;
}

/** A soft tint per service (not its brand colour), for the glyph. */
const TINT: Record<WatchingItem["service"], string> = {
  netflix: "348 70% 62%",
  primeVideo: "200 70% 60%",
  disneyPlus: "225 65% 66%",
  max: "265 55% 68%",
  appleTv: "0 0% 78%",
  crunchyroll: "28 85% 62%",
  movistarPlus: "190 60% 58%",
  filmin: "150 45% 58%",
  skyShowtime: "300 45% 66%",
  youTube: "5 65% 64%",
  twitch: "270 60% 66%",
  local: "45 70% 62%",
};

/** Original line glyphs: a screen (a series), a clapper (a film), a clip
 *  (a video), a file with a play mark (a file on this PC). */
const GLYPH: Record<"series" | "film" | "video" | "local", string> = {
  series: "M4.5 6.5h15a1.5 1.5 0 0 1 1.5 1.5v8.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 16.5V8a1.5 1.5 0 0 1 1.5-1.5ZM9 21h6M10.5 10.2v4.1l3.6-2.05Z",
  film: "M4 9.5h16v9a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 18.5ZM4 9.5l-.6-2.9a1.2 1.2 0 0 1 .9-1.4l12.6-2.6a1.2 1.2 0 0 1 1.4.9l.5 2.4ZM8.2 4.6l2.4 3.2M13.2 3.6l2.4 3.2",
  video: "M5 6.5h10a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 16V8A1.5 1.5 0 0 1 5 6.5ZM16.5 10.5l4-2.3v7.6l-4-2.3",
  local: "M6.5 3h7.5l4.5 4.5v12a1.5 1.5 0 0 1-1.5 1.5h-10.5A1.5 1.5 0 0 1 5 19.5v-15A1.5 1.5 0 0 1 6.5 3ZM14 3v4.5h4.5M10 11.2v5.6l4.6-2.8Z",
};

function glyphOf(i: WatchingItem): string {
  if (i.service === "local") return GLYPH.local;
  if (i.kind === "film") return GLYPH.film;
  if (i.kind === "video") return GLYPH.video;
  return GLYPH.series;
}

export function ContinueWatching(props: { catalog: Catalog; store: WatchingStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(k, a);
  // A tile whose «Seguir» could not open anything says so for a moment.
  const [failed, setFailed] = createSignal<string | null>(null);
  let failTimer: number | undefined;
  const go = async (i: WatchingItem) => {
    const ok = await props.store.open(i.key);
    if (!ok) {
      setFailed(i.key);
      window.clearTimeout(failTimer);
      failTimer = window.setTimeout(() => setFailed(null), 2600);
    }
  };
  const tiles = new Map<string, HTMLElement>();
  const remove = (i: WatchingItem) => leave([tiles.get(i.key)], () => props.store.remove(i.key));
  return (
    <section class="cw" aria-label={t("watching.title")}>
      <h2 class="cw-head">{t("watching.title")}</h2>
      <ul class="cw-list" data-scroll={props.store.items().length > TILES_SHOWN ? "" : undefined}>
        <For each={props.store.items()}>
          {(i, n) => (
            <li class="cw-tile" ref={(el) => tiles.set(i.key, el)} style={{ "--i": Math.min(n(), 5), "--tint": TINT[i.service] }} data-finished={i.finished ? "" : undefined}>
              <span class="cw-glyph" aria-hidden="true">
                <svg viewBox="0 0 24 24">
                  <path d={glyphOf(i)} />
                </svg>
              </span>
              <span class="cw-main">
                <span class="cw-title-line">
                  <span class="cw-title" title={i.episodeTitle ? `${i.show} — ${i.episodeTitle}` : i.show}>
                    {i.show}
                  </span>
                  <Show when={serviceName(i)}>{(name) => <span class="cw-service">{name()}</span>}</Show>
                </span>
                <span class="cw-line" data-error={failed() === i.key ? "" : undefined}>
                  {failed() === i.key ? t("watching.openFailed") : tileLine(props.catalog, i)}
                </span>
                <span class="cw-bar" aria-hidden="true">
                  <span class="cw-fill" style={{ transform: `scaleX(${progressOf(i)})` }} />
                </span>
              </span>
              <button
                class="cw-go"
                disabled={!i.resumable}
                title={i.resumable ? t("watching.resumeOn", { where: serviceName(i) || i.player }) : t("watching.resumeYourself", { player: i.player || serviceName(i) })}
                aria-label={`${t("watching.resume")}: ${i.show}`}
                onClick={() => void go(i)}
              >
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M8 5.6v12.8a.9.9 0 0 0 1.37.77l10.2-6.4a.9.9 0 0 0 0-1.54L9.37 4.83A.9.9 0 0 0 8 5.6Z" />
                </svg>
                <span>{t("watching.resume")}</span>
              </button>
              <button class="cw-x icon-button" aria-label={t("watching.remove", { show: i.show })} title={t("watching.removeShort")} onClick={() => remove(i)}>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M7 7l10 10M17 7 7 17" />
                </svg>
              </button>
            </li>
          )}
        </For>
      </ul>
    </section>
  );
}
