// The Today page (ADR 0015; it was the clock): the time and date, the weather
// of the user's city laid out as the phone's weather app lays it out — the
// sky as a backdrop, the temperature large, the next hours in a strip, ten
// days with their range bars, and the details in tiles (Open-Meteo, credited
// as its terms ask) — and the next events of their calendars. With nothing set
// up, the time alone and a way to Settings.

import { createEffect, createMemo, createSignal, For, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import { chatBridge, settingsBridge, type DayEvent, type TodayPayload, type Weather, type WeatherDay, type WeatherHour } from "../../shared/bridge";
import { Rolling } from "../../shared/Rolling";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import { WeatherIcon, weatherKind } from "../../shared/WeatherIcon";
import { isLink, join, joinable, SERVICE_NAMES } from "../../shared/meetings";
import "./clock.css";

/** How many events the page lists. */
const SHOWN = 3;
/** The page with the weather: a fixed, scrolling card. */
const FULL = { width: 440, height: 404 };

export function clockView(catalog: Catalog, open: Accessor<boolean>, ask: () => void, today: Accessor<TodayPayload>, place: () => string | null): ViewSpec {
  return {
    id: "clock",
    get size() {
      const t = today();
      if (t.weather) return FULL;
      const events = Math.min(SHOWN, upcoming(t, Date.now()).length);
      return { width: 420, height: 112 + (events > 0 ? 6 + events * 40 : 0) };
    },
    render: () => <Today catalog={catalog} open={open} ask={ask} today={today} place={place} />,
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

/** The UV index in words: low, moderate, high, very high, extreme. */
export function uvLevel(uv: number): "low" | "moderate" | "high" | "veryHigh" | "extreme" {
  if (uv < 3) return "low";
  if (uv < 6) return "moderate";
  if (uv < 8) return "high";
  if (uv < 11) return "veryHigh";
  return "extreme";
}

/** Where the wind blows from, as a compass point. */
export function compass(deg: number): "N" | "NE" | "E" | "SE" | "S" | "SW" | "W" | "NW" {
  const points = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"] as const;
  return points[Math.round((((deg % 360) + 360) % 360) / 45) % 8];
}

function Today(props: { catalog: Catalog; open: Accessor<boolean>; ask: () => void; today: Accessor<TodayPayload>; place: () => string | null }): JSX.Element {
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
  const actions = (
    <div class="clock-actions">
      <button class="icon-button" aria-label={c.t("panel.ask")} title={c.t("panel.ask")} onClick={() => props.ask()}>
        <svg viewBox="0 0 24 24">
          <path d="M12 3l1.9 5.3L19 10l-5.1 1.7L12 17l-1.9-5.3L5 10l5.1-1.7Z" />
        </svg>
      </button>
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
        </div>
      }
    >
      {(x) => <WeatherPage catalog={c} now={now} weather={x} place={props.place} actions={actions} events={eventList} ask={props.ask} deg={deg} t={t} />}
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
  const days = createMemo(() => (x().days ?? []).slice(0, 10));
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
  const nowDot = () => {
    const { min, max } = range();
    return `${((x().temperature - min) / (max - min)) * 100}%`;
  };
  const feels = () => {
    const f = x().feelsLike;
    if (f === null || f === undefined) return null;
    const d = f - x().temperature;
    return { value: f, note: Math.abs(d) < 1.5 ? t("feelsSame") : d < 0 ? t("feelsColder") : t("feelsWarmer") };
  };
  const sunNext = () => {
    const rise = x().sunrise;
    const set = x().sunset;
    if (typeof rise !== "number" || typeof set !== "number") return null;
    const n = nowMs();
    // Before sunrise or after sunset, the sunrise comes next (tomorrow's: close enough to today's).
    const first = n < rise || n >= set ? { key: "sunrise", at: rise, other: "sunset", otherAt: set } : { key: "sunset", at: set, other: "sunrise", otherAt: rise };
    return first;
  };
  const time = (ms: number) => c.date(ms, { hour: "numeric", minute: "2-digit", ...zone() });
  const windUnit = () => (fahrenheit() ? t("windUnit.mph") : t("windUnit.kmh"));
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

        {props.events}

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

        <Show when={days().length > 1}>
          <section class="wx-card">
            <h3 class="wx-card-title">{t("tenDays", { count: days().length })}</h3>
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
          </section>
        </Show>

        <div class="wx-tiles">
          <Show when={typeof x().uv === "number"}>
            <section class="wx-tile" data-tile="uv">
              <h3 class="wx-tile-title">{t("uv")}</h3>
              <span class="wx-tile-value">{Math.round(x().uv!)}</span>
              <span class="wx-tile-sub">{t(`uvLevel.${uvLevel(x().uv!)}`)}</span>
              <span class="wx-uv-scale">
                <span class="wx-uv-dot" style={{ left: `${Math.min(100, (x().uv! / 11) * 100)}%` }} />
              </span>
            </section>
          </Show>
          <Show when={x().wind}>
            {(wind) => (
              <section class="wx-tile" data-tile="wind">
                <h3 class="wx-tile-title">{t("wind")}</h3>
                <span class="wx-tile-value">
                  {Math.round(wind().speed)} <small>{windUnit()}</small>
                </span>
                <span class="wx-tile-sub">
                  <svg class="wx-arrow" viewBox="0 0 24 24" aria-hidden="true" style={{ transform: `rotate(${wind().direction + 180}deg)` }}>
                    <path d="M12 3l5 10h-3.5v8h-3v-8H7Z" />
                  </svg>
                  {t(`compass.${compass(wind().direction)}`)}
                </span>
              </section>
            )}
          </Show>
          <Show when={sunNext()}>
            {(sun) => (
              <section class="wx-tile" data-tile="sun">
                <h3 class="wx-tile-title">{t(sun().key)}</h3>
                <span class="wx-tile-value">{time(sun().at)}</span>
                <span class="wx-tile-sub">
                  {t(sun().other)}: {time(sun().otherAt)}
                </span>
              </section>
            )}
          </Show>
          <Show when={feels()}>
            {(f) => (
              <section class="wx-tile" data-tile="feels">
                <h3 class="wx-tile-title">{t("feelsLike")}</h3>
                <span class="wx-tile-value">{deg(f().value)}</span>
                <span class="wx-tile-sub">{f().note}</span>
              </section>
            )}
          </Show>
          <Show when={typeof x().humidity === "number"}>
            <section class="wx-tile" data-tile="humidity">
              <h3 class="wx-tile-title">{t("humidity")}</h3>
              <span class="wx-tile-value">{c.percent(x().humidity!)}</span>
              <span class="wx-tile-sub">{t(x().humidity! >= 70 ? "humid" : x().humidity! <= 30 ? "dry" : "comfortable")}</span>
            </section>
          </Show>
          <Show when={typeof x().precipitation === "number"}>
            <section class="wx-tile" data-tile="rain">
              <h3 class="wx-tile-title">{t("precipitation")}</h3>
              <span class="wx-tile-value">
                {c.number(x().precipitation!, { maximumFractionDigits: 1 })} <small>mm</small>
              </span>
              <span class="wx-tile-sub">{days()[0]?.rain !== null && days()[0]?.rain !== undefined ? t("rainChance", { percent: c.percent(days()[0].rain!) }) : t("lastHour")}</span>
            </section>
          </Show>
        </div>

        <div class="today-foot">
          <button class="today-credit" onClick={() => void chatBridge.openLink("https://open-meteo.com/")}>
            {t("credit")}
          </button>
        </div>
      </div>
    </div>
  );
}
