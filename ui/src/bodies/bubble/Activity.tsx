// Notch and island modes: what is going on, in a few pixels inside the closed shape — the
// cover and a level meter while music plays (and, between them, the line being
// sung when the words are known), a spinner while Claude Code works, an orange
// dot when it needs you, or the time. What shows, and in which order, is the
// user's choice (panel/notch.ts).

import { Match, Show, Switch, type JSX } from "solid-js";
import { WeatherIcon } from "../../shared/WeatherIcon";
import { Rolling } from "../../shared/Rolling";
import { Slide } from "../../shared/Slide";
import type { Carrier, LiveSource, LiveTone, ParcelStatus } from "../../shared/bridge";

export type Activity =
  /** Music: the cover, the level meter and, when known, the line being sung. */
  | { kind: "media"; artwork: string | null; playing: boolean; accent: string; lyric?: string | null }
  /** `label`: which project, and what it is doing now ("astra · notch.ts"). */
  | { kind: "agent"; state: "working" | "attention" | "done" | "error"; label?: string }
  /** A note is waiting: one of the user's reminders, an event about to
   *  begin, or (no `of`) an automation's note or unread notifications —
   *  with the logo of the newest one's app when it is known (`logo`). */
  | { kind: "notice"; of?: "reminder" | "event"; logo?: string }
  /** The time (when the user put the clock in the notch). */
  | { kind: "clock"; time: string }
  /** The timer counting down: what is left, and a ring that empties as it goes. */
  | { kind: "timer"; left: string; done: number; paused: boolean }
  /** An event starts soon: how long until it. */
  | { kind: "event"; soon: string }
  /** The weather now: a small drawing and the temperature as shown. */
  | { kind: "weather"; code: number; day: boolean; temp: string }
  /** The battery while it is used or charged: the level, filling or low. */
  | { kind: "battery"; percent: number; text: string; charging: boolean; low: boolean }
  /** A call: an app using the microphone (or the camera: `video`), and for
   *  how long ("12:34"); or (`state`) one ringing — who, a green phone that
   *  shakes — or one missed — who, a red phone. */
  | { kind: "call"; name: string; elapsed: string; video: boolean; state?: "ringing" | "missed" }
  /** The next event from 15 minutes before it ("en 5 min"), then what is
   *  left of it (`live`, "quedan 20 min"). */
  | { kind: "meeting"; title: string; text: string; live: boolean }
  /** The stopwatch counting up ("03:12"). */
  | { kind: "stopwatch"; elapsed: string }
  /** A browser download going on: its name, how much so far ("340 MB")
   *  under a shimmer (no total is known); `done`: a short check. */
  | { kind: "download"; name: string; size: string; done: boolean }
  /** Steam bringing a game in: its cover inside a ring of how far (0–1), its
   *  name, and the speed (or how far, until the speed is known). */
  | { kind: "steam"; name: string; cover: string | null; done: number; text: string }
  /** A countdown: a flag, its name and the days left; on its day, a party. */
  | { kind: "countdown"; name: string; text: string; today: boolean }
  /** The phone sending or receiving: which way, a ring of how much is done
   *  (0–1) and "45 %". */
  | { kind: "phone"; label: string; done: number; text: string; sending: boolean }
  /** A Bluetooth device low on battery: its name and "15 %". */
  | { kind: "device"; name: string; percent: number; text: string }
  /** The screen being recorded: a red dot that pulses and how long
   *  ("00:42"); `saving`: the file being finished (the dot still). */
  | { kind: "recording"; elapsed: string; saving: boolean }
  /** A live integration (state/live.ts): a workflow running or done, a
   *  deploy, a payment ("+29,00 €" as `value`), a booking. `id` opens it. */
  | { kind: "live"; id: string; source: LiveSource; tone: LiveTone; label: string; value: string | null; news: boolean }
  /** A parcel (from a shop's or courier's notification `id`): a box in the
   *  carrier's colour (a van while out for delivery, a check once
   *  delivered), the carrier's name and the status ("En reparto"). */
  | { kind: "parcel"; id: number; carrier: Carrier; status: ParcelStatus; label: string; text: string }
  /** Printing: a printer in a ring of how far (0–1; `null` not known: it
   *  turns), the document and "3/12"; `done`: a green check pops, "Impreso";
   *  `problem`: red, the printer's name and what is wrong ("Sin papel"). */
  | { kind: "printer"; state: "printing" | "done" | "problem"; label: string; text: string; done: number | null }
  /** «Para programar»: a build going on (`build`: «cargo (astra)», how long,
   *  a ring of how far when its tool says, spinning when not), or the local
   *  servers up (`server`: a green dot that breathes, «tienda», «:5173»). */
  | { kind: "dev"; what: "build" | "server"; action: "build" | "test" | "lint" | null; label: string; text: string; done: number | null };

