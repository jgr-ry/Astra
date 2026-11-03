// The stopwatch beside the timer (M-5): Rust keeps it (it counts with the drop
// closed and across a restart); the page and the pill count from when it
// started, only while they are on show.
//
// In a plain browser (`npm run dev`) it runs in the page; `?stopwatch` starts
// one that has been going for 3 minutes.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, stopwatchBridge, type StopwatchView } from "../shared/bridge";

const IDLE: StopwatchView = { state: "idle", elapsed: 0, startedAt: null };

export interface StopwatchStore {
  view: Accessor<StopwatchView>;
  /** Counted at `now` (Unix ms): whoever shows it ticks it. */
  elapsed(now: number): number;
  start(): void;
  pause(): void;
  reset(): void;
}

/** The timer page's two faces. */
export type TimerFace = "timer" | "stopwatch";

/** The face the timer page opens on: the stopwatch while it is going and the timer
 *  is not; otherwise the last one picked. */
export function openingFace(last: TimerFace, timer: { state: string }, stopwatch: { state: string }): TimerFace {
  if (stopwatch.state !== "idle" && timer.state === "idle") return "stopwatch";
  if (timer.state !== "idle" && stopwatch.state === "idle") return "timer";
  return last;
}

/** What the stopwatch has counted at `now`, from its view. */
export function stopwatchElapsed(v: StopwatchView, now: number): number {
  return v.state === "running" && v.startedAt !== null ? Math.max(v.elapsed, now - v.startedAt) : v.elapsed;
}

export function createStopwatchStore(): StopwatchStore {
  const [view, setView] = createSignal<StopwatchView>(IDLE);
  const follow = (v: StopwatchView | null) => v && setView(v);
  const unlisten = on<StopwatchView>("astra://stopwatch", follow);
  void stopwatchBridge.get().then(follow);
  onCleanup(() => void unlisten.then((f) => f()));
  if (!IS_TAURI && new URLSearchParams(location.search).has("stopwatch")) {
    setView({ state: "running", elapsed: 0, startedAt: Date.now() - 3 * 60_000 - 12_000 });
  }
  const elapsed = (now: number) => stopwatchElapsed(view(), now);
  return {
    view,
    elapsed,
    start() {
      const v = view();
      if (!IS_TAURI) {
        if (v.state !== "running") setView({ state: "running", elapsed: v.elapsed, startedAt: Date.now() - v.elapsed });
        return;
      }
      void stopwatchBridge.start().then(follow);
    },
    pause() {
      if (!IS_TAURI) return void setView({ state: "paused", elapsed: elapsed(Date.now()), startedAt: null });
      void stopwatchBridge.pause().then(follow);
    },
    reset() {
      if (!IS_TAURI) return void setView(IDLE);
      void stopwatchBridge.reset().then(follow);
    },
  };
}
