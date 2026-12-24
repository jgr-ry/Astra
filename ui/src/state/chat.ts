// The conversation shown in the drop. Rust holds the real one (and the key),
// keeps it between sessions and forgets it when the user ends it or leaves it
// unused; this shows it and follows the streamed reply, the actions the AI
// asks for (ADR 0014) and the files waiting in the field.

import { createSignal, type Accessor } from "solid-js";
import {
  chatBridge,
  IS_TAURI,
  on,
  type ActionView,
  type AiProviderId,
  type Attached,
  type ChatEvent,
  type ChatLine,
  type Chip,
} from "../shared/bridge";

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
  /** The same files as shown (kind, small picture). */
  attached?: Chip[];
  /** A question about text selected in another app: the start of that text. */
  quote?: string;
  /** An answer about a selection that can be pasted back over it (its id). */
  pasteBack?: number;
  /** What the AI did on the computer while answering. */
  actions?: ActionView[];
  /** The model answering cannot use actions. */
  noActions?: boolean;
}

/** Most files one question carries (crates/astra-core/src/ai.rs, MAX_FILES). */
export const MAX_FILES = 5;

/** Failures that are about the files: the question stays in the field to fix them. */
const FILE_ERRORS = new Set(["too-large", "too-many", "unsupported", "unreadable", "not-dropped"]);

export interface ChatHooks {
  /** Every event of the conversation (sounds, opening the drop for a card). */
  onEvent?: (e: ChatEvent) => void;
  /** Files reached the field (dropped, picked). */
  onFiles?: () => void;
}

