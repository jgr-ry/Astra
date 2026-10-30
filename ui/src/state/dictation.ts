// Dictation (crates/astra-app/src/dictation.rs): what Rust says about the
// model and the microphone (`astra://dictation`), the meter while listening
// (`astra://dictation-level`), and one dictation at a time whose words go back
// to the field that asked for them (`astra://dictation-result`).
//
// In a plain browser (`npm run dev`) a dictation is faked: `?dictation=none`
// shows the first-time choice of model, `?dictation=download` a download.

import { createSignal, type Accessor } from "solid-js";
import { dictationBridge, IS_TAURI, on, type DictationModel, type DictationResult, type DictationStatus } from "../shared/bridge";

export type DictationOutcome = { text: string } | { error: string };

export interface DictationStore {
  status: Accessor<DictationStatus>;
  /** The loudness heard now, 0–1 (while listening). */
  level: Accessor<number>;
  /** Which field is dictating ("chat", "palette"), if one is. */
  owner: Accessor<string | null>;
  /** Listens for `owner`; resolves with the words or why there are none. */
  start(owner: string): Promise<DictationOutcome>;
  /** Finish now: what was said so far is written. */
  stop(): void;
  /** Stop and forget it. */
  discard(): void;
  /** Downloads a model; resolves with an error code, or null when it is ready. */
  download(model: DictationModel): Promise<string | null>;
  cancelDownload(): void;
  dispose(): void;
}

const IDLE: DictationStatus = { available: false, model: null, download: null, phase: "idle" };

export function createDictationStore(): DictationStore {
  const [status, setStatus] = createSignal<DictationStatus>(IDLE);
  const [level, setLevel] = createSignal(0);
  const [owner, setOwner] = createSignal<string | null>(null);
  let waiting: { id: number | null; resolve: (o: DictationOutcome) => void } | null = null;
  // A result may come before `start` has its id back: kept until then.
  const early = new Map<number, DictationResult>();

  const settle = (r: DictationResult) => {
    const w = waiting;
    waiting = null;
    setOwner(null);
    setLevel(0);
    w?.resolve(r.error ? { error: r.error } : { text: r.text });
  };

  const unlisten = [
    on<DictationStatus>("astra://dictation", setStatus),
    on<{ level: number }>("astra://dictation-level", (l) => setLevel(l.level)),
    on<DictationResult>("astra://dictation-result", (r) => {
      if (waiting && waiting.id === r.id) settle(r);
      else early.set(r.id, r);
    }),
  ];
  void dictationBridge.status().then((s) => s && setStatus(s));

  const store: DictationStore = {
    status,
    level,
    owner,
    async start(who) {
      if (waiting) return { error: "busy" };
      setOwner(who);
      return new Promise<DictationOutcome>((resolve) => {
        waiting = { id: null, resolve };
        void dictationBridge.start().then((r) => {
          if (!waiting) return;
          if (!r.ok) {
            const w = waiting;
            waiting = null;
            setOwner(null);
            w.resolve({ error: r.error });
            return;
          }
          waiting.id = r.value;
          const got = early.get(r.value);
          early.clear();
          if (got) settle(got);
        });
      });
    },
    stop: () => void dictationBridge.stop(),
    discard() {
      void dictationBridge.discard();
      // Answered now: whatever Rust still writes for it comes to no one.
      const w = waiting;
      waiting = null;
      setOwner(null);
      setLevel(0);
      w?.resolve({ error: "discarded" });
    },
    async download(model) {
      const r = await dictationBridge.download(model === "fast" ? "tiny" : "base");
      return r.ok ? null : r.error;
    },
    cancelDownload: () => void dictationBridge.cancelDownload(),
    dispose: () => unlisten.forEach((u) => void u.then((f) => f())),
  };
  if (!IS_TAURI) return preview(store, setStatus, setLevel, setOwner);
  return store;
}

/** The browser preview: a model there (or not, or coming), and a dictation
 *  that listens for two seconds and writes a sentence. */
function preview(
  store: DictationStore,
  setStatus: (s: DictationStatus) => void,
  setLevel: (l: number) => void,
  setOwner: (o: string | null) => void,
): DictationStore {
  const q = new URLSearchParams(location.search).get("dictation");
  const base: DictationStatus = { available: true, model: q === "none" || q === "download" ? null : "better", download: null, phase: "idle" };
  if (q === "download") base.download = { model: "better", done: 118_000_000, total: 292_886_385 };
  setStatus(base);
  let timer = 0;
  return {
    ...store,
    async start(who) {
      setOwner(who);
      setStatus({ ...base, phase: "listening" });
      return new Promise((resolve) => {
        const t0 = Date.now();
        timer = window.setInterval(() => {
          const t = (Date.now() - t0) / 1000;
          setLevel(0.45 + 0.35 * Math.abs(Math.sin(t * 7)));
          if (t > 2) {
            window.clearInterval(timer);
            setLevel(0);
            setStatus({ ...base, phase: "transcribing" });
            window.setTimeout(() => {
              setStatus(base);
              setOwner(null);
              resolve({ text: "Recuérdame llamar a Ana mañana a las cinco" });
            }, 700);
          }
        }, 60);
      });
    },
    async download(model) {
      base.model = model;
      setStatus({ ...base });
      return null;
    },
  };
}
