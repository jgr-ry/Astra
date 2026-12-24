import { beforeEach, describe, expect, it, vi } from "vitest";

// The store against a stand-in for Rust: what it sends, and the events it hears.
const h = vi.hoisted(() => ({
  sent: [] as { text: string; files: string[]; turn: number }[],
  discarded: [] as string[],
  listeners: {} as Record<string, (e: unknown) => void>,
  retried: [] as { turn: number; provider: string | null }[],
  edited: [] as { text: string; turn: number }[],
  answered: [] as { id: string; answer: string }[],
  history: { lines: [] as unknown[], turn: null as number | null },
  sendError: null as string | null,
  /** While set, a question waits for it before Rust answers the call. */
  sendGate: null as Promise<void> | null,
  cancelled: [] as (number | undefined)[],
  answerError: null as string | null,
  capture: { ok: true, value: { path: "/state/captures/screenshot 2026-10-05 10.00.00.png", name: "screenshot 2026-10-05 10.00.00.png", preview: "data:image/png;base64,AA" } } as
    | { ok: true; value: { path: string; name: string; preview?: string } }
    | { ok: false; error: string },
}));
vi.mock("../shared/bridge", () => ({
  IS_TAURI: true,
  on: async (name: string, handler: (e: unknown) => void) => {
    h.listeners[name] = handler;
    return () => {};
  },
  chatBridge: {
    keyPresent: async () => true,
    history: async () => h.history,
    send: async (text: string, files: string[], turn: number) => {
      h.sent.push({ text, files, turn });
      const error = h.sendError;
      if (h.sendGate) await h.sendGate;
      return error ? { ok: false, error } : { ok: true, value: turn };
    },
    cancel: async (turn?: number) => void h.cancelled.push(turn),
    reset: async () => {},
    pickFiles: async () => ({ ok: true, value: [{ path: "C:/a.txt", name: "a.txt" }] }),
    capture: async () => h.capture,
    discard: async (path: string) => void h.discarded.push(path),
    retry: async (turn: number, provider: string | null) => {
      h.retried.push({ turn, provider });
      return { ok: true, value: turn };
    },
    edit: async (text: string, turn: number) => {
      h.edited.push({ text, turn });
      return { ok: true, value: turn };
    },
    describe: async (paths: string[]) =>
      paths.map((p) =>
        p.endsWith(".zip")
          ? { path: p, name: p.split("/").pop(), kind: "other", size: 9, problem: "unsupported" }
          : { path: p, name: p.split("/").pop(), kind: "image", size: 2048, preview: "data:image/png;base64,AA" },
      ),
    answerAction: async (id: string, answer: string) => {
      h.answered.push({ id, answer });
      return h.answerError ? { ok: false, error: h.answerError } : { ok: true, value: undefined };
    },
  },
}));

import { createChatStore, MAX_FILES } from "./chat";

const emit = (e: unknown) => h.listeners["astra://chat"]?.(e);
const tick = () => new Promise((r) => setTimeout(r, 0));

