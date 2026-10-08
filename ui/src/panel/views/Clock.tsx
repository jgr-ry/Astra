// The Today page (ADR 0015; it was the clock): the time and date, the weather
// of the user's city (Open-Meteo, credited as its terms ask) and the next
// events of their calendars. With nothing set up, the time alone and a way to
// Settings.

import { createEffect, createSignal, For, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import { chatBridge, settingsBridge, type DayEvent, type TodayPayload } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { ViewSpec } from "../Panel";
import "./clock.css";

/** How many events the page lists. */
const SHOWN = 3;

export function clockView(catalog: Catalog, open: Accessor<boolean>, ask: () => void, today: Accessor<TodayPayload>, place: () => string | null): ViewSpec {
  return {
    id: "clock",
    get size() {
      const t = today();
      const events = Math.min(SHOWN, upcoming(t, Date.now()).length);
      // The credit sits on its own line above the page dots.
      const foot = t.weather ? 34 : 0;
      return { width: 420, height: 112 + (events > 0 ? 6 + events * 40 : 0) + foot };
    },
    render: () => <Today catalog={catalog} open={open} ask={ask} today={today} place={place} />,
  };
}

/** The events that have not ended yet (Rust reads the calendars only every
 *  15 minutes, so one may have ended since). */
function upcoming(t: TodayPayload, now: number): DayEvent[] {
  return t.events.filter((e) => e.end > now);
}

/** The look of a WMO code (crates/astra-core/src/weather.rs `kind`). */
export function weatherKind(code: number): string {
  if (code === 0) return "clear";
  if (code === 1 || code === 2) return "partly";
  if (code === 3) return "cloudy";
  if (code === 45 || code === 48) return "fog";
  if (code >= 51 && code <= 57) return "drizzle";
  if (code >= 61 && code <= 67) return "rain";
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return "snow";
  if (code >= 80 && code <= 82) return "showers";
  if (code >= 95 && code <= 99) return "storm";
  return "cloudy";
}

const SUN = "M12 7.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9ZM12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22M4.9 4.9l1.8 1.8M17.3 17.3l1.8 1.8M4.9 19.1l1.8-1.8M17.3 6.7l1.8-1.8";
const MOON = "M19 14.5A7.5 7.5 0 0 1 9.5 5a7.5 7.5 0 1 0 9.5 9.5Z";
const CLOUD = "M7.5 18.5h9a4 4 0 0 0 .4-8 5.5 5.5 0 0 0-10.6 1.4A3.3 3.3 0 0 0 7.5 18.5Z";
const RAIN = "M9 20.5l-1 2M13 20.5l-1 2M17 20.5l-1 2";
const SNOW = "M9 21h.01M13 22h.01M17 21h.01";
const BOLT = "M13 17l-2 3.5h3L12 24";
const FOG = "M4 20h16M6 23h12";

/** A small drawing of the weather (lines only, the panel's colours). */
export function WeatherIcon(props: { code: number; day: boolean }): JSX.Element {
  const k = () => weatherKind(props.code);
  return (
    <svg class="wx-icon" viewBox="0 0 24 24" aria-hidden="true" data-kind={k()}>
      <Show when={k() === "clear"}>
        <path class="wx-sun" d={props.day ? SUN : MOON} />
      </Show>
      <Show when={k() !== "clear"}>
        <Show when={k() === "partly"}>
          <path class="wx-sun wx-behind" d={props.day ? SUN : MOON} transform="translate(-4 -4) scale(0.7)" />
        </Show>
        <path class="wx-cloud" d={CLOUD} transform={k() === "partly" ? "translate(2 0)" : "translate(0 -3)"} />
        <Show when={k() === "rain" || k() === "showers" || k() === "drizzle"}>
          <path class="wx-drops" d={RAIN} transform="translate(0 -5)" />
        </Show>
        <Show when={k() === "snow"}>
          <path class="wx-drops" d={SNOW} transform="translate(0 -5)" />
        </Show>
        <Show when={k() === "storm"}>
          <path class="wx-bolt" d={BOLT} transform="translate(0 -6)" />
        </Show>
        <Show when={k() === "fog"}>
          <path class="wx-drops" d={FOG} transform="translate(0 -4)" />
        </Show>
      </Show>
    </svg>
  );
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
  return (
    <div class="today">
      <div class="clock">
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
        <div class="clock-main">
          <span class="clock-time">{c.time(now())}</span>
          <span class="clock-day">
            <span class="clock-weekday">{c.date(now(), { weekday: "long" })}</span>
            <span class="clock-date">{c.date(now(), { day: "numeric", month: "long" })}</span>
          </span>
        </div>
        <Show when={w()}>
          {(x) => (
            <div class="wx" title={t(`sky.${weatherKind(x().code)}`)}>
              <WeatherIcon code={x().code} day={x().isDay} />
              <div class="wx-now">
                <span class="wx-temp">{deg(x().temperature)}</span>
                <span class="wx-range">
                  {deg(x().high)} / {deg(x().low)}
                </span>
              </div>
              <span class="wx-place">{props.place() ?? ""}</span>
            </div>
          )}
        </Show>
      </div>
      <Show when={events().length > 0}>
        <div class="ev-list" role="list" aria-label={t("events")}>
          <For each={events()}>
            {(e) => (
              <div class="ev" role="listitem" data-now={e.start <= now().getTime() && e.end > now().getTime() ? "" : undefined}>
                <span class="ev-when">{when(e)}</span>
                <span class="ev-title" title={e.calendar}>
                  {e.title || t("untitled")}
                </span>
                <Show when={e.location}>
                  <span class="ev-place">{e.location}</span>
                </Show>
              </div>
            )}
          </For>
        </div>
      </Show>
      <Show when={w()}>
        <div class="today-foot">
          <button class="today-credit" onClick={() => void chatBridge.openLink("https://open-meteo.com/")}>
            {t("credit")}
          </button>
        </div>
      </Show>
    </div>
  );
}
