// Notch mode: what is going on, in a few pixels inside the closed notch — the
// cover and a level meter while music plays, a spinner while Claude Code works,
// an orange dot when it needs you, or the time. What shows, and in which
// order, is the user's choice (panel/notch.ts).

import { Match, Show, Switch, type JSX } from "solid-js";

export type Activity =
  | { kind: "media"; artwork: string | null; playing: boolean; accent: string }
  | { kind: "agent"; state: "working" | "attention" | "done" | "error" }
  /** A note from an automation is waiting. */
  | { kind: "notice" }
  /** The time (when the user put the clock in the notch). */
  | { kind: "clock"; time: string }
  /** The timer counting down: what is left, and a ring that empties as it goes. */
  | { kind: "timer"; left: string; done: number; paused: boolean }
  /** An event starts soon: how long until it. */
  | { kind: "event"; soon: string };

export function ActivityGlyphs(props: { activity: Activity | null }): JSX.Element {
  return (
    <Show when={props.activity}>
      {(a) => (
        <>
          <span class="act-slot">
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
              <Match when={a().kind === "notice"}>
                <svg class="act-glyph act-notice" viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M13 3 5 13.5h6L10 21l8-10.5h-6Z" />
                </svg>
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
              <Match when={a().kind === "clock"}>
                <svg class="act-glyph" viewBox="0 0 24 24" aria-hidden="true">
                  <path class="act-stroke" d="M12 7v5l3 2M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17Z" />
                </svg>
              </Match>
            </Switch>
          </span>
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
              <Match when={a().kind === "notice"}>
                <span class="act-status" data-state="done" />
              </Match>
              <Match when={a().kind === "clock" && (a() as Extract<Activity, { kind: "clock" }>)}>
                {(c) => <span class="act-time">{c().time}</span>}
              </Match>
              <Match when={a().kind === "timer" && (a() as Extract<Activity, { kind: "timer" }>)}>
                {(tm) => <span class="act-time">{tm().left}</span>}
              </Match>
              <Match when={a().kind === "event" && (a() as Extract<Activity, { kind: "event" }>)}>
                {(ev) => <span class="act-time">{ev().soon}</span>}
              </Match>
            </Switch>
          </span>
        </>
      )}
    </Show>
  );
}
