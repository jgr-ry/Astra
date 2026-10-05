// The conversation shown in the drop. Rust holds the real one (and the key);
// this keeps what is on screen and follows the streamed reply.

import { createSignal, type Accessor } from "solid-js";
import { chatBridge, IS_TAURI, on, type AiProviderId, type ChatContext, type ChatEvent } from "../shared/bridge";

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
}

export interface ChatStore {
  messages: Accessor<ChatMessage[]>;
  busy: Accessor<boolean>;
  keyPresent: Accessor<boolean | null>;
  /** A file to send with the next (first) question. */
  attachment: Accessor<string | null>;
  attach(path: string | null): void;
  /** What is typed in the field and not sent yet (kept across view changes). */
  draft: Accessor<string>;
  setDraft(text: string): void;
  /** The chat was opened from the keyboard: its field should take it. */
  focusRequested: Accessor<boolean>;
  requestFocus(): void;
  focusHandled(): void;
  /**
   * Sends a question. The attached file goes with the first one only when
   * `withAttachment` (the chat's own field, where it is shown); a question
   * from the palette never carries a file the user did not see there.
   */
  send(text: string, withAttachment?: boolean): Promise<void>;
  cancel(): void;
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

export function createChatStore(): ChatStore {
  const [messages, setMessages] = createSignal<ChatMessage[]>([]);
  const [busy, setBusy] = createSignal(false);
  const [keyPresent, setKeyPresent] = createSignal<boolean | null>(null);
  const [attachment, setAttachment] = createSignal<string | null>(null);
  const [draft, setDraft] = createSignal("");
  const [focusRequested, setFocusRequested] = createSignal(false);
  let turn = 0;

  const refreshKey = () => {
    if (!IS_TAURI) return void setKeyPresent(true);
    void chatBridge.keyPresent().then((k) => setKeyPresent(k ?? false));
  };
  refreshKey();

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
    }
  });

  return {
    messages,
    busy,
    keyPresent,
    attachment,
    attach: setAttachment,
    draft,
    setDraft,
    focusRequested,
    requestFocus: () => setFocusRequested(true),
    focusHandled: () => setFocusRequested(false),
    async send(text, withAttachment = true) {
      const q = text.trim();
      if (!q || busy()) return;
      const file = withAttachment && messages().length === 0 ? attachment() : null;
      const context: ChatContext | null = file ? { kind: "file", path: file } : null;
      setMessages((ms) => [
        ...ms,
        { id: ids++, role: "user", text: q, status: "done" },
        { id: ids++, role: "assistant", text: "", status: "streaming" },
      ]);
      setBusy(true);
      if (!IS_TAURI) return demoReply(q, (t) => updateLast((m) => ({ ...m, text: m.text + t })), () => {
        updateLast((m) => ({ ...m, status: "done" }));
        setBusy(false);
      });
      // The turn is set before asking, so even an error that comes back
      // before the reply to this call is recognised as ours.
      turn = nextTurn();
      const r = await chatBridge.send(q, context, turn);
      if (!r.ok) {
        if (r.error === "no-key") setKeyPresent(false);
        updateLast((m) => ({ ...m, status: "error", error: r.error }));
        setBusy(false);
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
      setAttachment(null);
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
