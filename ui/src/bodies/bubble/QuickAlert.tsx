// Quick alerts (M-6) inside the closed notch or island: the volume's bar,
// the microphone muted, a Bluetooth device, a screenshot's thumbnail flying
// to Files, "Copied". The pill swells for it (Bubble.tsx), the content slides
// in, and the pill settles back to what it showed once it goes
// (state/hud.ts). Still with reduced motion: no slide, no flight.

import { Match, Show, Switch, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import type { Hud } from "../../state/hud";
import "./quick.css";

const SPEAKER = "M4 9.5h3.2L11.5 6v12L7.2 14.5H4a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1Z";
const MIC = "M12 3.5a2.6 2.6 0 0 1 2.6 2.6v5.3a2.6 2.6 0 0 1-5.2 0V6.1A2.6 2.6 0 0 1 12 3.5ZM6.8 11.2a5.2 5.2 0 0 0 10.4 0M12 16.6v3.4M9 20h6";
const HEADPHONES = "M4.5 15v-2.5a7.5 7.5 0 0 1 15 0V15M4.5 14.5h2.2a.8.8 0 0 1 .8.8v3.4a.8.8 0 0 1-.8.8H5.5a1 1 0 0 1-1-1ZM19.5 14.5h-2.2a.8.8 0 0 0-.8.8v3.4a.8.8 0 0 0 .8.8h1.2a1 1 0 0 0 1-1Z";

function SpeakerGlyph(props: { level: number; muted: boolean }): JSX.Element {
  return (
    <svg class="qk-glyph" viewBox="0 0 24 24" aria-hidden="true">
      <path class="qk-fill" d={SPEAKER} />
      <Show
        when={!props.muted}
        fallback={<path class="qk-stroke qk-cross" d="M15 9.5l5 5M20 9.5l-5 5" />}
      >
        <Show when={props.level > 0}>
          <path class="qk-stroke" d="M14.5 9.5a3.5 3.5 0 0 1 0 5" />
        </Show>
        <Show when={props.level > 50}>
          <path class="qk-stroke" d="M17 7.2a6.8 6.8 0 0 1 0 9.6" />
        </Show>
      </Show>
    </svg>
  );
}

export function QuickAlert(props: { hud: Hud; catalog: Catalog }): JSX.Element {
  const t = (k: string) => props.catalog.t(`bubble.quick.${k}`);
  const h = () => props.hud;
  return (
    <span class="qk" data-kind={h().kind}>
      <Switch>
        <Match when={h().kind === "volume" && (h() as Extract<Hud, { kind: "volume" }>)}>
          {(v) => (
            <>
              <span class="qk-slot">
                <SpeakerGlyph level={v().volume} muted={v().muted} />
              </span>
              <span class="qk-bar" data-muted={v().muted ? "" : undefined} role="presentation">
                <i style={{ width: `${v().muted ? 0 : Math.max(0, Math.min(100, v().volume))}%` }} />
              </span>
              <span class="qk-value">{v().muted ? t("muted") : String(v().volume)}</span>
            </>
          )}
        </Match>
        <Match when={h().kind === "mic" && (h() as Extract<Hud, { kind: "mic" }>)}>
          {(m) => (
            <>
              <span class="qk-slot">
                <svg class="qk-glyph qk-mic" viewBox="0 0 24 24" aria-hidden="true" data-muted={m().muted ? "" : undefined}>
                  <path class="qk-stroke" d={MIC} />
                  <Show when={m().muted}>
                    <path class="qk-stroke qk-cross" d="M4.5 4.5l15 15" />
                  </Show>
                </svg>
              </span>
              <span class="qk-label">{m().muted ? t("micMuted") : t("micOn")}</span>
              <span class="qk-status" data-on={m().muted ? undefined : ""} />
            </>
          )}
        </Match>
        <Match when={h().kind === "bluetooth" && (h() as Extract<Hud, { kind: "bluetooth" }>)}>
          {(b) => (
            <>
              <span class="qk-slot">
                <svg class="qk-glyph qk-bt" viewBox="0 0 24 24" aria-hidden="true" data-off={b().connected ? undefined : ""}>
                  <path class="qk-stroke" d={HEADPHONES} />
                </svg>
              </span>
              <span class="qk-label">{b().name}</span>
              <span class="qk-value qk-soft" data-on={b().connected ? "" : undefined}>
                {b().connected ? t("connected") : t("disconnected")}
              </span>
            </>
          )}
        </Match>
        <Match when={h().kind === "screenshot" && (h() as Extract<Hud, { kind: "screenshot" }>)}>
          {(s) => (
            <>
              <span class="qk-slot">
                <Show
                  when={s().thumb}
                  fallback={
                    <span class="qk-thumb qk-thumb-empty">
                      <svg viewBox="0 0 24 24" aria-hidden="true">
                        <path class="qk-stroke" d="M4 7.5h3l1.5-2h7l1.5 2h3v11H4ZM12 9.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z" />
                      </svg>
                    </span>
                  }
                >
                  {(src) => <img class="qk-thumb" src={src()} alt="" draggable={false} />}
                </Show>
              </span>
              <span class="qk-gap" />
              <span class="qk-value qk-soft">{t("shot")}</span>
            </>
          )}
        </Match>
        <Match when={h().kind === "copied"}>
          <span class="qk-slot">
            <svg class="qk-glyph qk-copied" viewBox="0 0 24 24" aria-hidden="true">
              <path class="qk-stroke" d="M8.5 8.5V6a1.5 1.5 0 0 1 1.5-1.5h8A1.5 1.5 0 0 1 19.5 6v8a1.5 1.5 0 0 1-1.5 1.5h-2.5M6 8.5h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 14 19.5H6A1.5 1.5 0 0 1 4.5 18v-8A1.5 1.5 0 0 1 6 8.5Z" />
            </svg>
          </span>
          <span class="qk-gap" />
          <span class="qk-value">{t("copied")}</span>
        </Match>
      </Switch>
    </span>
  );
}