/** Each carrier's colour (its brand's), for the box in the pill. */
export const CARRIER_COLOUR: Record<Carrier, string> = {
  amazon: "#ff9900",
  correos: "#ffcd00",
  seur: "#00a7e1",
  mrw: "#e2001a",
  gls: "#1d4ed8",
  dhl: "#ffcc00",
  ups: "#ffb500",
  inpost: "#ffcb04",
  aliexpress: "#ff4747",
  shein: "#f2f2f2",
  vinted: "#09b1ba",
  wallapop: "#13c1ac",
};

/** The words between the glyph and the value, when the activity has some. */
function labelOf(a: Activity): { text: string; accent?: string } | null {
  if (a.kind === "media" && a.lyric) return { text: a.lyric, accent: a.accent };
  if (a.kind === "call") return { text: a.name };
  if (a.kind === "meeting") return { text: a.title };
  if (a.kind === "download") return { text: a.name };
  if (a.kind === "steam") return { text: a.name };
  if (a.kind === "countdown") return { text: a.name };
  if (a.kind === "phone") return { text: a.label };
  if (a.kind === "device") return { text: a.name };
  if (a.kind === "agent" && a.label) return { text: a.label };
  if (a.kind === "live") return { text: a.label };
  if (a.kind === "parcel") return { text: a.label };
  if (a.kind === "printer") return { text: a.label };
  if (a.kind === "dev") return { text: a.label };
  return null;
}

/** The value at the right end of the pill, when it is a text that rolls. */
function valueOf(a: Activity): { text: string; low?: boolean; ticks?: boolean } | null {
  // `ticks`: it changes every second or faster (a counter, a download's
  // size): plain text, not rolling digits — the closed pill can show one for
  // hours, and a roll each second kept it animating half the time.
  switch (a.kind) {
    case "clock":
      return { text: a.time };
    case "timer":
      return { text: a.left, ticks: true };
    case "event":
      return { text: a.soon };
    case "weather":
      return { text: a.temp };
    case "battery":
      return { text: a.text, low: a.low };
    case "call":
      return a.state ? null : { text: a.elapsed, ticks: true };
    case "stopwatch":
      return { text: a.elapsed, ticks: true };
    case "meeting":
      return { text: a.text };
    case "download":
      return { text: a.size, ticks: true };
    case "phone":
    case "steam":
      return { text: a.text, ticks: true };
    case "countdown":
      return { text: a.text };
    case "device":
      return { text: a.text, low: true };
    case "recording":
      return { text: a.elapsed, ticks: true };
    case "live":
      return a.value ? { text: a.value } : null;
    case "parcel":
      return { text: a.text, low: a.status === "failed" };
    case "printer":
      return a.text ? { text: a.text, low: a.state === "problem" } : null;
    case "dev":
      return { text: a.text, ticks: a.what === "build" };
    default:
      return null;
  }
}

