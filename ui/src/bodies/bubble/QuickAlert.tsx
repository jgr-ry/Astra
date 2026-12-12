// Quick alerts (M-6) inside the closed notch or island: the volume's bar,
// the microphone muted, a Bluetooth device, the output the sound now goes
// through, Caps Lock / Num Lock, Do not disturb, a screenshot's thumbnail
// flying to Files, "Copied", the internet gone (red) or back (green, with the
// Wi-Fi's name), a VPN up or down, a mode switched, an achievement earned
// (a trophy and confetti), a Focus on the iPhone and what the PC did for it,
// the iPhone's battery low or charging, «Siri: Pausa» (Siri or the Apple
// Watch asked the PC), «Copiado del iPhone», a note waiting for the iPhone,
// the user's AirPods connected (AirPodsPill.tsx), «Hola de nuevo» after
// unlocking (WelcomePill.tsx), and the smarter AirPods' three: the sound moved
// to them (with «Deshacer»), loud audio past the week's limit, AirPods left by
// the PC (AirPodsAlerts.tsx), and «Te quedaste en T2E5 · 31:20» (the same
// show started again, the player behind). The pill swells for it on its spring
// (Bubble.tsx), the content springs in with a little overshoot, and the pill
// settles back to what it showed once it goes (state/hud.ts). Still with
// reduced motion: no slide, no bounce, no flight.

