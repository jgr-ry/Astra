// The timer page (ADR 0015): a ring counting down, quick lengths and a length
// of your own — or, on its other face, the stopwatch (M-5): start, pause,
// reset. Under it, the reminders (ADR 0021): a line to type one with its
// time inside ("llamar a Ana a las 17:00") and the ones waiting.

import { leave } from "../../shared/leave";
import { createEffect, createSignal, For, Match, on, onCleanup, Show, Switch, type Accessor, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import { keyboard } from "../../shared/keyboard";
import { Rolling } from "../../shared/Rolling";
import { whenText, type RemindersStore } from "../../state/reminders";
import type { ReminderError } from "../../shared/bridge";
import { clock, UP_FOR, type TimerStore } from "../../state/timer";
import { openingFace, type StopwatchStore, type TimerFace } from "../../state/stopwatch";
import { countUp } from "../notch";
import type { ViewSpec } from "../Panel";
import "./timer.css";

const PRESETS = [5, 10, 15, 25];
const RING = 2 * Math.PI * 46;
/** Reminders listed before "+N more". */
const SHOWN = 3;
const WIDTH = 420;
const TIMER_H = 172;
/** The reminders block: the field, each row, the "why not" line. */
const FIELD_H = 46;
const ROW_H = 30;
const ERROR_H = 20;
/** Room under the list for the page dots. */
const DOTS_H = 14;

/** What the palette hands over: the words typed there and, when they could
 *  not be set as a reminder, why (shown under the field). */
export interface ReminderDraftText {
  text: string;
  error: ReminderError | null;
}

export interface ReminderDraft {
  /** Text to put in the field when the page shows (from the palette), then cleared. */
  draft: Accessor<ReminderDraftText | null>;
  clearDraft: () => void;
}

export function timerView(
  catalog: Catalog,
  timer: TimerStore,
  reminders: RemindersStore,
  open: Accessor<boolean>,
  draft: ReminderDraft,
  stopwatch: StopwatchStore,
): ViewSpec {
  // The length of your own, kept while ASTRA runs (the page is built again each time it opens).
  const [mine, setMine] = createSignal(20);
  const [face, setFace] = createSignal<TimerFace>("timer");
  const [typing, setTyping] = createSignal(false);
  const [error, setError] = createSignal<string | null>(null);
  return {
    id: "timer",
    get size() {
      const n = Math.min(SHOWN, reminders.list().length) + (reminders.list().length > SHOWN ? 1 : 0);
      return { width: WIDTH, height: TIMER_H + FIELD_H + n * ROW_H + (error() ? ERROR_H : 0) + DOTS_H };
    },
    get stay() {
      return typing();
    },
    render: () => (
      <>
        <FaceSwitch catalog={catalog} face={face} setFace={setFace} timer={timer} stopwatch={stopwatch} open={open} />
        <Show when={face() === "stopwatch"} fallback={<TimerPanel catalog={catalog} timer={timer} mine={mine} setMine={setMine} />}>
          <StopwatchPanel catalog={catalog} stopwatch={stopwatch} open={open} />
        </Show>
        <RemindersBlock catalog={catalog} reminders={reminders} open={open} draft={draft} typing={setTyping} error={error} setError={setError} />
      </>
    ),
  };
}

/** The reminders under the timer. The field takes the keyboard only while the
 *  user is in it; Enter sets the reminder; a phrase without a time says so. */
function RemindersBlock(props: {
  catalog: Catalog;
  reminders: RemindersStore;
  open: Accessor<boolean>;
  draft: ReminderDraft;
  typing: (on: boolean) => void;
  error: Accessor<string | null>;
  setError: (e: string | null) => void;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`reminders.${k}`, a);
  const [text, setText] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  let input!: HTMLInputElement;
  const kb = keyboard.owner("reminders");
  const take = () => {
    if (!kb.held()) kb.claim();
    props.typing(true);
  };
  const give = () => {
    kb.release();
    props.typing(false);
  };
  createEffect(on(props.open, (o) => !o && give()));
  onCleanup(give);
  // From the palette: the words already typed there, ready to finish.
  createEffect(() => {
    const d = props.draft.draft();
    if (d === null) return;
    props.draft.clearDraft();
    setText(d.text);
    props.setError(d.error);
    take();
    requestAnimationFrame(() => {
      input?.focus();
      input?.setSelectionRange(input.value.length, input.value.length);
    });
  });
  const submit = async () => {
    const phrase = text().trim();
    if (!phrase || busy()) return;
    setBusy(true);
    const r = await props.reminders.add(phrase);
    setBusy(false);
    if (r.ok) {
      setText("");
      props.setError(null);
    } else {
      props.setError(r.error);
    }
  };
  const list = () => props.reminders.list();
  const shown = () => list().slice(0, SHOWN);
  const more = () => list().length - shown().length;
  const [now, setNow] = createSignal(Date.now());
  createEffect(() => {
    if (!props.open()) return;
    setNow(Date.now());
    const timer = window.setInterval(() => setNow(Date.now()), 30_000);
    onCleanup(() => window.clearInterval(timer));
  });
  const when = (at: number) => whenText(at, now(), (d, o) => props.catalog.date(d, o), (k, a) => props.catalog.t(k, a));
  return (
    <div class="rm" data-error={props.error() ? "" : undefined}>
      <form
        class="rm-field"
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <svg class="rm-bell" viewBox="0 0 24 24" aria-hidden="true">
          <path d="M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14zM10 20.5a2 2 0 0 0 4 0" />
        </svg>
        <input
          ref={input}
          class="rm-input"
          type="text"
          value={text()}
          placeholder={t("placeholder")}
          aria-label={t("title")}
          maxLength={240}
          autocomplete="off"
          spellcheck={false}
          onInput={(e) => {
            setText(e.currentTarget.value);
            if (props.error()) props.setError(null);
          }}
          onFocus={take}
          onBlur={give}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              setText("");
              props.setError(null);
              input.blur();
            }
          }}
        />
        <button type="submit" class="rm-add" disabled={!text().trim() || busy()} aria-label={t("add")}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M12 5v14M5 12h14" />
          </svg>
        </button>
      </form>
      <Show when={props.error()}>{(e) => <div class="rm-error" role="alert">{t(`error.${e()}`)}</div>}</Show>
      <ul class="rm-list" aria-label={t("title")}>
        <For each={shown()}>
          {(r, i) => (
            <li class="rm-row" style={{ "--i": String(i()) }}>
              <span class="rm-text">{r.text}</span>
              <span class="rm-when">{when(r.at)}</span>
              <button class="rm-remove" aria-label={t("remove", { text: r.text })} onClick={(e) => leave([e.currentTarget.closest(".rm-row")], () => props.reminders.remove(r.id))}>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path d="M7 7l10 10M17 7 7 17" />
                </svg>
              </button>
            </li>
          )}
        </For>
        <Show when={more() > 0}>
          <li class="rm-more">{t("more", { count: more() })}</li>
        </Show>
      </ul>
    </div>
  );
}