/** The small drawing of one activity: the cover, a glyph, the timer's ring… (the first slot). */
function Glyph(props: { a: Activity }): JSX.Element {
  const a = () => props.a;
  return (
    <Switch>
      <Match when={a().kind === "media" && (a() as Extract<Activity, { kind: "media" }>)}>
        {(m) => (
          <Show
            keyed
            when={m().artwork}
            fallback={
              <svg class="act-glyph" viewBox="0 0 24 24" aria-hidden="true">
                <path d="M15 4v10.5a2.5 2.5 0 1 1-1.6-2.33V7.2L9.6 8v7.5A2.5 2.5 0 1 1 8 13.17V6.4Z" />
              </svg>
            }
          >
            {(src) => <img class="act-cover" src={src} alt="" draggable={false} />}
          </Show>
        )}
      </Match>
      <Match when={a().kind === "agent"}>
        <svg class="act-glyph" viewBox="0 0 24 24" aria-hidden="true">
          <path class="act-stroke" d="M5 7l4 5-4 5M11 17h8" />
        </svg>
      </Match>
      <Match when={a().kind === "notice" && (a() as Extract<Activity, { kind: "notice" }>).logo}>
        {(logo) => <img class="act-cover act-logo" src={logo()} alt="" draggable={false} onError={(e) => (e.currentTarget.style.visibility = "hidden")} />}
      </Match>
      <Match when={a().kind === "notice" && (a() as Extract<Activity, { kind: "notice" }>)}>
        {(n) => (
          <svg class="act-glyph act-notice" data-of={n().of} viewBox="0 0 24 24" aria-hidden="true">
            {/* The same drawings as the note itself (panel/views/Notice.tsx). */}
            <path
              d={
                n().of === "reminder"
                  ? "M12 3.2a1.3 1.3 0 0 1 1.3 1.3v.6a6 6 0 0 1 4.7 5.9v4.2l1.6 2.1a.8.8 0 0 1-.6 1.3H5a.8.8 0 0 1-.6-1.3L6 15.2V11a6 6 0 0 1 4.7-5.9v-.6A1.3 1.3 0 0 1 12 3.2ZM9.8 19.8h4.4a2.2 2.2 0 0 1-4.4 0Z"
                  : n().of === "event"
                    ? "M7.5 3.5a1 1 0 0 1 1 1V5h7v-.5a1 1 0 1 1 2 0V5h.5A2.5 2.5 0 0 1 20.5 7.5v10A2.5 2.5 0 0 1 18 20H6a2.5 2.5 0 0 1-2.5-2.5v-10A2.5 2.5 0 0 1 6 5h.5v-.5a1 1 0 0 1 1-1ZM5.5 10v7.5c0 .3.2.5.5.5h12c.3 0 .5-.2.5-.5V10Z"
                    : "M13 3 5 13.5h6L10 21l8-10.5h-6Z"
              }
            />
          </svg>
        )}
      </Match>
      <Match when={a().kind === "timer" && (a() as Extract<Activity, { kind: "timer" }>)}>
        {(tm) => (
          <svg class="act-glyph act-ring" viewBox="0 0 24 24" aria-hidden="true" data-paused={tm().paused ? "" : undefined}>
            <circle cx="12" cy="12" r="8.5" class="act-ring-track" />
            <circle cx="12" cy="12" r="8.5" class="act-ring-done" stroke-dasharray="53.4" stroke-dashoffset={String(53.4 * tm().done)} />
          </svg>
        )}
      </Match>
      <Match when={a().kind === "event"}>
        <svg class="act-glyph" viewBox="0 0 24 24" aria-hidden="true">
          <path class="act-stroke" d="M5 6.5h14v13H5ZM5 10.5h14M9 4v4M15 4v4" />
        </svg>
      </Match>
      <Match when={a().kind === "call" && (a() as Extract<Activity, { kind: "call" }>)}>
        {(c) => (
          <svg class="act-glyph act-call" data-state={c().state} viewBox="0 0 24 24" aria-hidden="true">
            <path
              d={
                c().video
                  ? "M4 6.5h10a2 2 0 0 1 2 2v1.6l3.4-2.3a1 1 0 0 1 1.6.8v6.8a1 1 0 0 1-1.6.8L16 13.9v1.6a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2Z"
                  : "M6.6 10.8a15.1 15.1 0 0 0 6.6 6.6l2.2-2.2a1 1 0 0 1 1-.25c1.1.37 2.3.57 3.6.57a1 1 0 0 1 1 1V20a1 1 0 0 1-1 1A17 17 0 0 1 3 4a1 1 0 0 1 1-1h3.5a1 1 0 0 1 1 1c0 1.25.2 2.45.57 3.57a1 1 0 0 1-.25 1Z"
              }
            />
          </svg>
        )}
      </Match>
      <Match when={a().kind === "meeting" && (a() as Extract<Activity, { kind: "meeting" }>)}>
        {(m) => (
          <svg class="act-glyph act-meeting" viewBox="0 0 24 24" aria-hidden="true" data-live={m().live ? "" : undefined}>
            <path class="act-stroke" d="M5 6.5h14v13H5ZM5 10.5h14M9 4v4M15 4v4" />
          </svg>
        )}
      </Match>
      <Match when={a().kind === "stopwatch"}>
        <svg class="act-glyph act-stopwatch" viewBox="0 0 24 24" aria-hidden="true">
          <path class="act-stroke" d="M12 6a7 7 0 1 0 0 14 7 7 0 0 0 0-14ZM12 9.5V13l2.2 1.5M10 3h4M18 6.5l1.3-1.3" />
        </svg>
      </Match>
      <Match when={a().kind === "download" && (a() as Extract<Activity, { kind: "download" }>)}>
        {(d) => (
          <Show
            when={!d().done}
            fallback={
              <svg class="act-glyph act-done" viewBox="0 0 24 24" aria-hidden="true">
                <circle cx="12" cy="12" r="9" />
                <path class="act-stroke" d="M7.8 12.4l2.8 2.8 5.6-6" />
              </svg>
            }
          >
            <svg class="act-glyph act-download" viewBox="0 0 24 24" aria-hidden="true">
              <path class="act-stroke" d="M12 3.5v10M8 9.8l4 4 4-4" />
              <rect class="act-download-track" x="4" y="18" width="16" height="2.6" rx="1.3" />
              <rect class="act-download-shine" x="4" y="18" width="7" height="2.6" rx="1.3" />
            </svg>
          </Show>
        )}
      </Match>
      <Match when={a().kind === "countdown" && (a() as Extract<Activity, { kind: "countdown" }>)}>
        {(cd) => (
          <svg class="act-glyph act-countdown" data-today={cd().today ? "" : undefined} viewBox="0 0 24 24" aria-hidden="true">
            <path class="act-stroke" d="M6 21V4M6 4.5c3-1.8 5.4 1.6 8.6 0 1.3-.6 2.4-.7 3.4-.5v8.6c-1-.2-2.1-.1-3.4.5-3.2 1.6-5.6-1.8-8.6 0" />
          </svg>
        )}
      </Match>
      <Match when={a().kind === "steam" && (a() as Extract<Activity, { kind: "steam" }>)}>
        {(st) => (
          <svg class="act-glyph act-ring act-steam" viewBox="0 0 24 24" aria-hidden="true">
            <defs>
              <clipPath id="act-steam-clip">
                <circle cx="12" cy="12" r="7" />
              </clipPath>
            </defs>
            <circle cx="12" cy="12" r="9.5" class="act-ring-track" />
            <circle cx="12" cy="12" r="9.5" class="act-ring-done" stroke-dasharray="59.7" stroke-dashoffset={String(59.7 * (1 - Math.min(1, Math.max(0, st().done))))} />
            <Show when={st().cover} fallback={<path class="act-steam-mark" d="M12 6.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11Zm0 2.6a2.9 2.9 0 1 1 0 5.8 2.9 2.9 0 0 1 0-5.8Z" />}>
              {(src) => <image href={src()} x="2" y="5" width="20" height="14" preserveAspectRatio="xMidYMid slice" clip-path="url(#act-steam-clip)" />}
            </Show>
          </svg>
        )}
      </Match>
      <Match when={a().kind === "phone" && (a() as Extract<Activity, { kind: "phone" }>)}>
        {(ph) => (
          <svg class="act-glyph act-ring act-phone" viewBox="0 0 24 24" aria-hidden="true">
            <circle cx="12" cy="12" r="9.5" class="act-ring-track" />
            <circle cx="12" cy="12" r="9.5" class="act-ring-done" stroke-dasharray="59.7" stroke-dashoffset={String(59.7 * (1 - Math.min(1, Math.max(0, ph().done))))} />
            <path class="act-phone-body" d="M9.6 6.8h4.8a1 1 0 0 1 1 1v8.4a1 1 0 0 1-1 1H9.6a1 1 0 0 1-1-1V7.8a1 1 0 0 1 1-1Z" />
          </svg>
        )}
      </Match>
      <Match when={a().kind === "device" && (a() as Extract<Activity, { kind: "device" }>)}>
        {(dv) => (
          <svg class="act-glyph act-battery act-device" viewBox="0 0 24 24" aria-hidden="true" data-low="">
            <rect class="act-battery-case" x="2.5" y="7" width="17" height="10" rx="2.5" />
            <path class="act-battery-cap" d="M20.5 10.5v3" />
            <rect class="act-battery-level" x="4.5" y="9" width={String(Math.max(1.2, 13 * Math.min(1, Math.max(0, dv().percent / 100))))} height="6" rx="1" />
          </svg>
        )}
      </Match>
      <Match when={a().kind === "recording" && (a() as Extract<Activity, { kind: "recording" }>)}>
        {(r) => (
          <svg class="act-glyph act-rec" viewBox="0 0 24 24" aria-hidden="true" data-saving={r().saving ? "" : undefined}>
            <circle class="act-rec-halo" cx="12" cy="12" r="9" />
            <circle class="act-rec-dot" cx="12" cy="12" r="6" />
          </svg>
        )}
      </Match>
      <Match when={a().kind === "live" && (a() as Extract<Activity, { kind: "live" }>)}>
        {(l) => (
          <svg class="act-glyph act-live" data-source={l().source} data-tone={l().tone} viewBox="0 0 24 24" aria-hidden="true">
            <Switch>
              <Match when={l().source === "ci"}>
                {/* A workflow: three steps joined. */}
                <path class="act-stroke" d="M6.5 5.5v13M6.5 9.5c0 3 2 4 5 4h2M17.5 9a2.5 2.5 0 1 1 0-.01ZM6.5 5.5a1.6 1.6 0 1 1 0-.01M17.5 16a2.5 2.5 0 1 1 0-.01" />
              </Match>
              <Match when={l().source === "deploy"}>
                <path d="M12 4.2 20.6 19H3.4Z" />
              </Match>
              <Match when={l().source === "money"}>
                {/* A coin. */}
                <circle class="act-live-coin" cx="12" cy="12" r="8.6" />
                <path class="act-stroke act-live-coin-mark" d="M14.8 8.6a3.9 3.9 0 1 0 0 6.8M7.8 11h5M7.8 13.2h5" />
              </Match>
              <Match when={l().source === "booking"}>
                <path class="act-stroke" d="M5 6.5h14v13H5ZM5 10.5h14M9 4v4M15 4v4" />
              </Match>
            </Switch>
          </svg>
        )}
      </Match>
      <Match when={a().kind === "parcel" && (a() as Extract<Activity, { kind: "parcel" }>)}>
        {(pc) => (
          <svg class="act-glyph act-parcel" data-status={pc().status} viewBox="0 0 24 24" aria-hidden="true" style={{ "--carrier": CARRIER_COLOUR[pc().carrier] }}>
            <Show
              when={pc().status === "out"}
              fallback={
                <>
                  {/* A box, its lid's seam and the tape. */}
                  <path class="act-parcel-box" d="M4 8.2 12 4.5l8 3.7v8.6L12 20.5l-8-3.7Z" />
                  <path class="act-parcel-seam" d="M4 8.2l8 3.7 8-3.7M12 11.9v8.6M8 6.3l8 3.7" />
                </>
              }
            >
              {/* A van on its way. */}
              <path class="act-parcel-box" d="M2.8 7.5h10.4v8.6H2.8ZM13.2 10h3.9l3.1 3v3.1h-7Z" />
              <circle class="act-parcel-wheel" cx="6.6" cy="17.2" r="1.9" />
              <circle class="act-parcel-wheel" cx="16.6" cy="17.2" r="1.9" />
            </Show>
            <Show when={pc().status === "delivered"}>
              <circle class="act-parcel-badge" cx="18.2" cy="17.6" r="4.6" />
              <path class="act-parcel-tick" d="M16.2 17.7l1.4 1.4 2.6-2.8" />
            </Show>
            <Show when={pc().status === "failed"}>
              <circle class="act-parcel-badge act-parcel-bad" cx="18.2" cy="17.6" r="4.6" />
              <path class="act-parcel-tick" d="M18.2 15.4v2.6M18.2 19.8v.1" />
            </Show>
          </svg>
        )}
      </Match>
      <Match when={a().kind === "printer" && (a() as Extract<Activity, { kind: "printer" }>)}>
        {(pr) => (
          <Show
            when={pr().state === "printing"}
            fallback={
              <Show
                when={pr().state === "done"}
                fallback={
                  <svg class="act-glyph act-printer-alert" viewBox="0 0 24 24" aria-hidden="true">
                    <path class="act-printer-body" d="M7 9V4.8c0-.4.3-.8.8-.8h8.4c.5 0 .8.4.8.8V9M6.5 17H5a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-1.5M7.5 14.5h9V20h-9Z" />
                    <circle class="act-printer-badge" cx="18.6" cy="6" r="4.4" />
                    <path class="act-printer-mark" d="M18.6 3.9v2.6M18.6 8.1v.05" />
                  </svg>
                }
              >
                <svg class="act-glyph act-done act-printer-done" viewBox="0 0 24 24" aria-hidden="true">
                  <circle cx="12" cy="12" r="9" />
                  <path class="act-stroke" d="M7.8 12.4l2.8 2.8 5.6-6" />
                </svg>
              </Show>
            }
          >
            <svg class="act-glyph act-ring act-printer" data-unknown={pr().done === null ? "" : undefined} viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9.5" class="act-ring-track" />
              <circle cx="12" cy="12" r="9.5" class="act-ring-done" stroke-dasharray="59.7" stroke-dashoffset={String(pr().done === null ? 59.7 * 0.72 : 59.7 * (1 - Math.min(1, Math.max(0, pr().done!))))} />
              {/* A sheet with its corner folded: the pages going through. */}
              <path class="act-printer-sheet" d="M9.4 6.6h3.6l2.6 2.6v7.4a.8.8 0 0 1-.8.8H9.4a.8.8 0 0 1-.8-.8V7.4a.8.8 0 0 1 .8-.8Z" />
              <path class="act-printer-fold" d="M13 6.8v2.4h2.4M10.4 12.2h3.2M10.4 14.4h3.2" />
            </svg>
          </Show>
        )}
      </Match>
      <Match when={a().kind === "dev" && (a() as Extract<Activity, { kind: "dev" }>)}>
        {(d) => (
          <Show
            when={d().what === "build"}
            fallback={
              <svg class="act-glyph act-dev-server" viewBox="0 0 24 24" aria-hidden="true">
                <path class="act-stroke" d="M4.5 5h15A1.5 1.5 0 0 1 21 6.5v11a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5v-11A1.5 1.5 0 0 1 4.5 5ZM3 9h18" />
                <circle class="act-dev-live" cx="17" cy="14.5" r="2.4" />
              </svg>
            }
          >
            <svg class="act-glyph act-ring act-dev-build" data-unknown={d().done === null ? "" : undefined} viewBox="0 0 24 24" aria-hidden="true">
              <circle cx="12" cy="12" r="9.5" class="act-ring-track" />
              <circle cx="12" cy="12" r="9.5" class="act-ring-done" stroke-dasharray="59.7" stroke-dashoffset={String(d().done === null ? 59.7 * 0.72 : 59.7 * (1 - Math.min(1, Math.max(0, d().done!))))} />
              {/* </>: code being built. */}
              <path class="act-dev-code" d="M9.6 9.2 7 12l2.6 2.8M14.4 9.2 17 12l-2.6 2.8M12.9 8.6l-1.8 6.8" />
            </svg>
          </Show>
        )}
      </Match>
      <Match when={a().kind === "clock"}>
        <svg class="act-glyph" viewBox="0 0 24 24" aria-hidden="true">
          <path class="act-stroke" d="M12 7v5l3 2M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17Z" />
        </svg>
      </Match>
      <Match when={a().kind === "weather" && (a() as Extract<Activity, { kind: "weather" }>)}>
        {(w) => (
          <span class="act-glyph act-wx">
            <WeatherIcon code={w().code} day={w().day} />
          </span>
        )}
      </Match>
      <Match when={a().kind === "battery" && (a() as Extract<Activity, { kind: "battery" }>)}>
        {(b) => (
          <svg class="act-glyph act-battery" viewBox="0 0 24 24" aria-hidden="true" data-low={b().low ? "" : undefined} data-charging={b().charging ? "" : undefined}>
            <rect class="act-battery-case" x="2.5" y="7" width="17" height="10" rx="2.5" />
            <path class="act-battery-cap" d="M20.5 10.5v3" />
            <rect class="act-battery-level" x="4.5" y="9" width={String(Math.max(0.6, 13 * Math.min(1, Math.max(0, b().percent / 100))))} height="6" rx="1" />
            <Show when={b().charging}>
              <path class="act-battery-bolt" d="M12.5 8.5 9.5 12.6h2.6l-.8 3 3-4.1h-2.6Z" />
            </Show>
          </svg>
        )}
      </Match>
    </Switch>
  );
}

