// Now Playing: cover, title, artist, a progress bar you can drag to another
// point of the track, and the three controls, tinted with a colour taken from
// the cover. A new track crossfades its cover and slides its title in; pausing
// lets the level meter settle instead of stopping dead. When the song's words
// are known (state/lyrics.ts) they roll by under the title, the line being
// sung lit, the one before and the one after dimmed; a click on a line goes
// there. With the lyrics on and no words to show, one short line says why
// ("Buscando la letra…", "Sin letra para esta canción") instead of nothing.
// While Apple Music for Windows plays, with «Favorito en Apple Music» on, a
// ♥ at the left presses the app's own Favorite button (state/musicFavorite.ts):
// it pops and fills; it shows only when that button was found.
// With nothing playing and «Te quedaste en…» on, the page is «Seguir viendo»
// instead (Watching.tsx): the series and films left half-watched.

import { createEffect, createSignal, For, on, onCleanup, onMount, Show, type Accessor, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import type { LyricsStore } from "../../state/lyrics";
import { lyricsNote, shownText } from "../../state/lyrics";
import { Slide } from "../../shared/Slide";
import type { MediaStore } from "../../state/media";
import type { FavoriteStore } from "../../state/musicFavorite";
import { linger } from "../../shared/linger";
import { formatTime, seekFraction } from "../../state/mediaTime";
import type { WatchingStore } from "../../state/watching";
import type { ViewSpec } from "../Panel";
import { ContinueWatching, watchingHeight } from "./Watching";
import "./media.css";

export const MEDIA_SIZE = { width: 420, height: 178 };
/** One line of the song (media.css, `.np-line`). */
export const LINE_H = 22;
/** Lines on show: the one being sung in the middle. */
const ROWS = 3;
/** What the block of words adds to the view: the rows and the gap above it. */
export const LYRICS_H = ROWS * LINE_H + 12;
/** What the one-line note ("Sin letra para esta canción") adds instead. */
export const NOTE_H = LINE_H + 12;

/** How long a cover takes to leave (media.css, `np-cover-out`). */
const COVER_LEAVE_MS = 420;
/** Arrow keys on the bar move this far. */
const KEY_STEP_MS = 5000;

/** The lyrics on or off from Music itself (the same switch as Settings › Features). */
export interface LyricsSwitch {
  on: Accessor<boolean>;
  set: (on: boolean) => void;
}

export function mediaView(
  catalog: Catalog,
  media: MediaStore,
  lyrics: LyricsStore,
  open: Accessor<boolean>,
  lyricsSwitch?: LyricsSwitch,
  favorite?: FavoriteStore,
  watching?: WatchingStore,
): ViewSpec {
  const on = () => lyricsSwitch?.on() ?? true;
  // Nothing plays and there is something to go back to: «Seguir viendo».
  const list = () => !media.info() && (watching?.items().length ?? 0) > 0;
  return {
    id: "media",
    get size() {
      if (list()) return { width: MEDIA_SIZE.width, height: watchingHeight(watching!.items().length) };
      if (!on()) return MEDIA_SIZE;
      if (lyrics.block()) return { width: MEDIA_SIZE.width, height: MEDIA_SIZE.height + LYRICS_H };
      if (lyricsNote(lyrics.status(), false)) return { width: MEDIA_SIZE.width, height: MEDIA_SIZE.height + NOTE_H };
      return MEDIA_SIZE;
    },
    render: () => (
      <Show when={!list()} fallback={<ContinueWatching catalog={catalog} store={watching!} />}>
        <NowPlaying catalog={catalog} media={media} lyrics={lyrics} open={open} lyricsSwitch={lyricsSwitch} favorite={favorite} />
      </Show>
    ),
  };
}

/** One cover on stage; a new track's cover slides in over the old one, which
 *  slides out the other way: from the right for the next track, from the left
 *  after "previous". */
interface Cover {
  key: number;
  src: string | null;
  /** Arrived after the view was shown (animates in). */
  fresh: boolean;
  leaving: Accessor<boolean>;
  /** The way the track changed (1 forward, −1 back), for the slide. */
  dir: Accessor<1 | -1>;
  leave: (dir: 1 | -1) => void;
}

function cover(key: number, src: string | null, fresh: boolean, dir: 1 | -1 = 1): Cover {
  const [leaving, setLeaving] = createSignal(false);
  const [way, setWay] = createSignal<1 | -1>(dir);
  return {
    key,
    src,
    fresh,
    leaving,
    dir: way,
    leave: (d) => {
      setWay(d);
      setLeaving(true);
    },
  };
}

function NowPlaying(props: { catalog: Catalog; media: MediaStore; lyrics: LyricsStore; open: Accessor<boolean>; lyricsSwitch?: LyricsSwitch; favorite?: FavoriteStore }): JSX.Element {
  const t = (k: string) => props.catalog.t(k);
  const info = () => props.media.info();
  const [now, setNow] = createSignal(Date.now());
  // The lyrics on (no switch: always), and what to say when there are no words.
  const lyricsOn = () => props.lyricsSwitch?.on() ?? true;
  const note = () => (lyricsOn() ? lyricsNote(props.lyrics.status(), props.lyrics.block()) : null);

  // The clock only runs while the panel is open and the track plays.
  createEffect(() => {
    if (!props.open() || !info()?.playing) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    onCleanup(() => window.clearInterval(timer));
  });

  const position = () => props.media.position(now()) ?? 0;
  const duration = () => info()?.durationMs ?? null;
  const canSeek = () => !!info()?.canSeek && (duration() ?? 0) > 0;

  // Dragging on the bar: where the pointer is (0–1), until it lets go.
  const [scrub, setScrub] = createSignal<number | null>(null);
  const shown = () => {
    const d = duration();
    const s = scrub();
    if (s !== null && d) return s * d;
    return position();
  };
  const progress = () => {
    const d = duration();
    return d ? Math.min(1, shown() / d) : 0;
  };

  // The bar glides one second at a time; a jump (a new track, a seek) is instant.
  const [instant, setInstant] = createSignal(false);
  createEffect(
    on(position, (pos, prev) => {
      if (prev === undefined || (pos >= prev - 200 && pos <= prev + 2500)) return;
      setInstant(true);
      requestAnimationFrame(() => requestAnimationFrame(() => setInstant(false)));
    }),
  );

  let bar: HTMLDivElement | undefined;
  const at = (e: PointerEvent) => {
    const r = bar!.getBoundingClientRect();
    return seekFraction(e.clientX, r.left, r.width);
  };
  const press = (e: PointerEvent) => {
    if (!canSeek() || e.button !== 0) return;
    e.preventDefault();
    bar!.setPointerCapture(e.pointerId);
    setScrub(at(e));
  };
  const drag = (e: PointerEvent) => {
    if (scrub() !== null) setScrub(at(e));
  };
  const release = (e: PointerEvent) => {
    const s = scrub();
    if (s === null) return;
    setScrub(null);
    if (bar!.hasPointerCapture(e.pointerId)) bar!.releasePointerCapture(e.pointerId);
    const d = duration();
    if (d) props.media.seek(s * d);
  };
  const cancel = () => setScrub(null);
  const key = (e: KeyboardEvent) => {
    const d = duration();
    if (!canSeek() || !d) return;
    const to =
      e.key === "ArrowRight" ? position() + KEY_STEP_MS : e.key === "ArrowLeft" ? position() - KEY_STEP_MS : e.key === "Home" ? 0 : null;
    if (to === null) return;
    e.preventDefault();
    props.media.seek(to);
  };

  // Covers: the first one is simply there; each new one crossfades in.
  let next = 0;
  let mounted = false;
  onMount(() => queueMicrotask(() => (mounted = true)));
  const [covers, setCovers] = createSignal<Cover[]>([cover(next++, props.media.artwork(), false)]);
  createEffect(
    on(
      () => props.media.artwork(),
      (src) => {
        const current = covers().find((c) => !c.leaving());
        if (current && current.src === src) return;
        const dir = props.media.skipDir();
        const entering = cover(next++, src, true, dir);
        for (const c of covers()) c.leave(dir);
        setCovers((cs) => [...cs, entering]);
        window.setTimeout(() => setCovers((cs) => cs.filter((c) => !c.leaving() || c.key > entering.key)), COVER_LEAVE_MS);
      },
      { defer: true },
    ),
  );

  // A new track slides its title in (not when the view first shows).
  const track = () => `${info()?.title ?? ""}\u0001${info()?.artist ?? ""}\u0001${info()?.app ?? ""}`;

  return (
    <div class="np" style={{ "--accent": props.media.accent() }} data-playing={info()?.playing ? "" : undefined}>
      <div class="np-top">
        <div class="np-art">
          <For each={covers()}>
            {(c) => (
              <div
                class="np-cover"
                data-fresh={c.fresh ? "" : undefined}
                data-leaving={c.leaving() ? "" : undefined}
                data-back={c.dir() < 0 ? "" : undefined}
              >
                <Show when={c.src} fallback={<NoteGlyph />}>
                  {(src) => <img src={src()} alt="" draggable={false} />}
                </Show>
              </div>
            )}
          </For>
        </div>
        <Show keyed when={track()}>
          {(_track) => (
            <div class="np-meta" data-fresh={mounted ? "" : undefined} data-back={props.media.skipDir() < 0 ? "" : undefined}>
              <div class="np-title">{info()?.title ?? ""}</div>
              <div class="np-artist">{info()?.artist || info()?.app || ""}</div>
            </div>
          )}
        </Show>
        <div class="np-eq" aria-hidden="true">
          <span>
            <i />
          </span>
          <span>
            <i />
          </span>
          <span>
            <i />
          </span>
          <span>
            <i />
          </span>
        </div>
      </div>

      <Show when={note()}>
        {(key) => (
          <div class="np-lyrics np-note" role="status" data-status={props.lyrics.status()}>
            {t(key())}
          </div>
        )}
      </Show>
      <Show when={lyricsOn() && props.lyrics.block()}>
        <Show
          when={props.lyrics.lines().length > 0}
          fallback={
            <div class="np-lyrics np-wait" aria-hidden="true">
              <span>♪</span>
            </div>
          }
        >
          <Lyrics catalog={props.catalog} media={props.media} lyrics={props.lyrics} canSeek={canSeek} />
        </Show>
      </Show>

      <div class="np-progress" data-unknown={duration() === null ? "" : undefined}>
        <span class="np-time">{formatTime(shown())}</span>
        <div
          ref={bar}
          class="np-bar"
          role="slider"
          tabIndex={canSeek() ? 0 : -1}
          aria-label={t("media.seek")}
          aria-disabled={!canSeek()}
          aria-valuemin={0}
          aria-valuemax={Math.round((duration() ?? 0) / 1000)}
          aria-valuenow={Math.round(shown() / 1000)}
          aria-valuetext={formatTime(shown())}
          data-seek={canSeek() ? "" : undefined}
          data-scrub={scrub() !== null ? "" : undefined}
          onPointerDown={press}
          onPointerMove={drag}
          onPointerUp={release}
          onPointerCancel={cancel}
          onLostPointerCapture={cancel}
          onKeyDown={key}
        >
          <div class="np-track">
            <div
              class="np-fill"
              data-instant={instant() || scrub() !== null ? "" : undefined}
              style={{ transform: `scaleX(${progress()})` }}
            />
          </div>
        </div>
        <span class="np-time">-{formatTime(Math.max(0, (duration() ?? 0) - shown()))}</span>
      </div>

      <div class="np-controls">
        <Show when={props.favorite}>{(f) => <FavoriteHeart catalog={props.catalog} store={f()} />}</Show>
        <button
          class="icon-button"
          aria-label={t("media.previous")}
          disabled={!info()?.canPrevious}
          onClick={() => props.media.command("previous")}
        >
          <svg viewBox="0 0 24 24">
            <path d="M6 5.5h2v13H6zM20 6.2v11.6a.8.8 0 0 1-1.24.67L10.2 12.67a.8.8 0 0 1 0-1.34l8.56-5.8A.8.8 0 0 1 20 6.2Z" />
          </svg>
        </button>
        <button
          class="icon-button np-play"
          aria-label={info()?.playing ? t("media.pause") : t("media.play")}
          disabled={!info()?.canToggle}
          onClick={() => props.media.command("toggle")}
        >
          <svg viewBox="0 0 24 24" class="np-icon-pause">
            <rect x="6" y="5" width="4" height="14" rx="1.2" />
            <rect x="14" y="5" width="4" height="14" rx="1.2" />
          </svg>
          <svg viewBox="0 0 24 24" class="np-icon-play">
            <path d="M8 5.6v12.8a.9.9 0 0 0 1.37.77l10.2-6.4a.9.9 0 0 0 0-1.54L9.37 4.83A.9.9 0 0 0 8 5.6Z" />
          </svg>
        </button>
        <button
          class="icon-button"
          aria-label={t("media.next")}
          disabled={!info()?.canNext}
          onClick={() => props.media.command("next")}
        >
          <svg viewBox="0 0 24 24">
            <path d="M16 5.5h2v13h-2zM4 6.2v11.6a.8.8 0 0 0 1.24.67l8.56-5.8a.8.8 0 0 0 0-1.34l-8.56-5.8A.8.8 0 0 0 4 6.2Z" />
          </svg>
        </button>
        <Show when={props.lyricsSwitch}>
          {(sw) => (
            <button
              class="icon-button np-lyrics-toggle"
              aria-label={sw().on() ? t("media.lyricsHide") : t("media.lyricsShow")}
              title={
                sw().on() && (props.lyrics.status() === "missing" || props.lyrics.status() === "failed")
                  ? `${t(note() ?? "media.lyricsNone")} · ${t("media.lyricsHide")}`
                  : sw().on()
                    ? t("media.lyricsHide")
                    : t("media.lyricsShow")
              }
              aria-pressed={sw().on()}
              data-on={sw().on() ? "" : undefined}
              data-none={sw().on() && (props.lyrics.status() === "missing" || props.lyrics.status() === "failed") ? "" : undefined}
              onClick={() => sw().set(!sw().on())}
            >
              <svg viewBox="0 0 24 24">
                <path d="M5 5.5h14a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5H10l-4 3.5v-3.5H5A1.5 1.5 0 0 1 3.5 15V7A1.5 1.5 0 0 1 5 5.5ZM7.5 9.5h9M7.5 12.5h6" />
              </svg>
            </button>
          )}
        </Show>
      </div>
    </div>
  );
}

/** The song's words. Synced: a roll that keeps the line being sung in the
 *  middle row (the rows above and below are the lines before and after); a
 *  click on a line jumps the track there. Plain (no times): the text, to be
 *  scrolled by hand. */
function Lyrics(props: { catalog: Catalog; media: MediaStore; lyrics: LyricsStore; canSeek: Accessor<boolean> }): JSX.Element {
  const t = (k: string) => props.catalog.t(k);
  const lines = () => props.lyrics.lines();
  const index = () => props.lyrics.index();
  // The line being sung sits in the middle row; before the first, the first
  // waits in the bottom row.
  const offset = () => -(index() - (ROWS - 1) / 2) * LINE_H;
  const go = (ms: number) => {
    if (props.canSeek()) props.media.seek(ms);
  };
  return (
    <Show
      when={props.lyrics.synced()}
      fallback={
        <div class="np-lyrics scrolls" data-plain="" aria-label={t("media.lyrics")}>
          <For each={lines()}>{(l) => <p class="np-line">{l.text}</p>}</For>
        </div>
      }
    >
      <div class="np-lyrics" role="list" aria-label={t("media.lyrics")} data-seek={props.canSeek() ? "" : undefined}>
        <div class="np-roll" style={{ transform: `translate3d(0, ${offset()}px, 0)` }}>
          <For each={lines()}>
            {(l, i) => {
              const d = () => Math.max(-2, Math.min(2, i() - index()));
              return (
                <button
                  class="np-line"
                  role="listitem"
                  type="button"
                  tabIndex={-1}
                  data-d={d()}
                  data-empty={l.text.trim() ? undefined : ""}
                  aria-current={d() === 0 ? "true" : undefined}
                  onClick={() => go(l.t)}
                >
                  {/* The line being sung glides when it does not fit; the others end in "…". */}
                  <Show when={d() === 0} fallback={shownText(l)}>
                    <Slide text={shownText(l)} within={lines()[i() + 1] ? lines()[i() + 1].t - l.t : undefined} />
                  </Show>
                </button>
              );
            }}
          </For>
        </div>
      </div>
    </Show>
  );
}

const HEART = "M12 20.3s-7.6-4.6-9.2-9.4C1.7 7.6 3.9 4.5 7.2 4.5c2 0 3.6 1.1 4.8 2.8 1.2-1.7 2.8-2.8 4.8-2.8 3.3 0 5.5 3.1 4.4 6.4-1.6 4.8-9.2 9.4-9.2 9.4Z";

/** The ♥ of Apple Music: comes in with a spring, pops and fills when pressed,
 *  shrinks away when the button is gone. */
function FavoriteHeart(props: { catalog: Catalog; store: FavoriteStore }): JSX.Element {
  const t = (k: string) => props.catalog.t(k);
  const reduced = () => document.documentElement.hasAttribute("data-reduced") || matchMedia("(prefers-reduced-motion: reduce)").matches;
  const { shown, leaving } = linger(
    () => (props.store.heart() === "hidden" ? null : props.store.heart()),
    () => (reduced() ? 120 : 260),
  );
  // Each press that worked restarts the pop (a new key, a new element).
  return (
    <Show when={shown()}>
      {(heart) => (
        <button
          class="icon-button np-fav"
          data-heart={heart()}
          data-leaving={leaving() ? "" : undefined}
          data-busy={props.store.busy() ? "" : undefined}
          aria-label={heart() === "on" ? t("media.favoriteRemove") : t("media.favorite")}
          title={heart() === "on" ? t("media.favoriteRemove") : t("media.favorite")}
          aria-pressed={heart() === "on" ? true : heart() === "off" ? false : undefined}
          disabled={props.store.busy()}
          onClick={() => void props.store.toggle()}
        >
          <Show keyed when={props.store.pops() + 1}>
            {(n) => (
              <svg viewBox="0 0 24 24" data-pop={n > 1 ? "" : undefined}>
                <path d={HEART} />
              </svg>
            )}
          </Show>
        </button>
      )}
    </Show>
  );
}

function NoteGlyph(): JSX.Element {
  return (
    <svg viewBox="0 0 24 24" class="np-note">
      <path d="M17 3.5v10.3a3 3 0 1 1-1.6-2.66V7.3L9.6 8.6v7.2a3 3 0 1 1-1.6-2.66V6.2a.8.8 0 0 1 .62-.78l7.4-1.7a.8.8 0 0 1 .98.78Z" />
    </svg>
  );
}