function TimerPanel(props: {
  catalog: Catalog;
  timer: TimerStore;
  mine: () => number;
  setMine: (f: (m: number) => number) => void;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`timer.${k}`, a);
  const v = () => props.timer.view();
  const mine = props.mine;
  const setMine = props.setMine;
  const up = () => {
    const e = props.timer.ended();
    return e && v().state === "idle" && Date.now() - e.at < UP_FOR ? e : null;
  };
  return (
    <div class="tm" data-state={v().state}>
      <div class="tm-ring" role="timer" aria-label={clock(props.timer.left())}>
        <svg viewBox="0 0 100 100" aria-hidden="true">
          <circle class="tm-track" cx="50" cy="50" r="46" />
          <circle class="tm-done" cx="50" cy="50" r="46" stroke-dasharray={String(RING)} stroke-dashoffset={String(RING * props.timer.done())} />
        </svg>
        <span class="tm-time">
          <Rolling text={up() ? "00:00" : v().state === "idle" ? clock(mine() * 60_000) : clock(props.timer.left())} />
        </span>
      </div>
      <div class="tm-side">
        <Switch>
          <Match when={up()}>
            {(e) => (
              <>
                <span class="tm-title">{t("up")}</span>
                <span class="tm-sub">{t("upHint", { time: clock(e().total) })}</span>
                <div class="tm-row">
                  <button class="tm-go" onClick={() => props.timer.start(Math.round(e().total / 1000))}>
                    {t("again")}
                  </button>
                  <button class="tm-chip" onClick={() => props.timer.dismissEnded()}>
                    {t("other")}
                  </button>
                </div>
              </>
            )}
          </Match>
          <Match when={v().state === "idle"}>
            <div class="tm-presets">
              <For each={PRESETS}>
                {(m) => (
                  <button class="tm-chip" onClick={() => props.timer.start(m * 60)}>
                    {t("minutes", { count: m })}
                  </button>
                )}
              </For>
            </div>
            <div class="tm-row">
              <button class="tm-step" aria-label={t("less")} onClick={() => setMine((m) => Math.max(1, m - (m > 10 ? 5 : 1)))}>
                −
              </button>
              <span class="tm-mine">{t("minutes", { count: mine() })}</span>
              <button class="tm-step" aria-label={t("more")} onClick={() => setMine((m) => Math.min(180, m + (m >= 10 ? 5 : 1)))}>
                +
              </button>
              <button class="tm-go" onClick={() => props.timer.start(mine() * 60)}>
                {t("start")}
              </button>
            </div>
          </Match>
          <Match when={true}>
            <span class="tm-title">{t("countdown")}</span>
            <span class="tm-sub">{v().state === "paused" ? t("paused") : t("endsAt", { time: props.catalog.date(new Date(Date.now() + props.timer.left()), { hour: "numeric", minute: "2-digit" }) })}</span>
            <div class="tm-row">
              <Show
                when={v().state === "running"}
                fallback={
                  <button class="tm-go" onClick={() => props.timer.resume()}>
                    {t("resume")}
                  </button>
                }
              >
                <button class="tm-go" onClick={() => props.timer.pause()}>
                  {t("pause")}
                </button>
              </Show>
              <button class="tm-chip" onClick={() => props.timer.add(1)}>
                {t("plusOne")}
              </button>
              <button class="tm-chip" onClick={() => props.timer.stop()}>
                {t("stop")}
              </button>
            </div>
          </Match>
        </Switch>
      </div>
    </div>
  );
}

