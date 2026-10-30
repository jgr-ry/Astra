// The Today page (ADR 0015): the weather and the next events, as Rust reads
// them (`astra://today`). `?today` in a plain browser fakes some.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, todayBridge, type TodayPayload } from "../shared/bridge";

const EMPTY: TodayPayload = { weather: null, weatherError: null, events: [], calendarError: null };

export function createTodayStore(): Accessor<TodayPayload> {
  const [today, setToday] = createSignal<TodayPayload>(EMPTY);
  const unlisten = on<TodayPayload>("astra://today", setToday);
  void todayBridge.snapshot().then((t) => t && setToday(t));
  onCleanup(() => void unlisten.then((f) => f()));
  if (!IS_TAURI && new URLSearchParams(location.search).has("today")) {
    const now = Date.now();
    const hour = Math.floor(now / 3_600_000) * 3_600_000;
    const codes = [2, 2, 3, 3, 61, 61, 80, 3, 2, 1, 0, 0, 0, 1, 2, 2, 3, 3, 3, 2, 1, 0, 0, 0];
    const sky = new URLSearchParams(location.search).get("sky");
    const code = sky ? Number(sky) : 2;
    setToday({
      weather: {
        temperature: 23.4,
        code,
        isDay: !new URLSearchParams(location.search).has("night"),
        high: 27,
        low: 15,
        tomorrow: { code: 61, high: 22, low: 14 },
        feelsLike: 24.6,
        humidity: 58,
        wind: { speed: 14, direction: 240 },
        uv: 5.2,
        precipitation: 0,
        sunrise: hour - 6 * 3_600_000,
        sunset: hour + 5 * 3_600_000,
        hourly: codes.map((c, i) => ({ time: hour + i * 3_600_000, temperature: 23.4 - Math.abs(i - 3) * 0.9 + (i > 12 ? 2 : 0), code: c, isDay: i < 6 || i > 19, rain: c >= 61 ? 40 + i * 3 : i === 7 ? 25 : 0 })),
        days: Array.from({ length: 10 }, (_, i) => {
          const d = new Date(now + i * 86_400_000);
          const date = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
          const c = [2, 61, 0, 1, 3, 80, 95, 0, 0, 2][i];
          return { date, code: c, high: 27 - i * 0.8 + (i % 3), low: 15 - i * 0.5 + (i % 2), rain: c >= 61 ? 60 + i * 2 : i === 4 ? 20 : null, sunrise: null, sunset: null };
        }),
        timezone: null,
        fahrenheit: false,
      },
      weatherError: null,
      events: [
        { uid: "a", title: "Reunión de diseño", location: "https://meet.google.com/abc-defg-hij", start: now + 9 * 60_000, end: now + 69 * 60_000, allDay: false, calendar: "Trabajo", join: "meet" },
        { uid: "b", title: "Cena con Marta", location: null, start: now + 5 * 3_600_000, end: now + 7 * 3_600_000, allDay: false, calendar: "Personal" },
        { uid: "c", title: "Cumpleaños de Lucía", location: null, start: now + 20 * 3_600_000, end: now + 44 * 3_600_000, allDay: true, calendar: "Personal" },
      ],
      calendarError: null,
    });
  }
  return today;
}

/** The next event that has not started, if it starts within `withinMs`. */
export function soonest(events: TodayPayload["events"], now: number, withinMs: number) {
  return events.find((e) => !e.allDay && e.start > now && e.start - now <= withinMs) ?? null;
}
