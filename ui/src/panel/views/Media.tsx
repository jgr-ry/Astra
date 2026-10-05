// Now Playing: cover, title, artist, a running progress bar and the three
// controls, tinted with a colour taken from the cover.

import { createEffect, createSignal, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import type { MediaStore } from "../../state/media";
import { formatTime } from "../../state/mediaTime";
import type { ViewSpec } from "../Panel";
import "./media.css";

export const MEDIA_SIZE = { width: 420, height: 178 };

export function mediaView(catalog: Catalog, media: MediaStore, open: Accessor<boolean>): ViewSpec {
  return { id: "media", size: MEDIA_SIZE, render: () => <NowPlaying catalog={catalog} media={media} open={open} /> };
}

function NowPlaying(props: { catalog: Catalog; media: MediaStore; open: Accessor<boolean> }): JSX.Element {
  const t = (k: string) => props.catalog.t(k);
  const info = () => props.media.info();
  const [now, setNow] = createSignal(Date.now());

  // The clock only runs while the panel is open and the track plays.
  createEffect(() => {
    if (!props.open() || !info()?.playing) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    onCleanup(() => window.clearInterval(timer));
  });

  const position = () => props.media.position(now()) ?? 0;
  const duration = () => info()?.durationMs ?? null;
  const progress = () => {
    const d = duration();
    return d ? Math.min(1, position() / d) : 0;
  };

  return (
    <div class="np" style={{ "--accent": props.media.accent() }} data-playing={info()?.playing ? "" : undefined}>
      <div class="np-top">
        <div class="np-art">
          <Show when={props.media.artwork()} fallback={<NoteGlyph />}>
            {(src) => <img src={src()} alt="" draggable={false} />}
          </Show>
        </div>
        <div class="np-meta">
          <div class="np-title">{info()?.title ?? ""}</div>
          <div class="np-artist">{info()?.artist || info()?.app || ""}</div>
        </div>
        <div class="np-eq" aria-hidden="true">
          <span />
          <span />
          <span />
          <span />
        </div>
      </div>

      <div class="np-progress" data-unknown={duration() === null ? "" : undefined}>
        <span class="np-time">{formatTime(position())}</span>
        <div class="np-bar">
          <div class="np-fill" style={{ transform: `scaleX(${progress()})` }} />
        </div>
        <span class="np-time">-{formatTime(Math.max(0, (duration() ?? 0) - position()))}</span>
      </div>

      <div class="np-controls">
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
      </div>
    </div>
  );
}

function NoteGlyph(): JSX.Element {
  return (
    <svg viewBox="0 0 24 24" class="np-note">
      <path d="M17 3.5v10.3a3 3 0 1 1-1.6-2.66V7.3L9.6 8.6v7.2a3 3 0 1 1-1.6-2.66V6.2a.8.8 0 0 1 .62-.78l7.4-1.7a.8.8 0 0 1 .98.78Z" />
    </svg>
  );
}