/** A live item's tone as the agents' status drawing (a spinner, ✓, ✗, !). */
const LIVE_STATUS: Record<LiveTone, string> = { running: "working", ok: "done", fail: "error", warn: "attention" };

/** What decides that the activity is a new one (music → timer, an agent that
 *  finished): the drawings swap in with a small pop; the same one (the next
 *  second of a timer, another cover) updates in place. */
function kindOf(a: Activity | null): string | null {
  if (!a) return null;
  if (a.kind === "download") return a.done ? "download-done" : "download";
  // Each run, deploy or piece of news pops in on its own (a result after the spinner too).
  if (a.kind === "live") return `live-${a.id}-${a.tone}`;
  if (a.kind === "parcel") return `parcel-${a.id}-${a.status}`;
  // Printing → the check → a problem: each pops in on its own.
  if (a.kind === "printer") return `printer-${a.state}`;
  // A build and the servers each pop in on their own.
  if (a.kind === "dev") return `dev-${a.what}`;
  return a.kind === "agent" ? `agent-${a.state}` : a.kind;
}

/** A notch segment (the second or third thing at once): the drawing and,
 *  when it is short enough to fit (panel/notch.ts `notchSideOf`), its value. */
export function ActivitySegment(props: { activity: Activity | null; value: boolean }): JSX.Element {
  return (
    <Show keyed when={kindOf(props.activity)}>
      {(_kind) => (
        <Show when={props.activity}>
          {(a) => (
            <>
              <span class="act-slot">
                <Glyph a={a()} />
              </span>
              <Show when={props.value && valueOf(a())}>
                {(v) => (
                  <span class="act-time act-seg-value" data-low={v().low ? "" : undefined}>
                    <Rolling text={v().text} still={v().ticks} />
                  </span>
                )}
              </Show>
            </>
          )}
        </Show>
      )}
    </Show>
  );
}