describe("chat store", () => {
  beforeEach(() => {
    h.sent.length = 0;
    h.discarded.length = 0;
    h.retried.length = 0;
    h.edited.length = 0;
    h.answered.length = 0;
    h.history = { lines: [], turn: null };
    h.sendError = null;
    h.sendGate = null;
    h.cancelled.length = 0;
    h.answerError = null;
  });

  it("files go with the next question from the chat's own field, never from the palette", async () => {
    const chat = createChatStore();
    chat.attach("C:/docs/contract.pdf");
    // From the palette: the files were not shown there, so they are not sent (and they wait).
    await chat.send("what is new?", false);
    expect(h.sent[0].files).toEqual([]);
    expect(chat.attachments().length).toBe(1);
    emit({ kind: "done", turn: h.sent[0].turn });
    await chat.send("summarise it");
    expect(h.sent[1].files).toEqual(["C:/docs/contract.pdf"]);
    expect(chat.messages()[2].files).toEqual(["contract.pdf"]);
    expect(chat.attachments()).toEqual([]);
    emit({ kind: "done", turn: h.sent[1].turn });
    // Any later turn may carry files too.
    chat.attach("C:/docs/annex.png");
    await chat.send("and this one?");
    expect(h.sent[2].files).toEqual(["C:/docs/annex.png"]);
  });

  it("at most MAX_FILES files, no duplicates; a capture taken out is deleted", async () => {
    const chat = createChatStore();
    for (let i = 0; i < MAX_FILES + 1; i++) chat.attach(`C:/f${i}.txt`);
    chat.attach("C:/f0.txt");
    expect(chat.attachments().length).toBe(MAX_FILES);
    expect(chat.fieldError()).toBe("too-many");
    chat.detach("C:/f0.txt");
    expect(chat.fieldError()).toBeNull();
    await chat.capture(false);
    const shot = chat.attachments().at(-1)!;
    expect(shot.preview).toBeTruthy();
    chat.detach(shot.path);
    expect(h.discarded).toEqual([shot.path]);
    // An ordinary file taken out is not touched.
    chat.detach("C:/f1.txt");
    expect(h.discarded.length).toBe(1);
  });

  it("a file problem puts the question and its files back in the field", async () => {
    const chat = createChatStore();
    chat.attach("C:/big.pdf");
    h.sendError = "too-large";
    await chat.send("read it");
    expect(chat.messages()).toEqual([]);
    expect(chat.draft()).toBe("read it");
    expect(chat.attachments().map((a) => a.path)).toEqual(["C:/big.pdf"]);
    expect(chat.fieldError()).toBe("too-large");
    expect(chat.busy()).toBe(false);
  });

  it("while an answer comes, another question is not sent (and not lost by the store)", async () => {
    const chat = createChatStore();
    await chat.send("first");
    expect(chat.busy()).toBe(true);
    await chat.send("second");
    expect(h.sent.map((s) => s.text)).toEqual(["first"]);
    expect(chat.messages().map((m) => m.role)).toEqual(["user", "assistant"]);
  });

  it("only its own turn's events count; turn 0 (a cancel from Rust) always does", async () => {
    const chat = createChatStore();
    await chat.send("hi");
    const turn = h.sent[0].turn;
    emit({ kind: "delta", turn: turn + 1, text: "stale" });
    emit({ kind: "delta", turn, text: "Hello" });
    expect(chat.messages()[1].text).toBe("Hello");
    emit({ kind: "done", turn: 0, cut: true });
    expect(chat.busy()).toBe(false);
    expect(chat.messages()[1].cut).toBe(true);
  });

  it("the conversation kept by Rust comes back, still answering if it was", async () => {
    h.history = {
      lines: [
        { role: "user", text: "hola", status: "done", files: ["nota.md"] },
        { role: "assistant", text: "Ho", status: "streaming", provider: "anthropic" },
      ],
      turn: 42,
    };
    const chat = createChatStore();
    await tick();
    expect(chat.messages().map((m) => m.text)).toEqual(["hola", "Ho"]);
    expect(chat.busy()).toBe(true);
    emit({ kind: "delta", turn: 42, text: "la" });
    emit({ kind: "done", turn: 42 });
    expect(chat.messages()[1].text).toBe("Hola");
    expect(chat.busy()).toBe(false);
  });

  it("forgotten after its time without use: what is typed and attached stays", async () => {
    const chat = createChatStore();
    await chat.send("q");
    emit({ kind: "done", turn: h.sent[0].turn });
    chat.setDraft("next");
    chat.attach("C:/x.txt");
    emit({ kind: "cleared", turn: 0 });
    expect(chat.messages()).toEqual([]);
    expect(chat.draft()).toBe("next");
    expect(chat.attachments().length).toBe(1);
  });

  it("ending the conversation clears it, the files and the draft", async () => {
    const chat = createChatStore();
    chat.setDraft("half a question");
    chat.attach("x.txt");
    await chat.send("q");
    chat.attach("y.txt");
    chat.reset();
    expect(chat.messages()).toEqual([]);
    expect(chat.attachments()).toEqual([]);
    expect(chat.draft()).toBe("");
    expect(chat.busy()).toBe(false);
  });

  it("an action's card sits where the answer had got to, and the user's answer shows at once", async () => {
    const events: string[] = [];
    const chat = createChatStore({ onEvent: (e) => events.push((e as { kind: string }).kind) });
    await chat.send("abre spotify");
    const turn = h.sent[0].turn;
    emit({ kind: "delta", turn, text: "Voy." });
    const card = { id: "t1", kind: "openApp", status: "ask", label: "Spotify", at: 0 };
    emit({ kind: "action", turn, action: card });
    expect(chat.messages()[1].actions).toEqual([{ ...card, at: 4 }]);
    chat.answer("t1", "always");
    expect(h.answered).toEqual([{ id: "t1", answer: "always" }]);
    expect(chat.messages()[1].actions![0].status).toBe("running");
    emit({ kind: "action", turn, action: { ...card, status: "done" } });
    emit({ kind: "delta", turn, text: " Listo." });
    // Still where it was when it appeared.
    expect(chat.messages()[1].actions![0]).toMatchObject({ status: "done", at: 4 });
    emit({ kind: "noActions", turn });
    expect(chat.messages()[1].noActions).toBe(true);
    expect(events).toEqual(["delta", "action", "action", "delta", "noActions"]);
  });

  it("an answer Rust no longer has settles the card instead of spinning for ever", async () => {
    const chat = createChatStore({ onEvent: () => {} });
    await chat.send("abre spotify");
    const turn = h.sent[0].turn;
    const card = { id: "t1", kind: "openApp", status: "ask", label: "Spotify", at: 0 };
    emit({ kind: "action", turn, action: card });
    h.answerError = "gone";
    await chat.answer("t1", "once");
    expect(chat.messages()[1].actions![0]).toMatchObject({ status: "failed", error: "stopped" });
  });

  it("stopping before a word came leaves no empty bubble; after one, the answer stays", async () => {
    const chat = createChatStore({ onEvent: () => {} });
    await chat.send("hola");
    expect(chat.messages()).toHaveLength(2);
    chat.cancel();
    expect(chat.messages()).toHaveLength(1);
    expect(chat.busy()).toBe(false);
    await chat.send("otra");
    emit({ kind: "delta", turn: h.sent[1].turn, text: "Sí" });
    chat.cancel();
    expect(chat.messages()[chat.messages().length - 1]).toMatchObject({ role: "assistant", text: "Sí", status: "done" });
  });

  it("a question stopped before a word came can be edited, and its answer shows", async () => {
    const chat = createChatStore();
    await chat.send("hola");
    chat.cancel();
    expect(h.cancelled).toEqual([h.sent[0].turn]);
    chat.startEdit();
    await chat.send("hola, Ana");
    expect(chat.messages().map((m) => [m.role, m.text])).toEqual([["user", "hola, Ana"], ["assistant", ""]]);
    emit({ kind: "delta", turn: h.edited[0].turn, text: "¡Hola!" });
    emit({ kind: "done", turn: h.edited[0].turn });
    expect(chat.messages()[1]).toMatchObject({ text: "¡Hola!", status: "done" });
  });

  it("a stopped question that fails late neither erases nor stops the next one", async () => {
    const chat = createChatStore();
    let open = () => {};
    h.sendGate = new Promise<void>((r) => (open = r));
    h.sendError = "unreadable";
    const first = chat.send("primera");
    chat.cancel();
    h.sendGate = null;
    h.sendError = null;
    await chat.send("segunda");
    const second = h.sent[1].turn;
    open();
    await first;
    expect(chat.messages().map((m) => m.text)).toEqual(["primera", "segunda", ""]);
    expect(chat.busy()).toBe(true);
    expect(h.cancelled).not.toContain(second);
    // The stop's own echo belongs to the first question.
    emit({ kind: "done", turn: h.sent[0].turn });
    expect(chat.busy()).toBe(true);
    emit({ kind: "delta", turn: second, text: "Sí" });
    expect(chat.messages()[2].text).toBe("Sí");
  });

  it("the last answer can be asked again, of another AI too, and the last question edited", async () => {
    const chat = createChatStore();
    await chat.send("hola");
    emit({ kind: "delta", turn: h.sent[0].turn, text: "Hola" });
    emit({ kind: "done", turn: h.sent[0].turn });
    await chat.retry("gemini");
    expect(h.retried[0].provider).toBe("gemini");
    expect(chat.messages()[1]).toMatchObject({ text: "", status: "streaming" });
    emit({ kind: "delta", turn: h.retried[0].turn, text: "¡Hola!" });
    emit({ kind: "done", turn: h.retried[0].turn });
    expect(chat.messages()[1].text).toBe("¡Hola!");
    chat.startEdit();
    expect(chat.editing()).toBe(true);
    expect(chat.draft()).toBe("hola");
    await chat.send("hola, ¿qué tal?");
    expect(h.edited[0].text).toBe("hola, ¿qué tal?");
    expect(h.sent.length).toBe(1);
    expect(chat.messages().map((m) => m.text)).toEqual(["hola, ¿qué tal?", ""]);
    expect(chat.editing()).toBe(false);
  });

  it("dropped files are described; one that cannot go leaves the field and says why", async () => {
    let landed = 0;
    const chat = createChatStore({ onFiles: () => landed++ });
    await chat.attachDropped(["C:/fotos/playa.png", "C:/x/archive.zip"]);
    expect(landed).toBe(1);
    expect(chat.attachments()).toEqual([
      { path: "C:/fotos/playa.png", name: "playa.png", kind: "image", size: 2048, preview: "data:image/png;base64,AA" },
    ]);
    expect(chat.fieldError()).toBe("unsupported");
    expect(chat.fieldFile()).toBe("archive.zip");
    // What is being dragged: names at once, details when Rust has them.
    chat.setDragging(["C:/a/b.pdf"]);
    expect(chat.dragging()).toEqual([{ path: "C:/a/b.pdf", name: "b.pdf" }]);
    h.listeners["astra://drag-files"]?.([{ path: "C:/a/b.pdf", name: "b.pdf", kind: "pdf", size: 10 }]);
    expect(chat.dragging()[0].kind).toBe("pdf");
    chat.setDragging(null);
    expect(chat.dragging()).toEqual([]);
  });

  it("an answer counts as recent for a while (the panel stays to be read), not for as long as the conversation exists", async () => {
    vi.useFakeTimers();
    try {
      const chat = createChatStore();
      await chat.send("hola");
      expect(chat.recent()).toBe(false);
      emit({ kind: "done", turn: h.sent[0].turn });
      expect(chat.recent()).toBe(true);
      vi.advanceTimersByTime(89_000);
      expect(chat.recent()).toBe(true);
      vi.advanceTimersByTime(2_000);
      expect(chat.recent()).toBe(false);
      // The conversation is still there; only the moment has passed.
      expect(chat.messages().length).toBe(2);
      // Forgotten by Rust: not recent either.
      emit({ kind: "done", turn: h.sent[0].turn });
      emit({ kind: "cleared", turn: 0 });
      expect(chat.recent()).toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });
});
