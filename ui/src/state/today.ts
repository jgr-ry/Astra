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
    setToday({
      weather: { temperature: 23.4, code: 2, isDay: true, high: 27, low: 15, tomorrow: { code: 61, high: 22, low: 14 } },
      weatherError: null,
      events: [
        { uid: "a", title: "Reunión de diseño", location: "Sala 2", start: now + 9 * 60_000, end: now + 69 * 60_000, allDay: false, calendar: "Trabajo" },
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
