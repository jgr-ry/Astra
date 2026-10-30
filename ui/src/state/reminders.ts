// Reminders (ADR 0021): Rust keeps them (they wait with the drop closed and
// across a restart) and tells the page when the list changes; the page adds
// one by its phrase and takes one away.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, remindersBridge, type Reminder, type ReminderError } from "../shared/bridge";

export interface RemindersStore {
  list: Accessor<Reminder[]>;
  /** Sets one from a phrase ("llamar a Ana a las 17:00"); the error says why not. */
  add(phrase: string): Promise<{ ok: true; reminder: Reminder } | { ok: false; error: ReminderError }>;
  remove(id: number): void;
}

const ERRORS: ReminderError[] = ["noTime", "noText", "past", "full"];

export function createRemindersStore(): RemindersStore {
  const [list, setList] = createSignal<Reminder[]>([]);
  const unlisten = on<Reminder[]>("astra://reminders", (l) => setList(l));
  void remindersBridge.get().then((l) => l && setList(l));
  onCleanup(() => void unlisten.then((f) => f()));
  // A plain browser (`npm run dev`): the list lives in the page.
  let nextId = 1;
  return {
    list,
    async add(phrase) {
      if (!IS_TAURI) {
        const r = { id: nextId++, text: phrase, at: Date.now() + 20 * 60_000 };
        setList((l) => [...l, r].sort((a, b) => a.at - b.at));
        return { ok: true, reminder: r };
      }
      const r = await remindersBridge.add(phrase);
      if (r.ok) return { ok: true, reminder: r.value };
      const error = ERRORS.find((e) => e === r.error) ?? "noTime";
      return { ok: false, error };
    },
    remove(id) {
      setList((l) => l.filter((r) => r.id !== id));
      if (IS_TAURI) void remindersBridge.remove(id).then((l) => l && setList(l));
    },
  };
}

/** "Hoy a las 17:00", "Mañana a las 9:00", "sáb 10:30", as the page shows a time. */
export function whenText(at: number, now: number, date: (d: Date, o: Intl.DateTimeFormatOptions) => string, t: (k: string, a?: Record<string, string>) => string): string {
  const d = new Date(at);
  const time = date(d, { hour: "numeric", minute: "2-digit" });
  const day = (ms: number) => Math.floor((ms - new Date(ms).getTimezoneOffset() * 60_000) / 86_400_000);
  const diff = day(at) - day(now);
  if (diff === 0) return t("reminders.today", { time });
  if (diff === 1) return t("reminders.tomorrow", { time });
  if (diff > 1 && diff < 7) return `${date(d, { weekday: "short" })} ${time}`;
  return `${date(d, { day: "numeric", month: "short" })} ${time}`;
}
