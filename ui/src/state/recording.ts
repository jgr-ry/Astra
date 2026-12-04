// Recording the screen (crates/astra-app/src/record.rs): Rust records and
// keeps the state; the page shows the red dot and the time in the closed
// notch or island, and asks to start or stop.
//
// In a plain browser (`npm run dev`) `?recording` shows one 42 seconds in
// (`?recording=saving`: being saved).

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, recordBridge, type RecordStatus } from "../shared/bridge";

export interface RecordingStore {
  status: Accessor<RecordStatus>;
  /** Recording can be done here and is on. */
  available: Accessor<boolean>;
  /** Going on (or starting): the notch shows it and a tap stops it. */
  busy: Accessor<boolean>;
  /** How long it has been recording at `now` (ms). */
  elapsed(now: number): number;
  start(): Promise<{ ok: true } | { ok: false; error: string }>;
  stop(): void;
}

const IDLE: RecordStatus = { state: "idle", available: false, error: null, why: null };

/** How long a recording in `s` has gone on at `now` (0 unless recording). */
export function recordElapsed(s: RecordStatus, now: number): number {
  return s.state === "recording" ? Math.max(0, now - s.since) : 0;
}

/** The error codes the page has words for (anything else: "other"). */
export const RECORD_ERRORS = ["unsupported", "capture", "encoder", "disk", "folder", "nothing"] as const;

export function recordError(code: string): (typeof RECORD_ERRORS)[number] | "other" {
  return (RECORD_ERRORS as readonly string[]).includes(code) ? (code as (typeof RECORD_ERRORS)[number]) : "other";
}

export function createRecordingStore(onProblem: (s: RecordStatus) => void): RecordingStore {
  const [status, setStatus] = createSignal<RecordStatus>(IDLE);
  // How long it went on, kept while it is being saved (the notch keeps
  // showing it, with the dot gone grey).
  let held = 0;
  const move = (next: RecordStatus) => {
    const was = status();
    if (was.state === "recording" && next.state !== "recording") held = recordElapsed(was, Date.now());
    if (next.state === "idle" || next.state === "starting") held = 0;
    setStatus(next);
  };
  const follow = (s: RecordStatus | null) => {
    if (!s) return;
    move(s);
    // A failure, or one that stopped by itself (two hours, the disk full): said.
    if (s.state === "idle" && (s.error || (s.why && s.why !== "asked" && s.why !== "exit"))) onProblem(s);
  };
  const unlisten = on<RecordStatus>("astra://recording", follow);
  onCleanup(() => void unlisten.then((f) => f()));
  void recordBridge.status().then(follow);
  const query = new URLSearchParams(location.search);
  if (!IS_TAURI && query.has("recording")) {
    const saving = query.get("recording") === "saving";
    if (saving) held = 63_000;
    setStatus(saving ? { state: "saving", available: true, error: null, why: null } : { state: "recording", since: Date.now() - 42_000, available: true, error: null, why: null });
  } else if (!IS_TAURI && query.has("canRecord")) {
    setStatus({ ...IDLE, available: true });
  }
  return {
    status,
    available: () => status().available,
    busy: () => status().state === "recording" || status().state === "starting",
    elapsed: (now) => (status().state === "saving" ? held : recordElapsed(status(), now)),
    async start() {
      if (!IS_TAURI) {
        move({ state: "recording", since: Date.now(), available: true, error: null, why: null });
        return { ok: true };
      }
      const r = await recordBridge.start();
      return r.ok ? { ok: true } : { ok: false, error: r.error };
    },
    stop() {
      if (!IS_TAURI) {
        move({ ...status(), state: "idle" } as RecordStatus);
        return;
      }
      // Shown as saving at once; Rust says when it is done.
      move({ ...status(), state: "saving" } as RecordStatus);
      void recordBridge.stop();
    },
  };
}
