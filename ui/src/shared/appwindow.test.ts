import { describe, expect, it } from "vitest";
import { isBrowserKey, keepsMenu } from "./appwindow";

const key = (k: string, mods: Partial<{ ctrlKey: boolean; metaKey: boolean; altKey: boolean }> = {}) => ({
  key: k,
  ctrlKey: false,
  metaKey: false,
  altKey: false,
  ...mods,
});

describe("an app window, not a web page", () => {
  it("swallows the browser's shortcuts and nothing else", () => {
    for (const k of ["p", "s", "f", "r", "u", "P"]) expect(isBrowserKey(key(k, { ctrlKey: true })), k).toBe(true);
    expect(isBrowserKey(key("F5"))).toBe(true);
    expect(isBrowserKey(key("ArrowLeft", { altKey: true }))).toBe(true);
    // Copy, paste, select all and plain typing stay.
    for (const k of ["c", "v", "x", "a", "z"]) expect(isBrowserKey(key(k, { ctrlKey: true })), k).toBe(false);
    expect(isBrowserKey(key("p"))).toBe(false);
    expect(isBrowserKey(key("Enter"))).toBe(false);
  });

  it("keeps the menu only in text fields and on selected text", () => {
    expect(keepsMenu(null, "")).toBe(false);
    expect(keepsMenu(null, "some answer")).toBe(true);
    expect(keepsMenu(null, "   ")).toBe(false);
    const field = { closest: (sel: string) => (sel.includes("textarea") ? {} : null) };
    expect(keepsMenu(field as unknown as EventTarget, "")).toBe(true);
    const plain = { closest: () => null };
    expect(keepsMenu(plain as unknown as EventTarget, "")).toBe(false);
  });
});