import { Match, Show, Switch, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import type { Hud } from "../../state/hud";
import { formatTime } from "../../state/mediaTime";
import { episodeShort } from "../../state/watching";
import { AirPodsAlert } from "./AirPodsAlerts";
import { AirPodsPill } from "./AirPodsPill";
import { WelcomePill } from "./WelcomePill";
import "./quick.css";

const SPEAKER = "M4 9.5h3.2L11.5 6v12L7.2 14.5H4a1 1 0 0 1-1-1v-3a1 1 0 0 1 1-1Z";
const MIC = "M12 3.5a2.6 2.6 0 0 1 2.6 2.6v5.3a2.6 2.6 0 0 1-5.2 0V6.1A2.6 2.6 0 0 1 12 3.5ZM6.8 11.2a5.2 5.2 0 0 0 10.4 0M12 16.6v3.4M9 20h6";
/** A padlock: its shackle rises (open) when the lock key goes off. */
const LOCK_BODY = "M6.8 11.2h10.4a1.3 1.3 0 0 1 1.3 1.3v6.2a1.3 1.3 0 0 1-1.3 1.3H6.8a1.3 1.3 0 0 1-1.3-1.3v-6.2a1.3 1.3 0 0 1 1.3-1.3Z";
const LOCK_SHACKLE = "M8.7 11.2V8.4a3.3 3.3 0 0 1 6.6 0v2.8";
const MOON = "M19.6 14.6A7.9 7.9 0 0 1 9.4 4.4a7.9 7.9 0 1 0 10.2 10.2Z";
/** Sound going out to a device (waves over a triangle, as a phone draws a route). */
const ROUTE_WAVES = "M6.6 16.2a7.4 7.4 0 1 1 10.8 0M9.1 13.9a3.9 3.9 0 1 1 5.8 0";
const ROUTE_BASE = "M12 14.2l4.2 5.6H7.8Z";
/** Wi-Fi: three arcs (each pops in on its own when the internet is back) and a dot. */
const WIFI_ARCS = ["M9.4 15.4a3.7 3.7 0 0 1 5.2 0", "M6.6 12.5a7.7 7.7 0 0 1 10.8 0", "M3.8 9.6a11.7 11.7 0 0 1 16.4 0"];
const WIFI_SLASH = "M4.5 4.5l15 15";
const SHIELD = "M12 3.6l6.4 2.5v5.1c0 4.1-2.6 7.5-6.4 9.2-3.8-1.7-6.4-5.1-6.4-9.2V6.1Z";
const SHIELD_CHECK = "M9.3 12.1l1.9 1.9 3.6-3.8";
/** The modes' drawings (Trabajo, Juego, Noche, Normal): a briefcase, a pad, a moon with a star, a spark. */
const MODE_GLYPH: Record<string, string[]> = {
  work: ["M4.5 8.5h15a1 1 0 0 1 1 1v8.5a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1V9.5a1 1 0 0 1 1-1Z", "M9 8.5V6.6A1.1 1.1 0 0 1 10.1 5.5h3.8A1.1 1.1 0 0 1 15 6.6v1.9", "M3.5 13h17"],
  game: ["M8 8h8a4.2 4.2 0 0 1 4.1 5.1l-.7 3a1.9 1.9 0 0 1-3.2.9L14.6 15H9.4l-1.6 2a1.9 1.9 0 0 1-3.2-.9l-.7-3A4.2 4.2 0 0 1 8 8Z", "M8.3 10.6v3M6.8 12.1h3", "M15.6 11.3h.01M17.1 12.9h.01"],
  night: ["M18.6 14.8A7.2 7.2 0 0 1 9.2 5.4a7.2 7.2 0 1 0 9.4 9.4Z", "M17 4.2l.5 1.3 1.3.5-1.3.5-.5 1.3-.5-1.3-1.3-.5 1.3-.5Z"],
  normal: ["M12 4l1.6 4.9L18.5 10l-4.9 1.6L12 16.5l-1.6-4.9L5.5 10l4.9-1.1Z", "M18 15.5l.6 1.6 1.6.6-1.6.6-.6 1.6-.6-1.6-1.6-.6 1.6-.6Z"],
};
/** A trophy: the cup, its handles and its foot. */
const TROPHY = "M7.5 4.5h9v4.2a4.5 4.5 0 0 1-9 0ZM7.5 6H5.2a.7.7 0 0 0-.7.7c0 2 1.3 3.6 3.3 3.9M16.5 6h2.3a.7.7 0 0 1 .7.7c0 2-1.3 3.6-3.3 3.9M12 13.2v3.3M8.8 19.5h6.4M9.8 19.5l.5-3h3.4l.5 3";
/** An iPhone (its outline and the island at its top), and a battery: its
 *  body, its tip and a bolt while it charges. */
const IPHONE = "M8.3 3h7.4a1.8 1.8 0 0 1 1.8 1.8v14.4a1.8 1.8 0 0 1-1.8 1.8H8.3a1.8 1.8 0 0 1-1.8-1.8V4.8A1.8 1.8 0 0 1 8.3 3ZM10.6 5.4h2.8";
const BATTERY_BODY = "M4.2 8h13.1a1.4 1.4 0 0 1 1.4 1.4v5.2a1.4 1.4 0 0 1-1.4 1.4H4.2a1.4 1.4 0 0 1-1.4-1.4V9.4A1.4 1.4 0 0 1 4.2 8Z";
const BATTERY_TIP = "M20.6 10.6v2.8";
const BOLT = "M11.6 8.9 8.9 12.4h2.6l-.9 2.8 2.9-3.7h-2.6Z";
/** What came from the iPhone or goes to it: a sheet of text, a picture, a note. */
const CLIP_SHEET = "M6 3.5h8l4 4v13H6ZM9 11h6M9 14h6M9 17h4";
const PICTURE = "M4 5h16v14H4ZM4 16l4.5-4.5 3.5 3.5 2.5-2.5L20 17.5M15.5 9.2a1.3 1.3 0 1 0 0 .1";
const NOTE_SHEET = "M6 3.5h12v17H6ZM6 7.5h12M9 11.5h6M9 15h6";
/** A screen with a mark where the user stopped («Te quedaste en»). */
const SCREEN = "M4.5 5.5h15A1.5 1.5 0 0 1 21 7v9a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 16V7a1.5 1.5 0 0 1 1.5-1.5ZM9 20.5h6";
const SCREEN_BAR = "M6.5 14h11";
/** A browser window («Tu web está en localhost:5173»). */
const BROWSER = "M4.5 4.5h15A1.5 1.5 0 0 1 21 6v8.5M3 6a1.5 1.5 0 0 1 1.5-1.5M3 6v11a1.5 1.5 0 0 0 1.5 1.5H13M3 8.5h18";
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

export function QuickAlert(props: { hud: Hud; catalog: Catalog; until?: number }): JSX.Element {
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
        <Match when={h().kind === "output" && (h() as Extract<Hud, { kind: "output" }>)}>
          {(o) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-route" viewBox="0 0 24 24" aria-hidden="true">
                  <path class="qk-stroke" d={ROUTE_WAVES} />
                  <path class="qk-fill" d={ROUTE_BASE} />
                </svg>
              </span>
              <span class="qk-label">
                <span class="qk-soft">{t("outputVia")}</span> {o().name}
              </span>
            </>
          )}
        </Match>
        <Match when={h().kind === "lockKey" && (h() as Extract<Hud, { kind: "lockKey" }>)}>
          {(l) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-lock" viewBox="0 0 24 24" aria-hidden="true" data-open={l().on ? undefined : ""}>
                  <path class="qk-stroke qk-shackle" d={LOCK_SHACKLE} />
                  <path class="qk-stroke" d={LOCK_BODY} />
                  <text class="qk-lock-key" x="12" y="18.3" text-anchor="middle">
                    {l().key === "caps" ? "A" : "1"}
                  </text>
                </svg>
              </span>
              <span class="qk-label">{t(`${l().key}${l().on ? "On" : "Off"}`)}</span>
              <span class="qk-status" data-on={l().on ? "" : undefined} />
            </>
          )}
        </Match>
        <Match when={h().kind === "doNotDisturb" && (h() as Extract<Hud, { kind: "doNotDisturb" }>)}>
          {(d) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-moon" viewBox="0 0 24 24" aria-hidden="true" data-off={d().on ? undefined : ""}>
                  <path d={MOON} />
                </svg>
              </span>
              <span class="qk-label">{d().on ? t("dndOn") : t("dndOff")}</span>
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
        <Match when={h().kind === "offline"}>
          <span class="qk-slot qk-pop">
            <svg class="qk-glyph qk-wifi" viewBox="0 0 24 24" aria-hidden="true" data-off="">
              {WIFI_ARCS.map((d) => (
                <path class="qk-stroke" d={d} />
              ))}
              <circle class="qk-fill" cx="12" cy="18.4" r="1.35" />
              <path class="qk-stroke qk-slash" d={WIFI_SLASH} pathLength="1" />
            </svg>
          </span>
          <span class="qk-label">{t("offline")}</span>
          <span class="qk-status qk-red" />
        </Match>
        <Match when={h().kind === "online" && (h() as Extract<Hud, { kind: "online" }>)}>
          {(o) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-wifi" viewBox="0 0 24 24" aria-hidden="true">
                  {WIFI_ARCS.map((d, i) => (
                    <path class="qk-stroke qk-arc" d={d} style={{ "--k": i }} />
                  ))}
                  <circle class="qk-fill" cx="12" cy="18.4" r="1.35" />
                </svg>
              </span>
              <span class="qk-label">{t("online")}</span>
              <Show when={o().wifi} fallback={<span class="qk-status" data-on="" />}>
                {(name) => <span class="qk-value qk-soft qk-name">{name()}</span>}
              </Show>
            </>
          )}
        </Match>
        <Match when={h().kind === "vpn" && (h() as Extract<Hud, { kind: "vpn" }>)}>
          {(v) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-shield" viewBox="0 0 24 24" aria-hidden="true" data-off={v().on ? undefined : ""}>
                  <path class="qk-stroke" d={SHIELD} />
                  <Show when={v().on} fallback={<path class="qk-stroke" d="M9.6 9.8l4.8 4.8M14.4 9.8l-4.8 4.8" />}>
                    <path class="qk-stroke qk-check" d={SHIELD_CHECK} pathLength="1" />
                  </Show>
                </svg>
              </span>
              <span class="qk-label">{v().on ? t("vpnOn") : t("vpnOff")}</span>
              <Show when={v().name}>{(name) => <span class="qk-value qk-soft qk-name">{name()}</span>}</Show>
            </>
          )}
        </Match>
        <Match when={h().kind === "mode" && (h() as Extract<Hud, { kind: "mode" }>)}>
          {(m) => (
            <>
              <span class="qk-slot qk-pop">
                <span class="qk-mode-chip" data-mode={m().mode}>
                  <svg class="qk-glyph" viewBox="0 0 24 24" aria-hidden="true">
                    {(MODE_GLYPH[m().mode] ?? MODE_GLYPH.normal).map((d) => (
                      <path class="qk-stroke" d={d} />
                    ))}
                  </svg>
                </span>
              </span>
              <span class="qk-label qk-mode-name">{t(`mode.${m().mode}`)}</span>
              <span class="qk-value qk-soft">{m().mode === "normal" ? t("modeBack") : t("modeOn")}</span>
            </>
          )}
        </Match>
        <Match when={h().kind === "achievement" && (h() as Extract<Hud, { kind: "achievement" }>)}>
          {(a) => (
            <>
              <span class="qk-slot qk-trophy">
                <svg class="qk-glyph" viewBox="0 0 24 24" aria-hidden="true">
                  <path class="qk-stroke" d={TROPHY} />
                </svg>
                <span class="qk-confetti">
                  {[0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map((k) => (
                    <i style={{ "--k": String(k) }} />
                  ))}
                </span>
              </span>
              <span class="qk-label">
                <span class="qk-soft">{t("achievement")}</span> {props.catalog.t(`achievements.${a().id}.title`)}
              </span>
            </>
          )}
        </Match>
        <Match when={h().kind === "iphoneFocus" && (h() as Extract<Hud, { kind: "iphoneFocus" }>)}>
          {(f) => (
            <>
              <span class="qk-slot qk-pop">
                <span class="qk-focus-chip" data-did={f().did} data-off={f().on ? undefined : ""}>
                  <svg class="qk-glyph" viewBox="0 0 24 24" aria-hidden="true">
                    <path class="qk-stroke" d={IPHONE} />
                  </svg>
                  <svg class="qk-focus-moon" viewBox="0 0 24 24" aria-hidden="true">
                    <path d={MOON} />
                  </svg>
                </span>
              </span>
              <span class="qk-label qk-focus-name">
                {f().on || f().focus ? props.catalog.t(`bubble.quick.${f().on ? "iphoneFocusOn" : "iphoneFocusOff"}`, { focus: f().focus }) : t("iphoneFocusOffAny")}
              </span>
              <Show when={f().did !== "nothing"}>
                <span class="qk-value qk-soft qk-focus-did">
                  <span class="qk-arrow" aria-hidden="true">
                    {"→\u00a0"}
                  </span>
                  {f().did === "back" ? t("modeBack") : t(`iphoneDid.${f().did}`)}
                </span>
              </Show>
            </>
          )}
        </Match>
        <Match when={h().kind === "iphoneBattery" && (h() as Extract<Hud, { kind: "iphoneBattery" }>)}>
          {(b) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-battery" viewBox="0 0 24 24" aria-hidden="true" data-low={b().low ? "" : undefined} data-charging={b().charging ? "" : undefined}>
                  <path class="qk-stroke" d={BATTERY_BODY} />
                  <path class="qk-stroke" d={BATTERY_TIP} />
                  <rect class="qk-battery-level" x="4.4" y="9.6" height="4.8" rx="0.6" width={(12.7 * Math.max(4, Math.min(100, b().percent))) / 100} />
                  <Show when={b().charging}>
                    <path class="qk-bolt" d={BOLT} />
                  </Show>
                </svg>
              </span>
              <span class="qk-label">{b().low ? t("iphoneLow") : t("iphoneCharging")}</span>
              <span class="qk-value qk-battery-value" data-low={b().low ? "" : undefined} data-charging={b().charging ? "" : undefined}>
                {props.catalog.percent(b().percent)}
              </span>
            </>
          )}
        </Match>
        <Match when={h().kind === "siri" && (h() as Extract<Hud, { kind: "siri" }>)}>
          {(x) => (
            <>
              <span class="qk-slot qk-siri-slot" aria-hidden="true">
                <span class="qk-siri-orb">
                  <i />
                  <i />
                  <i />
                </span>
              </span>
              <span class="qk-label qk-siri-label">
                <span class="qk-soft">{t("siri")}</span> <span class="qk-siri-action">{t(`siriAction.${x().action}`)}</span>
              </span>
              <Show when={x().value !== null}>
                <span class="qk-value qk-siri-value">{props.catalog.percent(x().value!)}</span>
              </Show>
            </>
          )}
        </Match>
        <Match when={h().kind === "iphoneClipboard" && (h() as Extract<Hud, { kind: "iphoneClipboard" }>)}>
          {(x) => (
            <>
              <span class="qk-slot qk-pop">
                <span class="qk-handoff">
                  <svg class="qk-glyph" viewBox="0 0 24 24" aria-hidden="true">
                    <path class="qk-stroke" d={IPHONE} />
                  </svg>
                  <svg class="qk-handoff-card" viewBox="0 0 24 24" aria-hidden="true">
                    <path d={x().image ? PICTURE : CLIP_SHEET} />
                  </svg>
                </span>
              </span>
              <span class="qk-label qk-handoff-label">{t(x().image ? "iphoneClipImage" : "iphoneClip")}</span>
            </>
          )}
        </Match>
        <Match when={h().kind === "iphoneNote" && (h() as Extract<Hud, { kind: "iphoneNote" }>)}>
          {(x) => (
            <>
              <span class="qk-slot qk-pop">
                <span class="qk-handoff" data-out="">
                  <svg class="qk-glyph" viewBox="0 0 24 24" aria-hidden="true">
                    <path class="qk-stroke" d={IPHONE} />
                  </svg>
                  <svg class="qk-handoff-card" viewBox="0 0 24 24" aria-hidden="true">
                    <path d={NOTE_SHEET} />
                  </svg>
                </span>
              </span>
              <span class="qk-label qk-handoff-label">{t("iphoneNote")}</span>
              <span class="qk-value qk-soft">{props.catalog.t("bubble.quick.iphoneNoteWaiting", { count: x().pending })}</span>
            </>
          )}
        </Match>
        <Match when={h().kind === "airpods" && (h() as Extract<Hud, { kind: "airpods" }>)}>
          {(p) => <AirPodsPill hud={p()} until={props.until} catalog={props.catalog} />}
        </Match>
        <Match when={h().kind === "welcome" && (h() as Extract<Hud, { kind: "welcome" }>)}>
          {(w) => <WelcomePill hud={w()} until={props.until} catalog={props.catalog} />}
        </Match>
        <Match when={(h().kind === "airpodsRoute" || h().kind === "airpodsLoud" || h().kind === "airpodsLeft") && (h() as Extract<Hud, { kind: "airpodsRoute" | "airpodsLoud" | "airpodsLeft" }>)}>
          {(a) => <AirPodsAlert hud={a()} until={props.until} catalog={props.catalog} />}
        </Match>
        <Match when={h().kind === "watching" && (h() as Extract<Hud, { kind: "watching" }>)}>
          {(w) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-resume" viewBox="0 0 24 24" aria-hidden="true">
                  <path class="qk-stroke" d={SCREEN} />
                  <path class="qk-stroke qk-resume-bar" d={SCREEN_BAR} pathLength="1" />
                </svg>
              </span>
              <span class="qk-label qk-soft qk-resume-label" title={w().show}>
                {t("watching")}
              </span>
              <span class="qk-value qk-resume-at">
                {[episodeShort(props.catalog, w().season, w().episode), formatTime(w().positionMs)].filter(Boolean).join(" · ")}
              </span>
            </>
          )}
        </Match>
        <Match when={h().kind === "devServer" && (h() as Extract<Hud, { kind: "devServer" }>)}>
          {(d) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-dev-web" viewBox="0 0 24 24" aria-hidden="true">
                  <path class="qk-stroke" d={BROWSER} />
                  <circle class="qk-dev-dot" cx="18" cy="17" r="3.2" />
                </svg>
              </span>
              <span class="qk-label qk-soft qk-dev-label" title={d().project ?? d().name}>
                {t("devServerUp")}
              </span>
              <span class="qk-value qk-dev-at">{`localhost:${d().port}`}</span>
            </>
          )}
        </Match>
        <Match when={h().kind === "devServerDown" && (h() as Extract<Hud, { kind: "devServerDown" }>)}>
          {(d) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-dev-down" viewBox="0 0 24 24" aria-hidden="true">
                  <path class="qk-stroke" d={BROWSER} />
                  <circle class="qk-dev-bad" cx="18" cy="17" r="3.6" />
                  <path class="qk-dev-mark" d="M18 15.4v1.9M18 18.7v.05" />
                </svg>
              </span>
              <span class="qk-label qk-dev-label qk-dev-label-bad">{props.catalog.t("bubble.quick.devServerDown", { name: d().name })}</span>
              <span class="qk-value qk-dev-at">{`:${d().port}`}</span>
            </>
          )}
        </Match>
        <Match when={h().kind === "build" && (h() as Extract<Hud, { kind: "build" }>)}>
          {(b) => (
            <>
              <span class="qk-slot qk-pop">
                <svg class="qk-glyph qk-build" data-state={b().state} viewBox="0 0 24 24" aria-hidden="true">
                  <circle class="qk-build-ring" cx="12" cy="12" r="9" />
                  <Show
                    when={b().state === "ok"}
                    fallback={
                      <Show when={b().state === "failed"} fallback={<path class="qk-build-mark" d="M8 12h8" />}>
                        <path class="qk-build-mark" d="M9 9l6 6M15 9l-6 6" />
                      </Show>
                    }
                  >
                    <path class="qk-build-mark" d="M7.8 12.4l2.8 2.8 5.6-6" pathLength="1" />
                  </Show>
                </svg>
              </span>
              <span class="qk-label qk-soft qk-dev-label" title={b().label}>
                {b().label}
              </span>
              <span class="qk-value qk-dev-at" data-state={b().state}>
                {b().state === "ok"
                  ? props.catalog.t("bubble.quick.buildOk", { time: formatTime(b().elapsedMs) })
                  : b().state === "failed"
                    ? b().errors > 0
                      ? props.catalog.t("bubble.quick.buildErrors", { count: b().errors })
                      : props.catalog.t("bubble.quick.buildFailed")
                    : props.catalog.t("bubble.quick.buildEnded", { time: formatTime(b().elapsedMs) })}
              </span>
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
