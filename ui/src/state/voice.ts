// «Oye ASTRA» in the island (crates/astra-app/src/voice.rs): «Te escucho…»
// with the voice's level, then what was heard, then what was done — or the
// AI's answer, written in the island and read aloud (only for a question
// asked by voice). Esc or a click stops the reading and closes it.
//
// In a plain browser `?voice=listening` (or thinking, speaking, done, error)
// keeps one moment on show; `?voice` plays them in turn.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, voiceBridge, type VoiceEvent } from "../shared/bridge";

export type VoicePhase = "idle" | "listening" | "thinking" | "answer" | "done" | "error";

export interface VoiceState {
  phase: VoicePhase;
  /** What was heard, once written down. */
  heard: string | null;
  /** The AI's answer so far (phase "answer"). */
  answer: string;
  /** The answer is still being written. */
  writing: boolean;
  /** Done here: `voice.done.<what>` with its detail. */
  what: string | null;
  detail: string | null;
  /** Could not: `voice.error.<code>`. */
  code: string | null;
  speaking: boolean;
}

export const IDLE_VOICE: VoiceState = { phase: "idle", heard: null, answer: "", writing: false, what: null, detail: null, code: null, speaking: false };

/** What the island shows once `e` arrives (pure). */
export function nextVoice(s: VoiceState, e: VoiceEvent): VoiceState {
  switch (e.kind) {
    case "listening":
      return { ...IDLE_VOICE, phase: "listening", speaking: s.speaking };
    case "level":
      return s;
    case "thinking":
      return { ...s, phase: "thinking", heard: e.heard ?? s.heard };
    case "done":
      return { ...s, phase: "done", what: e.what, detail: e.detail };
    case "error":
      return { ...s, phase: "error", code: e.code, detail: e.detail };
    case "ask":
    case "screen":
      return { ...s, phase: "answer", heard: e.question, answer: "", writing: true };
    case "speaking":
      return { ...s, speaking: e.on };
  }
}

/** How long a moment stays before the island closes by itself (ms); null: until it is over. */
export function voiceLinger(s: VoiceState): number | null {
  if (s.phase === "done") return 2600;
  if (s.phase === "error") return 3600;
  // The answer stays while it is written and read, then a little longer to read it.
  if (s.phase === "answer") return s.writing || s.speaking ? null : 8000;
  return null;
}

/** The voice's level as the bars of the waveform: `n` bars, each its own
 *  height around the level (a gentle wave across them), 0.12–1. */
export function waveBars(level: number, n: number, t: number): number[] {
  const l = Math.max(0, Math.min(1, level));
  return Array.from({ length: n }, (_, i) => {
    const centre = 1 - Math.abs(i - (n - 1) / 2) / ((n - 1) / 2 + 0.5);
    const wobble = 0.55 + 0.45 * Math.sin(t / 90 + i * 1.7);
    return Math.max(0.12, Math.min(1, 0.12 + l * centre * wobble * 1.3));
  });
}

export interface VoiceStore {
  state: Accessor<VoiceState>;
  level: Accessor<number>;
  /** The chat's answer to the spoken question (from the chat store);
   *  `failed`: it could not be asked (said in the island, not read aloud). */
  setAnswer(text: string, writing: boolean, failed?: boolean): void;
  /** Stop reading aloud and close (Esc, a click, the island closing). */
  dismiss(): void;
  stopSpeaking(): void;
}

export function createVoiceStore(hooks: {
  /** The phrase was heard: open the island on the voice. */
  open: () => void;
  /** Close it (it is done). */
  close: () => void;
  /** A question for the AI, said aloud. */
  ask: (question: string) => void;
  /** The screen, with a question said aloud. */
  screen: (question: string) => void;
  /** A sound when the phrase is heard. */
  chime?: () => void;
}): VoiceStore {
  const [state, setState] = createSignal<VoiceState>(IDLE_VOICE);
  const [level, setLevel] = createSignal(0);
  let timer = 0;
  const linger = (s: VoiceState) => {
    window.clearTimeout(timer);
    const ms = voiceLinger(s);
    if (ms !== null && IS_TAURI) timer = window.setTimeout(() => dismiss(), ms);
  };
  const set = (s: VoiceState) => {
    setState(s);
    linger(s);
  };
  const dismiss = () => {
    window.clearTimeout(timer);
    const was = state().phase;
    if (state().speaking) void voiceBridge.stopSpeaking();
    if (was === "listening") void voiceBridge.cancel();
    else void voiceBridge.done();
    setState(IDLE_VOICE);
    setLevel(0);
    if (was !== "idle") hooks.close();
  };
  const off = on<VoiceEvent>("astra://voice", (e) => {
    if (e.kind === "level") {
      setLevel(e.level);
      return;
    }
    const before = state();
    const next = nextVoice(before, e);
    set(next);
    if (e.kind === "listening") {
      hooks.chime?.();
      hooks.open();
    }
    if (e.kind !== "listening" && e.kind !== "speaking" && before.phase === "idle") hooks.open();
    if (e.kind === "thinking") setLevel(0);
    if (e.kind === "ask") hooks.ask(e.question);
    if (e.kind === "screen") hooks.screen(e.question);
  });
  onCleanup(() => void off.then((f) => f()));

  const store: VoiceStore = {
    state,
    level,
    setAnswer(text, writing, failed = false) {
      const s = state();
      if (s.phase !== "answer" || (s.answer === text && s.writing === writing)) return;
      const done = s.writing && !writing;
      set({ ...s, answer: text, writing });
      // Written: read aloud (Rust reads only with "Responder en voz alta" on).
      if (done && !failed && text.trim() && IS_TAURI) void voiceBridge.speak(text);
    },
    dismiss,
    stopSpeaking: () => void voiceBridge.stopSpeaking(),
  };
  if (!IS_TAURI) preview(setState, setLevel, hooks.open);
  return store;
}

/** The browser preview: one moment kept on show, or all of them in turn. */
function preview(setState: (s: VoiceState) => void, setLevel: (l: number) => void, open: () => void): void {
  const q = new URLSearchParams(location.search);
  if (!q.has("voice")) return;
  const want = q.get("voice") || "cycle";
  const heard = "¿Cuánto tarda la luz del Sol en llegar a la Tierra?";
  const answer = "Unos **8 minutos y 20 segundos**: la luz recorre los ~150 millones de km que nos separan del Sol a casi 300.000 km/s.";
  const moments: Record<string, VoiceState> = {
    listening: { ...IDLE_VOICE, phase: "listening" },
    thinking: { ...IDLE_VOICE, phase: "thinking", heard },
    speaking: { ...IDLE_VOICE, phase: "answer", heard, answer, speaking: true },
    done: { ...IDLE_VOICE, phase: "done", heard: "Pon un temporizador de diez minutos", what: "timer", detail: "600" },
    error: { ...IDLE_VOICE, phase: "error", code: "noApp", detail: "Discordia" },
  };
  const order = ["listening", "thinking", "speaking", "done"];
  let i = Math.max(0, order.indexOf(want));
  setState(moments[want] ?? moments.listening);
  window.setTimeout(open, 300);
  const t0 = Date.now();
  window.setInterval(() => {
    const t = (Date.now() - t0) / 1000;
    setLevel(0.5 + 0.35 * Math.abs(Math.sin(t * 5.3)) * (0.6 + 0.4 * Math.sin(t * 1.7)));
  }, 60);
  if (want === "cycle") {
    window.setInterval(() => {
      i = (i + 1) % order.length;
      setState(moments[order[i]]);
    }, 3200);
  }
}
