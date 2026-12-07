// «Mientras no estabas» and «Buenos días» (ADR 0022): back after ten minutes
// or more, what arrived meanwhile (each line opens its page); the first time
// back each morning, also the weather, today's events and reminders.

import { createEffect, createMemo, For, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import type { DayEvent, Reminder, TodayPayload } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { WeatherIcon } from "../../shared/WeatherIcon";
import type { AwayStore, AwaySummary, BackCard } from "../../state/away";
import type { DigestStore } from "../../state/digest";
import { DigestCard, SPARK_PATH } from "./DigestCard";
import type { ViewSpec } from "../Panel";
import type { ViewId } from "../router";
import { agentName } from "./Agent";
import { timeColumn } from "./backLayout";
import "./back.css";

const WIDTH = 420;
/** The tallest it gets (the drop's window is 480 px): the lines scroll inside. */
const MAX_HEIGHT = 440;
const ROW = 34;
const HEAD = 22;
/** Each part shows this many lines at most. */
const SHOWN = 4;

export interface BackHooks {
  /** A line was clicked: its page. */
  go: (view: ViewId) => void;
  /** «Entendido». */
  done: () => void;
  /** The weather's place, as Settings names it. */
  place: () => string | null;
  /** Today's events can be joined from here (Unirse a reuniones, phase 5). */
  join?: (e: DayEvent) => (() => void) | null;
  /** A notification app's logo (`data:` URL), as the notifications list shows it. */
  appIcon?: (appId: string) => string | null;
  /** The AI's summary of what arrived meanwhile: offered with «Resumir» on;
   *  asked by itself only with «Resumir al volver» on (`auto`). */
  digest?: { store: DigestStore; can: () => boolean; auto: () => boolean };
}

/** The summary card's room in the page. */
const DIGEST_ROOM = 150;

/** The summary is offered (or asked by itself): notifications came meanwhile and «Resumir» is on. */
export function digestOffered(card: BackCard | null, can: boolean): boolean {
  return can && (card?.summary?.notifications.count ?? 0) > 0;
}

interface Line {
  icon: string;
  text: string;
  /** Small, before the text: a time. */
  time?: string;
  view?: ViewId;
  /** A button of its own at the end of the line. */
  action?: { label: string; run: () => void };
  /** Apps' logos, shown in place of the glyph when there are any. */
  logos?: string[];
}

const ICON = {
  bell: "M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14zM10 20.5a2 2 0 0 0 4 0",
  agent: "M5 7l4 5-4 5M11 17h8",
  event: "M5 6.5h14v13H5ZM5 10.5h14M9 4v4M15 4v4",
  files: "M12 4v11M7 10l5 5 5-5M5 20h14",
  chat: "M5 5h14v10H9l-4 4Z",
  note: "M13 3 5 13.5h6L10 21l8-10.5h-6Z",
  /** Headphones (the AirPods left by the PC). */
  pods: "M5 15v-3a7 7 0 0 1 14 0v3M5 14.5h2.4v5H5.8A.8.8 0 0 1 5 18.7ZM19 14.5h-2.4v5h1.6a.8.8 0 0 0 .8-.8Z",
};

const sameDay = (a: number, b: number) => new Date(a).toDateString() === new Date(b).toDateString();

/** Today's events still to come (or going on), and today's reminders. */
function todayOf(t: TodayPayload, reminders: Reminder[], now: number): { events: DayEvent[]; reminders: Reminder[] } {
  return {
    events: t.events.filter((e) => e.end > now && (sameDay(e.start, now) || (e.start <= now && e.end > now))).slice(0, SHOWN),
    reminders: reminders.filter((r) => r.at > now && sameDay(r.at, now)).slice(0, SHOWN),
  };
}

/** The morning has something to say about the day: the weather, an event or a reminder today. */
export function hasDayAhead(t: TodayPayload, reminders: Reminder[], now: number): boolean {
  const day = todayOf(t, reminders, now);
  return t.weather !== null || day.events.length > 0 || day.reminders.length > 0;
}

/** The card is worth showing: something arrived, or (in the morning) the day ahead. */
export function cardReady(card: BackCard | null, t: TodayPayload, reminders: Reminder[], now: number): boolean {
  return !!card && (card.summary !== null || (card.morning && hasDayAhead(t, reminders, now)));
}

/** What arrived, as lines. */
function summaryLines(c: Catalog, s: AwaySummary, appIcon?: (appId: string) => string | null): Line[] {
  const t = (k: string, a?: Record<string, string | number>) => c.t(`back.${k}`, a);
  const out: Line[] = [];
  if (s.notifications.count > 0) {
    const apps = s.notifications.apps.join(", ");
    const logos = (s.notifications.appIds ?? []).map((id) => appIcon?.(id) ?? null).filter((l): l is string => !!l);
    out.push({ icon: ICON.bell, text: `${t("notifications", { count: s.notifications.count })}${apps ? ` · ${apps}` : ""}`, view: "notifications", logos });
  }
  for (const a of s.agents.slice(0, 2)) {
    out.push({ icon: ICON.agent, text: t(`agent.${a.state}`, { name: agentName(c, a.agent), project: a.project || "—" }), view: "agent" });
  }
  for (const n of s.notices.slice(0, 2)) {
    out.push({ icon: n.id.startsWith("event-") ? ICON.event : n.id.startsWith("reminder-") ? ICON.bell : ICON.note, text: n.text || n.title, view: "notice" });
  }
  const f = s.files;
  const files = [
    f.download > 0 ? t("files.download", { count: f.download }) : "",
    f.screenshot > 0 ? t("files.screenshot", { count: f.screenshot }) : "",
    f.phone > 0 ? t("files.phone", { count: f.phone }) : "",
  ].filter(Boolean);
  if (files.length > 0) out.push({ icon: ICON.files, text: files.join(" · "), view: "files" });
  if (s.chat) out.push({ icon: ICON.chat, text: t("chat"), view: "chat" });
  // Said first: they may still be on the desk as the user walks off again.
  if (s.airpods) out.unshift({ icon: ICON.pods, text: t("airpodsLeft", { model: s.airpods }) });
  return out;
}

interface Parts {
  weather: boolean;
  events: Line[];
  reminders: Line[];
  meanwhile: Line[];
}

function partsOf(c: Catalog, card: BackCard | null, today: TodayPayload, reminders: Reminder[], hooks: BackHooks): Parts {
  const empty: Parts = { weather: false, events: [], reminders: [], meanwhile: [] };
  if (!card) return empty;
  const now = Date.now();
  const time = (ms: number) => c.date(ms, { hour: "numeric", minute: "2-digit" });
  const day = card.morning ? todayOf(today, reminders, now) : { events: [], reminders: [] };
  return {
    weather: card.morning && today.weather !== null,
    events: day.events.map((e) => {
      const join = hooks.join?.(e) ?? null;
      return {
        icon: ICON.event,
        time: e.allDay ? c.t("back.allDay") : time(e.start),
        text: e.title || c.t("back.untitled"),
        view: "clock",
        action: join ? { label: c.t("back.join"), run: join } : undefined,
      };
    }),
    reminders: day.reminders.map((r) => ({ icon: ICON.bell, time: time(r.at), text: r.text, view: "timer" })),
    meanwhile: card.summary ? summaryLines(c, card.summary, hooks.appIcon) : [],
  };
}

export function backView(catalog: Catalog, away: AwayStore, today: Accessor<TodayPayload>, reminders: Accessor<Reminder[]>, hooks: BackHooks): ViewSpec {
  const parts = createMemo(() => partsOf(catalog, away.card(), today(), reminders(), hooks));
  return {
    id: "back",
    get size() {
      const p = parts();
      const morning = away.card()?.morning ?? false;
      const sections = [p.events, p.reminders, p.meanwhile].filter((l) => l.length > 0);
      // In the morning each part has its own heading; back from a while
      // away, the title says what the lines are.
      const heads = morning ? sections.length * HEAD : 0;
      const lines = sections.reduce((n, l) => n + l.length, 0);
      const d = hooks.digest;
      const card = d && d.store.where() === "back" && d.store.state() !== "idle" ? DIGEST_ROOM : 0;
      return { width: WIDTH, height: Math.min(MAX_HEIGHT + (card ? 30 : 0), 54 + (p.weather ? 44 : 0) + heads + lines * ROW + 52 + card) };
    },
    // Read at leisure, like the news; a click elsewhere closes it.
    stay: true,
    render: () => <Back catalog={catalog} card={away.card} parts={parts} today={today} hooks={hooks} />,
  };
}

function Back(props: { catalog: Catalog; card: Accessor<BackCard | null>; parts: Accessor<Parts>; today: Accessor<TodayPayload>; hooks: BackHooks }): JSX.Element {
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string | number>) => c.t(`back.${k}`, a);
  const morning = () => props.card()?.morning ?? false;
  /** "Desde las 13:05 · 42 min". */
  const since = () => {
    const card = props.card();
    if (!card) return "";
    const minutes = Math.max(1, Math.round((card.until - card.since) / 60_000));
    const long = minutes < 60 ? t("minutes", { count: minutes }) : minutes % 60 === 0 ? t("hoursOnly", { h: Math.floor(minutes / 60) }) : t("hours", { h: Math.floor(minutes / 60), m: minutes % 60 });
    return t("since", { time: c.date(card.since, { hour: "numeric", minute: "2-digit" }), long });
  };
  const deg = (n: number) => `${Math.round(n)}°`;
  const d = props.hooks.digest;
  const offered = () => !!d && digestOffered(props.card(), d.can());
  const ask = (auto: boolean) => {
    const card = props.card();
    if (d && card) d.store.ask("back", card.since, auto);
  };
  // «Resumir al volver»: asked once per return, by itself.
  let askedFor = 0;
  createEffect(() => {
    const card = props.card();
    if (!d || !card || !offered() || !d.auto() || askedFor === card.until) return;
    askedFor = card.until;
    ask(true);
  });
  const showDigest = () => !!d && d.store.where() === "back" && d.store.state() !== "idle";
  onCleanup(() => {
    if (d?.store.where() === "back") d.store.close();
  });
  // The texts of a part start at one column: a longer time ("Todo el día",
  // "10:42 PM") widens it for every line of that part.
  const section = (title: string | null, lines: Line[]) => (
    <Show when={lines.length > 0}>
      <Show when={title}>
        <span class="back-part">{title}</span>
      </Show>
      <For each={lines}>
        {(l, i) => (
          <div class="back-line" style={{ "--i": i(), "--time-min": timeColumn(lines) }}>
            <button class="back-go" disabled={!l.view} onClick={() => l.view && props.hooks.go(l.view)}>
              <Show
                when={l.logos?.length}
                fallback={
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path d={l.icon} />
                  </svg>
                }
              >
                <span class="back-logos" aria-hidden="true">
                  <For each={l.logos}>{(src) => <img src={src} alt="" draggable={false} onError={(e) => (e.currentTarget.style.display = "none")} />}</For>
                </span>
              </Show>
              <Show when={l.time}>
                <span class="back-time">{l.time}</span>
              </Show>
              <span class="back-text">{l.text}</span>
            </button>
            <Show when={l.action}>
              {(a) => (
                <button class="back-act" onClick={() => a().run()}>
                  {a().label}
                </button>
              )}
            </Show>
          </div>
        )}
      </For>
    </Show>
  );
  return (
    <div class="back">
      <div class="back-head">
        <span class="back-title">{morning() ? t("morning") : t("title")}</span>
        <span class="back-sub">{morning() ? c.date(Date.now(), { weekday: "long", day: "numeric", month: "long" }) : since()}</span>
      </div>
      <Show when={morning() && props.today().weather}>
        {(w) => (
          <div class="back-weather">
            <span class="back-wx">
              <WeatherIcon code={w().code} day={w().isDay} />
            </span>
            <span class="back-temp">{deg(w().temperature)}</span>
            <span class="back-range">
              {t("range", { high: deg(w().high), low: deg(w().low) })}
              <Show when={props.hooks.place()}>{(p) => <> · {p()}</>}</Show>
            </span>
          </div>
        )}
      </Show>
      <Show when={showDigest() && d}>
        {(dd) => <DigestCard catalog={c} store={dd().store} retry={() => ask(false)} />}
      </Show>
      <div class="back-lines scrolls" tabIndex={0}>
        {section(morning() ? t("today") : null, props.parts().events)}
        {section(morning() ? t("reminders") : null, props.parts().reminders)}
        {section(morning() ? t("meanwhile") : null, props.parts().meanwhile)}
      </div>
      <div class="back-actions">
        <Show when={offered() && !showDigest()}>
          <button class="back-act back-ai" onClick={() => ask(false)} title={c.t("notifications.digest.hint")}>
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d={SPARK_PATH} />
            </svg>
            {c.t("notifications.digest.askBack")}
          </button>
        </Show>
        <button class="back-ok" onClick={() => props.hooks.done()}>
          {t("ok")}
        </button>
      </div>
    </div>
  );
}
