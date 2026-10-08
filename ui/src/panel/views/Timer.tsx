// The timer page (ADR 0015): a ring counting down, quick lengths, a length of
// your own, and the pomodoro (focus, breaks, a long break every few rounds).

import { createSignal, For, Match, Show, Switch, type JSX } from "solid-js";
import type { Pomodoro } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { clock, type TimerStore } from "../../state/timer";
import type { ViewSpec } from "../Panel";
import "./timer.css";

const PRESETS = [5, 10, 15, 25];
const RING = 2 * Math.PI * 46;

export function timerView(catalog: Catalog, timer: TimerStore, pomodoro: () => Pomodoro): ViewSpec {
  // The length of your own, kept while ASTRA runs (the page is built again each time it opens).
  const [mine, setMine] = createSignal(20);
  return {
    id: "timer",
    size: { width: 420, height: 172 },
    render: () => <TimerPanel catalog={catalog} timer={timer} pomodoro={pomodoro} mine={mine} setMine={setMine} />,
  };
}

/** "Time's up" stays on the page this long after a countdown ends. */
const UP_FOR = 120_000;

function TimerPanel(props: {
  catalog: Catalog;
  timer: TimerStore;
  pomodoro: () => Pomodoro;
  mine: () => number;
  setMine: (f: (m: number) => number) => void;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`timer.${k}`, a);
  const v = () => props.timer.view();
  const mine = props.mine;
  const setMine = props.setMine;
  const up = () => {
    const e = props.timer.ended();
    return e && e.phase === "countdown" && v().state === "idle" && Date.now() - e.at < UP_FOR ? e : null;
  };
  const phaseLabel = () => {
    const x = v();
    switch (x.phase) {
      case "focus":
        return t("focusRound", { round: x.round, rounds: x.rounds });
      case "break":
        return t("break");
      case "longBreak":
        return t("longBreak");
      default:
        return t("countdown");
    }
  };
  return (
    <div class="tm" data-state={v().state} data-phase={v().phase ?? undefined}>
      <div class="tm-ring" role="timer" aria-label={clock(props.timer.left())}>
        <svg viewBox="0 0 100 100" aria-hidden="true">
          <circle class="tm-track" cx="50" cy="50" r="46" />
          <circle class="tm-done" cx="50" cy="50" r="46" stroke-dasharray={String(RING)} stroke-dashoffset={String(RING * props.timer.done())} />
        </svg>
        <span class="tm-time">{up() ? "00:00" : v().state === "idle" ? clock(mine() * 60_000) : clock(props.timer.left())}</span>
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
            <button class="tm-pomodoro" onClick={() => props.timer.pomodoro()}>
              <span>{t("pomodoro")}</span>
              <small>{t("pomodoroHint", { focus: props.pomodoro().focus, rest: props.pomodoro().shortBreak })}</small>
            </button>
          </Match>
          <Match when={v().state === "ready"}>
            <span class="tm-title">{t("ready", { round: v().round })}</span>
            <span class="tm-sub">{t("readyHint")}</span>
            <div class="tm-row">
              <button class="tm-go" onClick={() => props.timer.pomodoro()}>
                {t("startRound")}
              </button>
              <button class="tm-chip" onClick={() => props.timer.stop()}>
                {t("stop")}
              </button>
            </div>
          </Match>
          <Match when={true}>
            <span class="tm-title">{phaseLabel()}</span>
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
              <Show when={v().phase !== "countdown"}>
                <button class="tm-chip" onClick={() => props.timer.skip()}>
                  {t("skip")}
                </button>
              </Show>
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