/** "Temporizador | Cronómetro" at the top right; opening, the face that is
 *  going (openingFace). */
function FaceSwitch(props: {
  catalog: Catalog;
  face: Accessor<TimerFace>;
  setFace: (f: TimerFace) => void;
  timer: TimerStore;
  stopwatch: StopwatchStore;
  open: Accessor<boolean>;
}): JSX.Element {
  const t = (k: string) => props.catalog.t(`timer.${k}`);
  createEffect(on(props.open, (o) => o && props.setFace(openingFace(props.face(), props.timer.view(), props.stopwatch.view()))));
  props.setFace(openingFace(props.face(), props.timer.view(), props.stopwatch.view()));
  return (
    <div class="tm-faces" role="tablist" aria-label={t("faces")}>
      <For each={["timer", "stopwatch"] as TimerFace[]}>
        {(f) => (
          <button class="tm-face" role="tab" aria-selected={props.face() === f} data-on={props.face() === f ? "" : undefined} onClick={() => props.setFace(f)}>
            {t(f === "timer" ? "countdown" : "stopwatch")}
          </button>
        )}
      </For>
    </div>
  );
}

/** The stopwatch: a ring that sweeps each minute, the time counted, and
 *  start / pause / reset. Ticks only while the page is open and it runs. */
function StopwatchPanel(props: { catalog: Catalog; stopwatch: StopwatchStore; open: Accessor<boolean> }): JSX.Element {
  const t = (k: string) => props.catalog.t(`timer.${k}`);
  const v = () => props.stopwatch.view();
  const [now, setNow] = createSignal(Date.now());
  createEffect(() => {
    if (!props.open() || v().state !== "running") return;
    setNow(Date.now());
    const id = window.setInterval(() => setNow(Date.now()), 250);
    onCleanup(() => window.clearInterval(id));
  });
  const elapsed = () => props.stopwatch.elapsed(now());
  const sweep = () => (Math.floor(elapsed() / 1000) % 60) / 60;
  return (
    <div class="tm" data-state={v().state} data-face="stopwatch">
      <div class="tm-ring" role="timer" aria-label={countUp(elapsed())}>
        <svg viewBox="0 0 100 100" aria-hidden="true">
          <circle class="tm-track" cx="50" cy="50" r="46" />
          <circle class="tm-done" cx="50" cy="50" r="46" stroke-dasharray={String(RING)} stroke-dashoffset={String(RING * (1 - sweep()))} />
        </svg>
        <span class="tm-time">
          <Rolling text={countUp(elapsed())} />
        </span>
      </div>
      <div class="tm-side">
        <span class="tm-title">{t("stopwatch")}</span>
        <span class="tm-sub">{v().state === "paused" ? t("paused") : v().state === "running" ? t("counting") : t("stopwatchHint")}</span>
        <div class="tm-row">
          <Show
            when={v().state === "running"}
            fallback={
              <button class="tm-go" onClick={() => props.stopwatch.start()}>
                {v().state === "paused" ? t("resume") : t("start")}
              </button>
            }
          >
            <button class="tm-go" onClick={() => props.stopwatch.pause()}>
              {t("pause")}
            </button>
          </Show>
          <Show when={v().state !== "idle"}>
            <button class="tm-chip" onClick={() => props.stopwatch.reset()}>
              {t("reset")}
            </button>
          </Show>
        </div>
      </div>
    </div>
  );
}
