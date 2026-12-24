// «Oye ASTRA» in the island (crates/astra-app/src/voice.rs): «Te escucho…»
// with the voice's level, then what was heard, then what was done — or the
// AI's answer, written in the island and read aloud (only for a question
// asked by voice). Esc or a click stops the reading and closes it.
//
// The offline commands are done in Rust, or here when they are the island's
// own (a page, the palette with the words said, a snip, recording: `show`);
// several apps that fit are shown to tap; an action the AI asks for while
// answering a spoken question is allowed or not right here (`confirm`).
//
// In a plain browser `?voice=listening` (or thinking, speaking, done, open,
// choose, confirm, error) keeps one moment on show; `?voice` plays them in turn.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, voiceBridge, type ActionView, type PaletteApp, type VoiceEvent } from "../shared/bridge";

export type VoicePhase = "idle" | "listening" | "thinking" | "answer" | "done" | "choose" | "error";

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
  /** Apps that fit what was said, to tap (phase "choose"). */
  choices: PaletteApp[];
  /** An action the AI asks for while answering, waiting for a yes or a no. */
  confirm: ActionView | null;
}

export const IDLE_VOICE: VoiceState = {
  phase: "idle",
  heard: null,
  answer: "",
  writing: false,
  what: null,
  detail: null,
  code: null,
  speaking: false,
  choices: [],
  confirm: null,
};

/** What the island made of a `show` (main.tsx does it): another page took the
 *  voice's place, or it is done, or it could not. */
export type ShowOutcome = "left" | { done: string; detail?: string } | { error: string; detail?: string };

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
    case "choose":
      return { ...s, phase: "choose", choices: e.apps };
    case "show":
      // Done by the island (the store asks main.tsx).
      return s;
    case "ask":
    case "screen":
      return { ...s, phase: "answer", heard: e.question, answer: "", writing: true };
    case "speaking":
      return { ...s, speaking: e.on };
  }
}

/** How long the words take to leave before the island closes by itself (ms). */
export const VOICE_LEAVE_MS = 240;

/** How long a moment stays before the island closes by itself (ms); null: until it is over. */
export function voiceLinger(s: VoiceState): number | null {
  // Read aloud (the time, the date): until it has been said.
  if (s.speaking && s.phase !== "answer") return null;
  if (s.phase === "done") return 2600;
  // «No te he entendido» comes with three things to say instead: time to read them.
  if (s.phase === "error") return s.code === "notUnderstood" ? 7000 : 3600;
  if (s.phase === "choose") return 15000;
  // The answer stays while it is written and read, then a little longer to read it.
  if (s.phase === "answer") return s.writing || s.speaking ? null : 8000;
  return null;
}

/** The island must not close by itself: it is listening, working, writing or
 *  reading the answer, or waiting for a tap. (Closing drops the command, and
 *  the pointer is rarely near when one speaks.) */
export function voiceHolds(s: VoiceState): boolean {
  if (s.speaking || s.confirm !== null) return true;
  return s.phase === "listening" || s.phase === "thinking" || s.phase === "choose" || (s.phase === "answer" && s.writing);
}

/** The chat's last message, if it answers the question said aloud: the one
 *  there when it was asked (`before`: its id) does not. */
