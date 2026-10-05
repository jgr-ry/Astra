import { beforeEach, describe, expect, it, vi } from "vitest";

// The store against a stand-in for Rust: what it sends, and the events it hears.
const h = vi.hoisted(() => ({
  sent: [] as { text: string; context: unknown; turn: number }[],
  listener: null as ((e: unknown) => void) | null,
}));
vi.mock("../shared/bridge", () => ({
  IS_TAURI: true,
  on: async (_name: string, handler: (e: unknown) => void) => {
    h.listener = handler;
    return () => {};
  },
  chatBridge: {
    keyPresent: async () => true,
    send: async (text: string, context: unknown, turn: number) => {
      h.sent.push({ text, context, turn });
      return { ok: true, value: turn };
    },
    cancel: async () => {},
    reset: async () => {},
  },
}));

import { createChatStore } from "./chat";

const emit = (e: unknown) => h.listener?.(e);

describe("chat store", () => {
  beforeEach(() => {
    h.sent.length = 0;
  });

  it("a file goes with the first question only, and only from the chat's own field", async () => {
    const chat = createChatStore();
    chat.attach("C:/docs/contract.pdf");
    // From the palette: the file was not shown there, so it is not sent.
    await chat.send("what is new?", false);
    expect(h.sent[0].context).toBeNull();
    chat.reset();
    chat.attach("C:/docs/contract.pdf");
    await chat.send("summarise it");
    expect(h.sent[1].context).toEqual({ kind: "file", path: "C:/docs/contract.pdf" });
    emit({ kind: "done", turn: h.sent[1].turn });
    await chat.send("and the dates?");
    expect(h.sent[2].context).toBeNull();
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

  it("reset clears the conversation, the file and the draft", async () => {
    const chat = createChatStore();
    chat.setDraft("half a question");
    chat.attach("x.txt");
    await chat.send("q");
    chat.reset();
    expect(chat.messages()).toEqual([]);
    expect(chat.attachment()).toBeNull();
    expect(chat.draft()).toBe("");
    expect(chat.busy()).toBe(false);
  });
});