export interface ChatStore {
  messages: Accessor<ChatMessage[]>;
  busy: Accessor<boolean>;
  /** An answer arrived (or failed) a moment ago: the user is probably reading it. */
  recent: Accessor<boolean>;
  /** The user is in the field (the drop holds the keyboard for the chat). */
  typing: Accessor<boolean>;
  setTyping(on: boolean): void;
  keyPresent: Accessor<boolean | null>;
  /** Files waiting to go with the next question from the chat's field. */
  attachments: Accessor<Attached[]>;
  /** Adds a file (a dropped path, or one picked or captured); at most MAX_FILES. */
  attach(file: Attached | string): void;
  /** Adds dropped files, described by Rust first (kind, size, picture). */
  attachDropped(paths: string[]): Promise<void>;
  /** Takes a file out of the field (a capture is deleted). */
  detach(path: string): void;
  /** Files being dragged over the drop, as far as they are known. */
  dragging: Accessor<Attached[]>;
  setDragging(paths: string[] | null): void;
  /** The Open dialog is up, or the screen is being captured: the panel stays. */
  picking: Accessor<boolean>;
  pickFiles(): Promise<void>;
  /** A picture of the screen; `hide` when the page must hide itself for it. */
  capture(hide: boolean): Promise<void>;
  /** Why the last question could not go (a file problem), for the field… */
  fieldError: Accessor<string | null>;
  /** …and the file it is about. */
  fieldFile: Accessor<string | null>;
  /** What is typed in the field and not sent yet (kept across view changes). */
  draft: Accessor<string>;
  setDraft(text: string): void;
  /** The last question is being edited in the field. */
  editing: Accessor<boolean>;
  startEdit(): void;
  stopEdit(): void;
  /** The chat was opened from the keyboard: its field should take it. */
  focusRequested: Accessor<boolean>;
  requestFocus(): void;
  focusHandled(): void;
  /**
   * Sends a question. The attached files go with it only when
   * `withAttachments` (the chat's own field, where they are shown); a question
   * from the palette never carries a file the user did not see there.
   * `spoken`: said to «Oye ASTRA» — it never waits behind an answer still
   * coming (that one stops, as Rust stops it), and its harmless actions run
   * without a card.
   */
  send(text: string, withAttachments?: boolean, spoken?: boolean): Promise<void>;
  /**
   * About text selected in another app (its id, from the palette): what to do
   * with it ("Summarise this text.") or the user's question; `quote` is its
   * start, shown above the question; `pasteBack`: the answer can be pasted
   * back over it. A question still being answered stops.
   */
  askSelection(id: number, instruction: string, quote: string, pasteBack: boolean): Promise<void>;
  /** The last question again (of `provider` first, when given). */
  retry(provider?: AiProviderId): Promise<void>;
  /** The user's answer on an action's card. */
  answer(id: string, answer: "once" | "always" | "no"): Promise<void>;
  /** A file a search found, added to the field. */
  attachFound(path: string): Promise<void>;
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

/** An action's card, new or changed; a new one sits where the text has got to. */
export function withAction(m: ChatMessage, view: ActionView): ChatMessage {
  const list = m.actions ?? [];
  const i = list.findIndex((a) => a.id === view.id);
  const next = i === -1 ? [...list, { ...view, at: m.text.length }] : list.map((a, k) => (k === i ? { ...view, at: a.at } : a));
  return { ...m, actions: next };
}

/** How long after an answer the panel still counts as being read (ms). */
const RECENT_MS = 90_000;

export function createChatStore(hooks: ChatHooks = {}): ChatStore {
  const [messages, setMessages] = createSignal<ChatMessage[]>([]);
  const [busy, setBusy] = createSignal(false);
  const [recent, setRecent] = createSignal(false);
  const [typing, setTyping] = createSignal(false);
  let recentTimer: ReturnType<typeof setTimeout> | undefined;
  /** An answer just came: for a while the panel stays for it to be read. */
  const answered = () => {
    setRecent(true);
    clearTimeout(recentTimer);
    recentTimer = setTimeout(() => setRecent(false), RECENT_MS);
  };
  const [keyPresent, setKeyPresent] = createSignal<boolean | null>(null);
  const [attachments, setAttachments] = createSignal<Attached[]>([]);
  const [picking, setPicking] = createSignal(false);
  const [fieldError, setFieldErrorCode] = createSignal<string | null>(null);
  const [fieldFile, setFieldFile] = createSignal<string | null>(null);
  const [draft, setDraft] = createSignal("");
  const [editing, setEditing] = createSignal(false);
  const [focusRequested, setFocusRequested] = createSignal(false);
  const [dragging, setDraggingFiles] = createSignal<Attached[]>([]);
  let turn = 0;

  const setFieldError = (code: string | null, file: string | null = null) => {
    setFieldErrorCode(code);
    setFieldFile(code ? file : null);
  };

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
        answered();
        break;
      case "error":
        updateLast((m) => ({ ...m, status: "error", error: e.message }));
        setBusy(false);
        answered();
        break;
      case "action":
        updateLast((m) => withAction(m, e.action));
        break;
      case "noActions":
        updateLast((m) => ({ ...m, noActions: true }));
        break;
      case "cleared":
        // Left unused for the time chosen in Settings: what is typed or
        // attached and not sent yet stays.
        setMessages([]);
        setBusy(false);
        setEditing(false);
        clearTimeout(recentTimer);
        setRecent(false);
        turn = 0;
        break;
    }
    hooks.onEvent?.(e);
  });

  // What Rust found out about the files being dragged (kind, size, picture).
  const unlistenDrag = on<Attached[]>("astra://drag-files", (files) => {
    if (dragging().length > 0) setDraggingFiles(files);
  });

  const attach = (file: Attached | string) => {
    const f: Attached = typeof file === "string" ? { path: file, name: fileName(file) } : file;
    const list = attachments();
    if (list.some((a) => a.path === f.path)) return;
    if (list.length >= MAX_FILES) {
      setFieldError("too-many");
      if (f.preview && f.kind === "screen") void chatBridge.discard(f.path);
      return;
    }
    setFieldError(null);
    setAttachments([...list, f]);
  };

  /** Files with a problem leave the field, and the field says why. */
  const keepGood = (files: Attached[]) => {
    for (const f of files) {
      if (f.problem) {
        setAttachments((l) => l.filter((a) => a.path !== f.path));
        setFieldError(f.problem, f.name);
      } else {
        setAttachments((l) => l.map((a) => (a.path === f.path ? { ...a, ...f } : a)));
      }
    }
  };

  const restartLast = () =>
    setMessages((ms) => {
      const last = ms[ms.length - 1];
      return last?.role === "assistant"
        ? [...ms.slice(0, -1), { id: ids++, role: "assistant", text: "", status: "streaming", pasteBack: last.pasteBack }]
        : ms;
    });

  /** The answer still coming is let go here: what it still sends belongs to no one. */
  const settleLast = () => {
    turn = nextTurn();
    // Stopped before a word (or an action) came: no empty bubble with a
    // copy and retry toolbar is left behind; the question stays, to ask again.
    setMessages((ms) => {
      const last = ms[ms.length - 1];
      if (!last || last.role !== "assistant") return ms;
      const empty = !last.text && !(last.actions?.length ?? 0);
      return empty ? ms.slice(0, -1) : [...ms.slice(0, -1), { ...last, status: "done" }];
    });
    setBusy(false);
  };
  const cancel = () => {
    void chatBridge.cancel(turn);
    settleLast();
    // What came before the stop is there to be read.
    answered();
  };

  return {
    messages,
    busy,
    recent,
    typing,
    setTyping,
    keyPresent,
    attachments,
    attach,
    async attachDropped(paths) {
      for (const p of paths) attach(p);
      hooks.onFiles?.();
      if (!IS_TAURI) return;
      const described = await chatBridge.describe(paths);
      if (described) keepGood(described);
    },
    detach(path) {
      const f = attachments().find((a) => a.path === path);
      setAttachments((list) => list.filter((a) => a.path !== path));
      setFieldError(null);
      if (f?.kind === "screen" || (f?.preview && !f.kind)) void chatBridge.discard(path);
    },
    dragging,
    setDragging(paths) {
      setDraggingFiles(paths ? paths.map((p) => ({ path: p, name: fileName(p) })) : []);
    },
    picking,
    async pickFiles() {
      if (picking() || !IS_TAURI) return;
      setPicking(true);
      try {
        const r = await chatBridge.pickFiles();
        if (r.ok) {
          const good = r.value.filter((f) => !f.problem);
          good.forEach(attach);
          const bad = r.value.find((f) => f.problem);
          if (bad) setFieldError(bad.problem!, bad.name);
          if (good.length) hooks.onFiles?.();
        }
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
        if (r.ok) attach({ kind: "screen", ...r.value });
        else setFieldError("capture");
      } finally {
        if (root) root.style.visibility = "";
        setPicking(false);
      }
    },
    fieldError,
    fieldFile,
    draft,
    setDraft,
    editing,
    startEdit() {
      const last = [...messages()].reverse().find((m) => m.role === "user");
      if (!last || busy()) return;
      setDraft(last.text);
      setEditing(true);
      setFocusRequested(true);
    },
    stopEdit() {
      if (editing()) setDraft("");
      setEditing(false);
    },
    focusRequested,
    requestFocus: () => setFocusRequested(true),
    focusHandled: () => setFocusRequested(false),
    async send(text, withAttachments = true, spoken = false) {
      const q = text.trim();
      if (!q) return;
      // Said aloud: the answer still coming (or a card still waiting) stops,
      // rather than the question being lost while the island says «Preguntando…».
      if (spoken && busy() && !editing()) settleLast();
      if (busy()) return;
      if (editing() && withAttachments) {
        setEditing(false);
        setMessages((ms) => {
          // The question may be the last line: its answer was stopped before
          // a word came, and left no bubble.
          const at = ms.map((m) => m.role).lastIndexOf("user");
          if (at === -1) return ms;
          return [
            ...ms.slice(0, at),
            { ...ms[at], text: q },
            { id: ids++, role: "assistant", text: "", status: "streaming", pasteBack: ms[at + 1]?.pasteBack },
          ];
        });
        setBusy(true);
        const mine = (turn = nextTurn());
        const r = await chatBridge.edit(q, turn);
        // Stopped while the question was being prepared: stop what started.
        if (turn !== mine) {
          if (r.ok) void chatBridge.cancel(mine);
          return;
        }
        if (!r.ok) {
          setBusy(false);
          updateLast((m) => ({ ...m, status: "error", error: r.error }));
        }
        return;
      }
      const files = withAttachments ? attachments() : [];
      setFieldError(null);
      const attached: Chip[] = files.map((f) => ({ name: f.name, kind: f.kind ?? "other", preview: f.preview }));
      setMessages((ms) => [
        ...ms,
        {
          id: ids++,
          role: "user",
          text: q,
          status: "done",
          files: files.length ? files.map((f) => f.name) : undefined,
          attached: attached.length ? attached : undefined,
        },
        { id: ids++, role: "assistant", text: "", status: "streaming" },
      ]);
      if (withAttachments) setAttachments([]);
      setBusy(true);
      if (!IS_TAURI)
        return demoReply(q, (t) => updateLast((m) => ({ ...m, text: m.text + t })), () => {
          updateLast((m) => ({ ...m, status: "done" }));
          setBusy(false);
        });
      // The turn is set before asking, so even an error that comes back
      // before the reply to this call is recognised as ours.
      const mine = (turn = nextTurn());
      const r = await chatBridge.send(q, files.map((f) => f.path), turn, spoken);
      // Stopped while the files were being read (the answer had not started
      // yet, so there was nothing to stop): stop it now that it has. What
      // went wrong with it is no news either: the lines on screen may be the
      // next question's.
      if (turn !== mine) {
        if (r.ok) void chatBridge.cancel(mine);
        return;
      }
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
    async askSelection(id, instruction, quote, pasteBack) {
      const q = instruction.trim();
      if (!q) return;
      // Rust stops an answer still coming when this question arrives (as for
      // any new one); here it is only settled. A cancel would send back an
      // echo that lands on the new answer.
      if (busy()) settleLast();
      if (editing()) {
        setEditing(false);
        setDraft("");
      }
      setMessages((ms) => [
        ...ms,
        { id: ids++, role: "user", text: q, status: "done", quote },
        { id: ids++, role: "assistant", text: "", status: "streaming", pasteBack: pasteBack ? id : undefined },
      ]);
      setBusy(true);
      if (!IS_TAURI)
        return demoReply(q, (t) => updateLast((m) => ({ ...m, text: m.text + t })), () => {
          updateLast((m) => ({ ...m, status: "done" }));
          setBusy(false);
        });
      const mine = (turn = nextTurn());
      const r = await chatBridge.askSelection(id, q, turn);
      if (turn !== mine) {
        if (r.ok) void chatBridge.cancel(mine);
        return;
      }
      if (!r.ok) {
        setBusy(false);
        if (r.error === "no-key") setKeyPresent(false);
        updateLast((m) => ({ ...m, status: "error", error: r.error }));
      }
    },
    async retry(provider) {
      if (busy() || !IS_TAURI) return;
      restartLast();
      setBusy(true);
      const mine = (turn = nextTurn());
      const r = await chatBridge.retry(turn, provider ?? null);
      if (turn !== mine) {
        if (r.ok) void chatBridge.cancel(mine);
        return;
      }
      if (!r.ok) {
        setBusy(false);
        updateLast((m) => ({ ...m, status: "error", error: r.error }));
      }
    },
    async answer(id, answer) {
      // The card shows the answer at once; Rust confirms with its own event.
      const set = (status: ActionView["status"], error?: string) =>
        updateLast((m) => ({
          ...m,
          actions: (m.actions ?? []).map((a) => (a.id === id ? { ...a, status, error } : a)),
        }));
      set(answer === "no" ? "denied" : "running");
      const r = await chatBridge.answerAction(id, answer);
      // Rust no longer has the question (the reply was stopped or cleared
      // meanwhile): no event will come, so the card does not spin for ever.
      if (!r.ok) set("failed", r.error === "gone" ? "stopped" : r.error);
    },
    async attachFound(path) {
      const r = await chatBridge.attachFound(path);
      if (r.ok) {
        if (r.value.problem) setFieldError(r.value.problem, r.value.name);
        else attach(r.value);
      } else setFieldError(r.error);
    },
    cancel,
    reset() {
      void chatBridge.reset();
      setMessages([]);
      setAttachments([]);
      setFieldError(null);
      setDraft("");
      setEditing(false);
      setBusy(false);
      turn = 0;
    },
    refreshKey,
    dispose: () => {
      void unlisten.then((f) => f());
      void unlistenDrag.then((f) => f());
    },
  };
}

/** Browser preview: a reply typed out word by word. */
function demoReply(q: string, push: (t: string) => void, done: () => void): void {
  // A page that shows the chat (the README's pictures) may set its own answer.
  const own = (globalThis as { astraDemoReply?: string }).astraDemoReply;
  const words = (
    own ??
    `Claro. Sobre **"${q}"**: esto es una respuesta de prueba escrita poco a poco, como llegará la de verdad, para ver el panel crecer con el texto.\n\n- Con *formato*\n- Y \`código\``
  ).split(" ");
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