export function answerTo<M extends { id: number; role: string }>(messages: readonly M[], before: number): M | null {
  const last = messages[messages.length - 1];
  return last && last.role === "assistant" && last.id > before ? last : null;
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
  /** Its words are on their way out (the island closes by itself next). */
  leaving: Accessor<boolean>;
  /** The chat's answer to the spoken question (from the chat store);
   *  `failed`: it could not be asked (said in the island, not read aloud). */
  setAnswer(text: string, writing: boolean, failed?: boolean): void;
  /** The action the AI asks for, from the chat's last answer (null: none waiting). */
  setConfirm(view: ActionView | null): void;
  /** The user's answer to it, in the island. */
  answerConfirm(answer: "once" | "no"): void;
  /** One of the apps shown to choose from was tapped. */
  choose(app: PaletteApp): void;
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
  /** What the island does itself: a page, the palette with words, ASTRA's
   *  settings, a snip, recording (crates/astra-app/src/voice.rs `Show`). */
  show?: (target: string, detail: string | null) => ShowOutcome;
  /** Starts an app tapped among several (true: it started). */
  launch?: (app: PaletteApp) => Promise<boolean>;
  /** Allows (or not) the action the AI asks for. */
  answer?: (id: string, answer: "once" | "no") => void;
  /** A sound when the phrase is heard. */
  chime?: () => void;
}): VoiceStore {
  const [state, setState] = createSignal<VoiceState>(IDLE_VOICE);
  const [level, setLevel] = createSignal(0);
  let timer = 0;
  // Before it closes by itself the island's words leave with their own
  // animation (Voice.tsx `data-leaving`), like the quick alerts.
  const [leaving, setLeaving] = createSignal(false);
  const linger = (s: VoiceState) => {
    window.clearTimeout(timer);
    const ms = voiceLinger(s);
    if (ms !== null && IS_TAURI)
      timer = window.setTimeout(() => {
        setLeaving(true);
        timer = window.setTimeout(() => dismiss(), VOICE_LEAVE_MS);
      }, ms);
  };
  const set = (s: VoiceState) => {
    setLeaving(false);
    setState(s);
    linger(s);
  };
  /** Another page took the voice's place: it goes quietly, the island stays open. */
  const leave = () => {
    window.clearTimeout(timer);
    setLeaving(false);
    if (state().speaking) void voiceBridge.stopSpeaking();
    void voiceBridge.done();
    setState(IDLE_VOICE);
    setLevel(0);
  };
  const dismiss = () => {
    window.clearTimeout(timer);
    setLeaving(false);
    const was = state().phase;
    if (state().speaking) void voiceBridge.stopSpeaking();
    // Heard but not done yet: closing it means not doing it.
    if (was === "listening" || was === "thinking") void voiceBridge.cancel();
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
    if (e.kind === "show") {
      const out = hooks.show?.(e.target, e.detail) ?? { error: "system" };
      if (out === "left") leave();
      else if ("done" in out) set({ ...state(), phase: "done", what: out.done, detail: out.detail ?? null });
      else set({ ...state(), phase: "error", code: out.error, detail: out.detail ?? null });
    }
  });
  onCleanup(() => void off.then((f) => f()));

  const store: VoiceStore = {
    state,
    level,
    leaving,
    setAnswer(text, writing, failed = false) {
      const s = state();
      if (s.phase !== "answer" || (s.answer === text && s.writing === writing)) return;
      const done = s.writing && !writing;
      set({ ...s, answer: text, writing });
      // Written: read aloud (Rust reads only with "Responder en voz alta" on).
      if (done && !failed && text.trim() && IS_TAURI) void voiceBridge.speak(text);
    },
    setConfirm(view) {
      const s = state();
      const now = s.phase === "answer" && view?.status === "ask" ? view : null;
      if ((s.confirm?.id ?? null) === (now?.id ?? null) && s.confirm?.status === now?.status) return;
      if (s.phase !== "answer" && !s.confirm) return;
      set({ ...s, confirm: now });
    },
    answerConfirm(answer) {
      const c = state().confirm;
      if (!c) return;
      set({ ...state(), confirm: null });
      hooks.answer?.(c.id, answer);
    },
    choose(app) {
      const s = state();
      if (s.phase !== "choose") return;
      void (hooks.launch?.(app) ?? Promise.resolve(false)).then((ok) => {
        // Closed meanwhile (or another phrase heard): nothing left to say here.
        if (state().phase !== "choose") return;
        set(ok ? { ...state(), phase: "done", what: "open", detail: app.name, choices: [] } : { ...state(), phase: "error", code: "system", detail: null, choices: [] });
      });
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
    open: { ...IDLE_VOICE, phase: "done", heard: "Ábreme Spotify", what: "open", detail: "Spotify" },
    choose: {
      ...IDLE_VOICE,
      phase: "choose",
      heard: "Abre Office",
      choices: [
        { name: "Word", id: "word" },
        { name: "Excel", id: "excel" },
        { name: "PowerPoint", id: "powerpoint" },
      ],
    },
    confirm: {
      ...IDLE_VOICE,
      phase: "answer",
      heard: "Ábreme la web del tiempo",
      writing: true,
      confirm: { id: "c1", kind: "openLink", status: "ask", label: "https://www.aemet.es", detail: "https://www.aemet.es", at: 0 },
    },
    notUnderstood: { ...IDLE_VOICE, phase: "error", heard: "Ponme algo bonito", code: "notUnderstood" },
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
