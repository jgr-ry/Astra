import { beforeEach, describe, expect, it, vi } from "vitest";

// The store against a stand-in for Rust: what it sends, and the events it hears.
const h = vi.hoisted(() => ({
  sent: [] as { text: string; files: string[]; turn: number }[],
  discarded: [] as string[],
  listener: null as ((e: unknown) => void) | null,
  history: { lines: [] as unknown[], turn: null as number | null },
  sendError: null as string | null,
  capture: { ok: true, value: { path: "/state/captures/screenshot 2026-10-05 10.00.00.png", name: "screenshot 2026-10-05 10.00.00.png", preview: "data:image/png;base64,AA" } } as
    | { ok: true; value: { path: string; name: string; preview?: string } }
    | { ok: false; error: string },
}));
vi.mock("../shared/bridge", () => ({
  IS_TAURI: true,
  on: async (_name: string, handler: (e: unknown) => void) => {
    h.listener = handler;
    return () => {};
  },
  chatBridge: {
    keyPresent: async () => true,
    history: async () => h.history,
    send: async (text: string, files: string[], turn: number) => {
      h.sent.push({ text, files, turn });
      return h.sendError ? { ok: false, error: h.sendError } : { ok: true, value: turn };
    },
    cancel: async () => {},
    reset: async () => {},
    pickFiles: async () => ({ ok: true, value: [{ path: "C:/a.txt", name: "a.txt" }] }),
    capture: async () => h.capture,
    discard: async (path: string) => void h.discarded.push(path),
  },
}));

import { createChatStore, MAX_FILES } from "./chat";

const emit = (e: unknown) => h.listener?.(e);
const tick = () => new Promise((r) => setTimeout(r, 0));

describe("chat store", () => {
  beforeEach(() => {
    h.sent.length = 0;
    h.discarded.length = 0;
    h.history = { lines: [], turn: null };
    h.sendError = null;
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
});
