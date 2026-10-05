// The conversation shown in the drop. Rust holds the real one (and the key),
// keeps it between sessions and forgets it when the user ends it or leaves it
// unused; this shows it and follows the streamed reply.

import { createSignal, type Accessor } from "solid-js";
import { chatBridge, IS_TAURI, on, type AiProviderId, type Attached, type ChatEvent, type ChatLine } from "../shared/bridge";

export interface ChatMessage {
  id: number;
  role: "user" | "assistant";
  text: string;
  /** For the assistant: still being written, searching the web, failed. */
  status: "streaming" | "searching" | "done" | "error";
  error?: string;
  /** Who answered (the assistant's messages). */
  provider?: AiProviderId;
  model?: string;
  /** AIs that could not answer first, and why ("billing"…). */
  switched?: { from: AiProviderId; reason: string }[];
  /** The reply was cut short by the model's length limit. */
  cut?: boolean;
  /** The names of the files sent with a question. */
  files?: string[];
}

/** Most files one question carries (crates/astra-core/src/ai.rs, MAX_FILES). */
export const MAX_FILES = 5;

/** Failures that are about the files: the question stays in the field to fix them. */
const FILE_ERRORS = new Set(["too-large", "too-many", "unsupported", "unreadable", "not-dropped"]);

export interface ChatStore {
  messages: Accessor<ChatMessage[]>;
  busy: Accessor<boolean>;
  keyPresent: Accessor<boolean | null>;
  /** Files waiting to go with the next question from the chat's field. */
  attachments: Accessor<Attached[]>;
  /** Adds a file (a dropped path, or one picked or captured); at most MAX_FILES. */
  attach(file: Attached | string): void;
  /** Takes a file out of the field (a capture is deleted). */
  detach(path: string): void;
  /** The Open dialog is up, or the screen is being captured: the panel stays. */
  picking: Accessor<boolean>;
  pickFiles(): Promise<void>;
  /** A picture of the screen; `hide` when the page must hide itself for it. */
  capture(hide: boolean): Promise<void>;
  /** Why the last question could not go (a file problem), for the field. */
  fieldError: Accessor<string | null>;
  /** What is typed in the field and not sent yet (kept across view changes). */
  draft: Accessor<string>;
  setDraft(text: string): void;
  /** The chat was opened from the keyboard: its field should take it. */
  focusRequested: Accessor<boolean>;
  requestFocus(): void;
  focusHandled(): void;
  /**
   * Sends a question. The attached files go with it only when
   * `withAttachments` (the chat's own field, where they are shown); a question
   * from the palette never carries a file the user did not see there.
   */
  send(text: string, withAttachments?: boolean): Promise<void>;
  cancel(): void;
  /** Ends the conversation (here and in Rust, on disk too). */
  reset(): void;
  refreshKey(): void;
  dispose(): void;
}

let ids = 1;
let lastTurn = 0;
/** A turn number no earlier question has used (Rust keys the reply by it). */
function nextTurn(): number {
  lastTurn = Math.max(Date.now(), lastTurn + 1);
  return lastTurn;
}

function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function fromLine(l: ChatLine): ChatMessage {
  return { id: ids++, ...l };
}

const frames = (n: number) =>
  new Promise<void>((resolve) => {
    const step = (left: number) => (left <= 0 ? resolve() : requestAnimationFrame(() => step(left - 1)));
    step(n);
  });