/** The drawing alone, for the island's side bubble (a second activity). */
export function ActivityGlyph(props: { activity: Activity | null }): JSX.Element {
  return (
    <Show keyed when={kindOf(props.activity)}>
      {(_kind) => (
        <Show when={props.activity}>
          {(a) => (
            <span class="act-slot">
              <Glyph a={a()} />
            </span>
          )}
        </Show>
      )}
    </Show>
  );
}

export function ActivityGlyphs(props: { activity: Activity | null }): JSX.Element {
  return (
    <Show keyed when={kindOf(props.activity)}>
      {(_kind) => (
        <Show when={props.activity}>
          {(a) => (
            <>
              <span class="act-slot">
                <Glyph a={a()} />
              </span>
              <Show when={labelOf(a())}>
                {(label) => (
                  <Show keyed when={label().text}>
                    {(text) => (
                      <span class="act-lyric" data-kind={a().kind} data-state={a().kind === "call" ? (a() as Extract<Activity, { kind: "call" }>).state : a().kind === "printer" ? (a() as Extract<Activity, { kind: "printer" }>).state : undefined} style={label().accent ? { "--accent": label().accent } : undefined}>
                        <Slide text={text} />
                      </span>
                    )}
                  </Show>
                )}
              </Show>
              <span class="act-slot">
                <Switch>
                  <Match when={a().kind === "media" && (a() as Extract<Activity, { kind: "media" }>)}>
                    {(m) => (
                      <span class="act-bars" data-paused={m().playing ? undefined : ""} style={{ "--accent": m().accent }}>
                        <i>
                          <b />
                        </i>
                        <i>
                          <b />
                        </i>
                        <i>
                          <b />
                        </i>
                        <i>
                          <b />
                        </i>
                      </span>
                    )}
                  </Match>
                  <Match when={a().kind === "agent" && (a() as Extract<Activity, { kind: "agent" }>)}>
                    {(g) => <span class="act-status" data-state={g().state} />}
                  </Match>
                  <Match when={a().kind === "notice" && (a() as Extract<Activity, { kind: "notice" }>)}>
                    {(n) => <span class="act-status" data-state="done" data-of={n().of} />}
                  </Match>
                  <Match when={a().kind === "live" && (a() as Extract<Activity, { kind: "live" }>)}>
                    {(l) => (
                      <Show when={l().value} fallback={<span class="act-status act-live-status" data-state={LIVE_STATUS[l().tone]} data-tone={l().tone} />}>
                        {(v) => (
                          <span class="act-time act-live-value" data-tone={l().tone} data-source={l().source}>
                            {v()}
                          </span>
                        )}
                      </Show>
                    )}
                  </Match>
                  <Match when={valueOf(a())}>
                    {(v) => (
                      <span class="act-time" data-low={v().low ? "" : undefined}>
                        <Rolling text={v().text} still={v().ticks} />
                      </span>
                    )}
                  </Match>
                </Switch>
              </span>
            </>
          )}
        </Show>
      )}
    </Show>
  );
}
