import { describe, expect, it } from "vitest";
import { createKeyboard } from "./keyboard";

describe("keyboard owner", () => {
  it("a view that leaves after another took the keyboard does not take it back", () => {
    const calls: boolean[] = [];
    const kb = createKeyboard((on) => calls.push(on));
    const chat = kb.owner("chat");
    const palette = kb.owner("palette");
    chat.claim();
    palette.claim(); // the palette opens over the chat
    chat.release(); // the chat's clean-up runs 170 ms later
    expect(palette.held()).toBe(true);
    expect(calls).toEqual([true, true]);
    palette.release();
    expect(calls).toEqual([true, true, false]);
    expect(palette.held()).toBe(false);
  });

  it("giving back twice, or without having it, does nothing", () => {
    const calls: boolean[] = [];
    const kb = createKeyboard((on) => calls.push(on));
    const card = kb.owner("card");
    card.release();
    card.claim();
    card.release();
    card.release();
    expect(calls).toEqual([true, false]);
  });
});
