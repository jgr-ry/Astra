// The timer (ADR 0015): Rust keeps it (it runs with the drop closed and across
// a restart); the page and the notch count down from its end time, once a
// second, only while it runs.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, timerBridge, type TimerEvent, type TimerView } from "../shared/bridge";

const IDLE: TimerView = { state: "idle", phase: null, left: 0, total: 0, endsAt: null, round: 0, rounds: 4 };

export interface TimerStore {
  view: Accessor<TimerView>;
  /** What ended last by itself and when (Unix ms), for "time's up" on the page. */
  ended: Accessor<{ phase: TimerEvent["view"]["phase"]; total: number; at: number } | null>;
  /** Back to choosing a length (after "time's up"). */
  dismissEnded(): void;
  /** Left now (ms), counting down while it runs. */
  left: Accessor<number>;
  /** How much is done, 0–1 (for the ring). */
  done: Accessor<number>;
  start(seconds: number): void;
  pomodoro(): void;
  pause(): void;
  resume(): void;
  stop(): void;
  skip(): void;
  add(minutes: number): void;
}

/** "mm:ss", or "h:mm:ss" past an hour. */
export function clock(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const two = (n: number) => String(n).padStart(2, "0");
  return h > 0 ? `${h}:${two(m)}:${two(sec)}` : `${two(m)}:${two(sec)}`;
}

export function createTimerStore(onEnded: (e: TimerEvent) => void): TimerStore {
  const [view, setView] = createSignal<TimerView>(IDLE);
  const [ended, setEnded] = createSignal<{ phase: TimerView["phase"]; total: number; at: number } | null>(null);
  const [now, setNow] = createSignal(Date.now());
  let ticker = 0;
  const follow = (v: TimerView | null) => {
    if (!v) return;
    setView(v);
    setNow(Date.now());
    window.clearInterval(ticker);
    // Only while it runs: an idle or paused timer costs nothing.
    if (v.state === "running") ticker = window.setInterval(() => setNow(Date.now()), 1000);
  };
  const unlisten = on<TimerEvent>("astra://timer", (e) => {
    const before = view();
    follow(e.view);
    if (e.ended) {
      setEnded({ phase: e.ended.phase, total: before.total, at: Date.now() });
      onEnded(e);
    } else if (e.view.state !== "idle") setEnded(null);
  });
  void timerBridge.get().then(follow);
  onCleanup(() => {
    window.clearInterval(ticker);
    void unlisten.then((f) => f());
  });

  // A plain browser (`npm run dev`): a countdown that runs in the page.
  const local = (v: Partial<TimerView>) => follow({ ...view(), ...v });

  const left = () => {
    const v = view();
    return v.state === "running" && v.endsAt !== null ? Math.max(0, v.endsAt - now()) : v.left;
  };
  return {
    view,
    ended,
    dismissEnded: () => setEnded(null),
    left,
    done: () => {
      const v = view();
      return v.total > 0 ? Math.min(1, Math.max(0, 1 - left() / v.total)) : 0;
    },
    start(seconds) {
      if (!IS_TAURI) return local({ state: "running", phase: "countdown", total: seconds * 1000, left: seconds * 1000, endsAt: Date.now() + seconds * 1000 });
      void timerBridge.start(false, seconds).then(follow);
    },
    pomodoro() {
      if (!IS_TAURI) return local({ state: "running", phase: "focus", total: 25 * 60_000, left: 25 * 60_000, endsAt: Date.now() + 25 * 60_000, round: 1 });
      void timerBridge.start(true).then(follow);
    },
    pause() {
      if (!IS_TAURI) return local({ state: "paused", left: left(), endsAt: null });
      void timerBridge.pause().then(follow);
    },
    resume() {
      if (!IS_TAURI) return local({ state: "running", endsAt: Date.now() + view().left });
      void timerBridge.resume().then(follow);
    },
    stop() {
      if (!IS_TAURI) return follow(IDLE);
      void timerBridge.stop().then(follow);
    },
    skip() {
      if (!IS_TAURI) return follow(IDLE);
      void timerBridge.skip().then(follow);
    },
    add(minutes) {
      if (!IS_TAURI) return local({ total: view().total + minutes * 60_000, endsAt: (view().endsAt ?? Date.now()) + minutes * 60_000, left: view().left + minutes * 60_000 });
      void timerBridge.add(minutes).then(follow);
    },
  };
}