export function createChatStore(): ChatStore {
  const [messages, setMessages] = createSignal<ChatMessage[]>([]);
  const [busy, setBusy] = createSignal(false);
  const [keyPresent, setKeyPresent] = createSignal<boolean | null>(null);
  const [attachments, setAttachments] = createSignal<Attached[]>([]);
  const [picking, setPicking] = createSignal(false);
  const [fieldError, setFieldError] = createSignal<string | null>(null);
  const [draft, setDraft] = createSignal("");
  const [focusRequested, setFocusRequested] = createSignal(false);
  let turn = 0;

  const refreshKey = () => {
    if (!IS_TAURI) return void setKeyPresent(true);
    void chatBridge.keyPresent().then((k) => setKeyPresent(k ?? false));
  };
  refreshKey();

  // The conversation kept from before (the drop reloaded, or ASTRA restarted).
  if (IS_TAURI) {
    void chatBridge.history().then((h) => {
      if (!h || messages().length > 0) return;
      setMessages(h.lines.map(fromLine));
      if (h.turn !== null) {
        turn = h.turn;
        lastTurn = Math.max(lastTurn, h.turn);
        setBusy(true);
      }
    });
  }

  const updateLast = (f: (m: ChatMessage) => ChatMessage) =>
    setMessages((ms) => {
      const last = ms[ms.length - 1];
      return last && last.role === "assistant" ? [...ms.slice(0, -1), f(last)] : ms;
    });

  const unlisten = on<ChatEvent>("astra://chat", (e) => {
    if (e.turn !== turn && e.turn !== 0) return;
    switch (e.kind) {
      case "provider":
        updateLast((m) => ({ ...m, provider: e.provider, model: e.model }));
        break;
      case "switched":
        updateLast((m) => ({ ...m, switched: [...(m.switched ?? []), { from: e.from, reason: e.reason }] }));
        break;
      case "delta":
        updateLast((m) => ({ ...m, text: m.text + e.text, status: "streaming" }));
        break;
      case "searching":
        updateLast((m) => ({ ...m, status: "searching" }));
        break;
      case "done":
        updateLast((m) => ({ ...m, status: "done", cut: !!e.cut }));
        setBusy(false);
        break;
      case "error":
        updateLast((m) => ({ ...m, status: "error", error: e.message }));
        setBusy(false);
        break;
      case "cleared":
        // Left unused for the time chosen in Settings: what is typed or
        // attached and not sent yet stays.
        setMessages([]);
        setBusy(false);
        turn = 0;
        break;
    }
  });

  const attach = (file: Attached | string) => {
    const f: Attached = typeof file === "string" ? { path: file, name: fileName(file) } : file;
    const list = attachments();
    if (list.some((a) => a.path === f.path)) return;
    if (list.length >= MAX_FILES) {
      setFieldError("too-many");
      if (f.preview) void chatBridge.discard(f.path);
      return;
    }
    setFieldError(null);
    setAttachments([...list, f]);
  };

  return {
    messages,
    busy,
    keyPresent,
    attachments,
    attach,
    detach(path) {
      const f = attachments().find((a) => a.path === path);
      setAttachments((list) => list.filter((a) => a.path !== path));
      setFieldError(null);
      if (f?.preview) void chatBridge.discard(path);
    },
    picking,
    async pickFiles() {
      if (picking() || !IS_TAURI) return;
      setPicking(true);
      try {
        const r = await chatBridge.pickFiles();
        if (r.ok) r.value.forEach(attach);
      } finally {
        setPicking(false);
      }
    },
    async capture(hide) {
      if (picking() || !IS_TAURI) return;
      setPicking(true);
      const root = hide ? document.documentElement : null;
      try {
        if (root) {
          // Out of the picture: hidden, and the screen redrawn without it.
          root.style.visibility = "hidden";
          await frames(3);
        }
        const r = await chatBridge.capture();
        if (r.ok) attach(r.value);
        else setFieldError("capture");
      } finally {
        if (root) root.style.visibility = "";
        setPicking(false);
      }
    },
    fieldError,
    draft,
    setDraft,
    focusRequested,
    requestFocus: () => setFocusRequested(true),
    focusHandled: () => setFocusRequested(false),
    async send(text, withAttachments = true) {
      const q = text.trim();
      if (!q || busy()) return;
      const files = withAttachments ? attachments() : [];
      setFieldError(null);
      setMessages((ms) => [
        ...ms,
        { id: ids++, role: "user", text: q, status: "done", files: files.length ? files.map((f) => f.name) : undefined },
        { id: ids++, role: "assistant", text: "", status: "streaming" },
      ]);
      if (withAttachments) setAttachments([]);
      setBusy(true);
      if (!IS_TAURI) return demoReply(q, (t) => updateLast((m) => ({ ...m, text: m.text + t })), () => {
        updateLast((m) => ({ ...m, status: "done" }));
        setBusy(false);
      });
      // The turn is set before asking, so even an error that comes back
      // before the reply to this call is recognised as ours.
      turn = nextTurn();
      const r = await chatBridge.send(q, files.map((f) => f.path), turn);
      if (!r.ok) {
        setBusy(false);
        if (FILE_ERRORS.has(r.error)) {
          // Nothing was sent: the question and its files go back to the field.
          setMessages((ms) => ms.slice(0, -2));
          if (!draft().trim()) setDraft(q);
          setAttachments(files);
          setFieldError(r.error);
          return;
        }
        if (r.error === "no-key") setKeyPresent(false);
        updateLast((m) => ({ ...m, status: "error", error: r.error }));
      }
    },
    cancel() {
      void chatBridge.cancel();
      updateLast((m) => ({ ...m, status: "done" }));
      setBusy(false);
    },
    reset() {
      void chatBridge.reset();
      setMessages([]);
      setAttachments([]);
      setFieldError(null);
      setDraft("");
      setBusy(false);
      turn = 0;
    },
    refreshKey,
    dispose: () => void unlisten.then((f) => f()),
  };
}

/** Browser preview: a reply typed out word by word. */
function demoReply(q: string, push: (t: string) => void, done: () => void): void {
  const words = `Claro. Sobre "${q}": esto es una respuesta de prueba escrita poco a poco, como llegará la de verdad desde Claude, para ver el panel crecer con el texto.`.split(" ");
  let i = 0;
  const timer = window.setInterval(() => {
    if (i >= words.length) {
      window.clearInterval(timer);
      done();
      return;
    }
    push((i ? " " : "") + words[i++]);
  }, 60);
}
