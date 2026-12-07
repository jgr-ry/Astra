// The Today page (ADR 0015; it was the clock): the time and date, the weather
// of the user's city laid out as the phone's weather app lays it out — the
// sky as a backdrop, the temperature large, the next hours in a strip, today
// and the next three days with their range bars (M-7: nothing more; the
// Open-Meteo credit lives in Settings › About) — and the next events of their
// calendars, and the iPhone's reminders due today (sent by a Shortcut,
// read-only: Settings › iPhone › Atajos). With nothing set up, the time alone
// and a way to Settings.

import { createEffect, createMemo, createSignal, For, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import { settingsBridge, type DayEvent, type IphoneReminder, type TodayPayload, type Weather, type WeatherDay, type WeatherHour } from "../../shared/bridge";
import { reminderWhen, todayReminders } from "../../state/iphone";
import { Rolling } from "../../shared/Rolling";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import { WeatherIcon, weatherKind } from "../../shared/WeatherIcon";
import { isLink, join, joinable, SERVICE_NAMES } from "../../shared/meetings";
import { daysFrom } from "./forecast";
import "./clock.css";

/** How many events the page lists. */
const SHOWN = 3;
/** Today and the next three days (M-7: no more than that). */
const DAYS = 4;
/** The page with the weather: the heading (with the city's name, 16 px), the
 *  hours and the four days fit in it whole, as tall as the drop's 480 px
 *  window allows; the events come after the days and scroll. */
const FULL = { width: 440, height: 440 };
const NAME_LINE = 16;

/** `canAsk`: the chat is on (with it off, ✦ «Preguntar» is not offered). */
export function clockView(
  catalog: Catalog,
  open: Accessor<boolean>,
  ask: () => void,
  today: Accessor<TodayPayload>,
  place: () => string | null,
  canAsk: () => boolean,
  reminders: Accessor<IphoneReminder[]> = () => [],
): ViewSpec {
  return {
    id: "clock",
    get size() {
      const t = today();
      if (t.weather) return place() ? FULL : { ...FULL, height: FULL.height - NAME_LINE };
      const events = Math.min(SHOWN, upcoming(t, Date.now()).length);
      const rems = todayReminders(reminders(), Date.now()).length;
      return { width: 420, height: 112 + (events > 0 ? 6 + events * 40 : 0) + (rems > 0 ? 40 + rems * 32 : 0) };
    },
    render: () => <Today catalog={catalog} open={open} ask={ask} canAsk={canAsk} today={today} place={place} reminders={reminders} />,
  };
}

/** The events that have not ended yet (Rust reads the calendars only every
 *  15 minutes, so one may have ended since). */
function upcoming(t: TodayPayload, now: number): DayEvent[] {
  return t.events.filter((e) => e.end > now);
}

/** The sky to paint for a condition and the time of day. */
export function skyOf(code: number, isDay: boolean, now: number, sunrise: number | null | undefined, sunset: number | null | undefined): string {
  const k = weatherKind(code);
  // Around sunrise and sunset the clear skies go golden.
  const golden = [sunrise, sunset].some((t) => typeof t === "number" && Math.abs(now - t) < 40 * 60_000);
  if (k === "clear" || k === "partly") {
    if (golden) return `${k}-golden`;
    return isDay ? `${k}-day` : `${k}-night`;
  }
  if (k === "cloudy" || k === "fog") return isDay ? `${k}-day` : `${k}-night`;
  return k; // drizzle, rain, showers, snow, storm: the same by night
}

/** A temperature on a cold-to-warm scale, for the day bars (°C; °F scaled). */
export function tempColor(t: number, fahrenheit: boolean): string {
  const c = fahrenheit ? ((t - 32) * 5) / 9 : t;
  const stops: [number, string][] = [
    [-10, "#8fd3ff"],
    [5, "#6ac4f5"],
    [15, "#8fd68c"],
    [22, "#ffd60a"],
    [30, "#ff9f0a"],
    [38, "#ff453a"],
  ];
  if (c <= stops[0][0]) return stops[0][1];
  for (let i = 1; i < stops.length; i++) {
    if (c <= stops[i][0]) {
      const [a, ca] = stops[i - 1];
      const [b, cb] = stops[i];
      return mix(ca, cb, (c - a) / (b - a));
    }
  }
  return stops[stops.length - 1][1];
}

function mix(a: string, b: string, t: number): string {
  const p = (h: string) => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
  const [r1, g1, b1] = p(a);
  const [r2, g2, b2] = p(b);
  const u = Math.max(0, Math.min(1, t));
  const c = (x: number, y: number) => Math.round(x + (y - x) * u);
  return `rgb(${c(r1, r2)} ${c(g1, g2)} ${c(b1, b2)})`;
}

function Today(props: {
  catalog: Catalog;
  open: Accessor<boolean>;
  ask: () => void;
  canAsk: () => boolean;
  today: Accessor<TodayPayload>;
  place: () => string | null;
  reminders: Accessor<IphoneReminder[]>;
}): JSX.Element {
  const [now, setNow] = createSignal(new Date());
  // Ticks only while the panel is open: a hidden clock costs nothing.
  createEffect(() => {
    if (!props.open()) return;
    setNow(new Date());
    const timer = window.setInterval(() => setNow(new Date()), 10_000);
    onCleanup(() => window.clearInterval(timer));
  });
  const c = props.catalog;
  const t = (k: string, a?: Record<string, string | number>) => c.t(`today.${k}`, a);
  const w = () => props.today().weather;
  const events = () => upcoming(props.today(), now().getTime()).slice(0, SHOWN);
  const deg = (n: number) => `${Math.round(n)}°`;
  /** "now", "in 8 min", "17:30", "tomorrow 9:00", "all day". */
  const when = (e: DayEvent): string => {
    const n = now().getTime();
    if (e.start <= n && e.end > n) return t("now");
    if (e.start - n < 60 * 60_000 && !e.allDay) return t("inMinutes", { count: Math.max(1, Math.ceil((e.start - n) / 60_000)) });
    const day = new Date(e.start);
    const today = new Date(n);
    const tomorrow = new Date(n + 86_400_000);
    const same = (a: Date, b: Date) => a.toDateString() === b.toDateString();
    const label = same(day, today) ? "" : same(day, tomorrow) ? t("tomorrow") : c.date(day, { weekday: "short", day: "numeric" });
    // All day: the day alone ("Tomorrow", "Mon 12"), or "All day" today.
    if (e.allDay) return label || t("allDay");
    const time = c.date(day, { hour: "numeric", minute: "2-digit" });
    return label ? `${label} ${time}` : time;
  };
  const rems = () => todayReminders(props.reminders(), now().getTime());
  /** "Vencido", "Hoy", "17:30", "Mañana 9:00", "lun 14" — or nothing without a date. */
  const remWhen = (r: IphoneReminder): string => {
    const w = reminderWhen(r, now().getTime());
    if (w === "none" || r.due === null) return "";
    if (w === "overdue") return t("reminderOverdue");
    const time = r.allDay ? "" : c.date(r.due, { hour: "numeric", minute: "2-digit" });
    if (w === "today") return time || t("today");
    if (w === "tomorrow") return time ? `${t("tomorrow")} ${time}` : t("tomorrow");
    return c.date(r.due, { weekday: "short", day: "numeric" });
  };
  const reminderList = (
    <Show when={rems().length > 0}>
      <div class="irm-list" role="list" aria-label={t("iphoneReminders")}>
        <div class="irm-head">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M8.3 3h7.4a1.8 1.8 0 0 1 1.8 1.8v14.4a1.8 1.8 0 0 1-1.8 1.8H8.3a1.8 1.8 0 0 1-1.8-1.8V4.8A1.8 1.8 0 0 1 8.3 3ZM10.6 5.4h2.8" />
          </svg>
          {t("iphoneReminders")}
        </div>
        <For each={rems()}>
          {(r, i) => (
            <div class="irm" role="listitem" style={{ "--i": i() }} data-when={reminderWhen(r, now().getTime())}>
              <span class="irm-check" aria-hidden="true" />
              <span class="irm-title" title={r.list ?? undefined}>
                {r.title}
              </span>
              <span class="irm-when">{remWhen(r)}</span>
            </div>
          )}
        </For>
      </div>
    </Show>
  );
  const actions = (
    <div class="clock-actions">
      <Show when={props.canAsk()}>
        <button class="icon-button" aria-label={c.t("panel.ask")} title={c.t("panel.ask")} onClick={() => props.ask()}>
          <svg viewBox="0 0 24 24">
            <path d="M12 3l1.9 5.3L19 10l-5.1 1.7L12 17l-1.9-5.3L5 10l5.1-1.7Z" />
          </svg>
        </button>
      </Show>
      <button class="icon-button" aria-label={c.t("panel.settings")} title={c.t("panel.settings")} onClick={() => void settingsBridge.open("today")}>
        <svg viewBox="0 0 24 24">
          <path d="M12 8.6a3.4 3.4 0 1 0 0 6.8 3.4 3.4 0 0 0 0-6.8Zm-1-5.1h2l.45 2.4 1.75.75 2-1.4 1.45 1.45-1.4 2 .75 1.75 2.4.45v2l-2.4.45-.75 1.75 1.4 2-1.45 1.45-2-1.4-1.75.75-.45 2.4h-2l-.45-2.4-1.75-.75-2 1.4-1.45-1.45 1.4-2-.75-1.75-2.4-.45v-2l2.4-.45.75-1.75-1.4-2L6.75 4.7l2 1.4 1.75-.75Z" />
        </svg>
      </button>
    </div>
  );
  const eventList = (
    <Show when={events().length > 0}>
      <div class="ev-list" role="list" aria-label={t("events")}>
        <For each={events()}>
          {(e) => (
            <div class="ev" role="listitem" data-now={e.start <= now().getTime() && e.end > now().getTime() ? "" : undefined}>
              <span class="ev-when">{when(e)}</span>
              <span class="ev-title" title={e.calendar}>
                {e.title || t("untitled")}
              </span>
              <Show
                when={joinable(e, now().getTime())}
                fallback={
                  <Show when={e.location && !isLink(e.location)}>
                    <span class="ev-place">{e.location}</span>
                  </Show>
                }
              >
                <button class="ev-join" title={t("joinWith", { service: SERVICE_NAMES[e.join!] })} onClick={() => join(e)}>
                  {t("join")}
                </button>
              </Show>
            </div>
          )}
        </For>
      </div>
    </Show>
  );
  return (
    <Show
      when={w()}
      fallback={
        <div class="today">
          <div class="clock">
            {actions}
            <div class="clock-main">
              <span class="clock-time">
                <Rolling text={c.time(now())} />
              </span>
              <span class="clock-day">
                <span class="clock-weekday">{c.date(now(), { weekday: "long" })}</span>
                <span class="clock-date">{c.date(now(), { day: "numeric", month: "long" })}</span>
              </span>
            </div>
          </div>
          {eventList}
          {reminderList}
        </div>
      }
    >
      {(x) => (
        <WeatherPage
          catalog={c}
          now={now}
          weather={x}
          place={props.place}
          actions={actions}
          events={
            <>
              {eventList}
              {reminderList}
            </>
          }
          eventCount={() => events().length + rems().length}
          soon={() => events().some((e) => e.start - now().getTime() < 60 * 60_000)}
          ask={props.ask}
          deg={deg}
          t={t}
        />
      )}
    </Show>
  );
}

function WeatherPage(props: {
  catalog: Catalog;
  now: Accessor<Date>;
  weather: Accessor<Weather>;
  place: () => string | null;
  actions: JSX.Element;
  events: JSX.Element;
  /** How many events there are, and whether one is now or within the hour. */
  eventCount: () => number;
  soon: () => boolean;
  ask: () => void;
  deg: (n: number) => string;
  t: (k: string, a?: Record<string, string | number>) => string;
}): JSX.Element {
  const c = props.catalog;
  const { t, deg } = props;
  const x = props.weather;
  const nowMs = () => props.now().getTime();
  const sky = createMemo(() => skyOf(x().code, x().isDay, nowMs(), x().sunrise, x().sunset));
  const kind = () => weatherKind(x().code);
  /** Hours and days at the place's clock (it may be in another zone). */
  const zone = (): Intl.DateTimeFormatOptions => (x().timezone ? { timeZone: x().timezone! } : {});
  const hourLabel = (h: WeatherHour, i: number) => (i === 0 ? t("now") : c.date(h.time, { hour: "numeric", ...zone() }));
  const hours = createMemo(() => (x().hourly ?? []).filter((h) => h.time + 3_600_000 > nowMs()).slice(0, 24));
  const days = createMemo(() => daysFrom(x().days ?? [], nowMs(), x().timezone, DAYS));
  const range = createMemo(() => {
    const ds = days();
    if (ds.length === 0) return { min: 0, max: 1 };
    const min = Math.min(...ds.map((d) => d.low));
    const max = Math.max(...ds.map((d) => d.high));
    return { min, max: max > min ? max : min + 1 };
  });
  const fahrenheit = () => x().fahrenheit ?? false;
  const dayLabel = (d: WeatherDay, i: number) => {
    if (i === 0) return t("today");
    const [y, m, dd] = d.date.split("-").map(Number);
    return c.date(new Date(y, m - 1, dd, 12), { weekday: "short" });
  };
  const bar = (d: WeatherDay) => {
    const { min, max } = range();
    const left = ((d.low - min) / (max - min)) * 100;
    const width = Math.max(6, ((d.high - d.low) / (max - min)) * 100);
    return { left: `${left}%`, width: `${width}%`, background: `linear-gradient(90deg, ${tempColor(d.low, fahrenheit())}, ${tempColor(d.high, fahrenheit())})` };
  };
  // The days and the events share one card (the page fits whole, no scroll):
  // the events first when one is now or within the hour.
  const [tab, setTab] = createSignal<"forecast" | "agenda" | null>(null);
  const shown = () => (props.eventCount() === 0 ? "forecast" : (tab() ?? (props.soon() ? "agenda" : "forecast")));
  const nowDot = () => {
    const { min, max } = range();
    return `${((x().temperature - min) / (max - min)) * 100}%`;
  };
  return (
    <div class="today today-wx" data-sky={sky()} data-kind={kind()}>
      <div class="sky" aria-hidden="true">
        <Show when={kind() === "clear" || kind() === "partly"}>
          <span class="sky-sun" data-night={x().isDay ? undefined : ""} />
        </Show>
        <Show when={!x().isDay && (kind() === "clear" || kind() === "partly")}>
          <span class="sky-stars" />
        </Show>
        <Show when={kind() !== "clear"}>
          <span class="sky-cloud sky-cloud-1" />
          <span class="sky-cloud sky-cloud-2" />
          <span class="sky-cloud sky-cloud-3" />
        </Show>
        <Show when={kind() === "rain" || kind() === "showers" || kind() === "drizzle" || kind() === "storm"}>
          <span class="sky-rain" data-light={kind() === "drizzle" ? "" : undefined} />
        </Show>
        <Show when={kind() === "snow"}>
          <span class="sky-snow" />
        </Show>
        <Show when={kind() === "storm"}>
          <span class="sky-flash" />
        </Show>
      </div>
      {props.actions}
      <div class="today-scroll scrolls">
        <header class="wx-head">
          <div class="wx-head-main">
            <span class="wx-place-name">{props.place() ?? ""}</span>
            <span class="wx-big">
              <Rolling text={deg(x().temperature)} />
            </span>
            <span class="wx-cond">{t(`sky.${kind()}`)}</span>
            <span class="wx-hilo">
              {t("high")} {deg(x().high)} · {t("low")} {deg(x().low)}
            </span>
          </div>
          <div class="wx-head-clock">
            <span class="wx-clock-time">
              <Rolling text={c.time(props.now())} />
            </span>
            <span class="wx-clock-day">{c.date(props.now(), { weekday: "long", day: "numeric", month: "long" })}</span>
          </div>
        </header>

        <Show when={hours().length > 0}>
          <section class="wx-card">
            <h3 class="wx-card-title">{t("hourly")}</h3>
            <div class="wx-hours scrolls-x">
              <For each={hours()}>
                {(h, i) => (
                  <div class="wx-hour" style={{ "--i": i() }}>
                    <span class="wx-hour-label">{hourLabel(h, i())}</span>
                    <WeatherIcon code={h.code} day={h.isDay} />
                    <span class="wx-hour-rain" data-on={h.rain !== null && h.rain >= 20 ? "" : undefined}>
                      {h.rain !== null && h.rain >= 20 ? c.percent(h.rain) : ""}
                    </span>
                    <span class="wx-hour-temp">{deg(h.temperature)}</span>
                  </div>
                )}
              </For>
            </div>
          </section>
        </Show>

        <Show when={days().length > 1 || props.eventCount() > 0}>
          <section class="wx-card wx-card-tabs">
            <Show when={props.eventCount() > 0} fallback={<h3 class="wx-card-title">{t("forecast")}</h3>}>
              <div class="wx-tabs" role="tablist">
                <Show when={days().length > 1}>
                  <button class="wx-tab" role="tab" aria-selected={shown() === "forecast"} onClick={() => setTab("forecast")}>
                    {t("forecast")}
                  </button>
                </Show>
                <button class="wx-tab" role="tab" aria-selected={shown() === "agenda"} onClick={() => setTab("agenda")}>
                  {t("agenda")}
                  <span class="wx-tab-count">{props.eventCount()}</span>
                </button>
              </div>
            </Show>
            <Show when={shown() === "forecast" && days().length > 1} fallback={<div class="wx-agenda">{props.events}</div>}>
              <div class="wx-days">
                <For each={days()}>
                  {(d, i) => (
                    <div class="wx-day" style={{ "--i": i() }}>
                      <span class="wx-day-name">{dayLabel(d, i())}</span>
                      <span class="wx-day-icon">
                        <WeatherIcon code={d.code} day={true} />
                        <span class="wx-day-rain">{d.rain !== null && d.rain >= 20 ? c.percent(d.rain) : ""}</span>
                      </span>
                      <span class="wx-day-low">{deg(d.low)}</span>
                      <span class="wx-day-track">
                        <span class="wx-day-fill" style={bar(d)} />
                        <Show when={i() === 0}>
                          <span class="wx-day-now" style={{ left: nowDot() }} />
                        </Show>
                      </span>
                      <span class="wx-day-high">{deg(d.high)}</span>
                    </div>
                  )}
                </For>
              </div>
            </Show>
          </section>
        </Show>
      </div>
    </div>
  );
}
