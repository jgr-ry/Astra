import { describe, expect, it } from "vitest";
import en from "../../../locales/en-US.json";
import es from "../../../locales/es-ES.json";
import ca from "../../../locales/ca-ES.json";
import { withCurrent } from "./options";
import { fold, pageMatches } from "./search";

describe("Settings search", () => {
  it("ignores case and accents", () => {
    expect(fold("Música")).toBe("musica");
    expect(pageMatches("Música spotify", "MUSICA")).toBe(true);
  });

  it("finds every word of the query in any order", () => {
    // Avisos y silencio says "juego modo"; people type "modo juego".
    expect(pageMatches("pantalla completa juego modo banners", "modo juego")).toBe(true);
    expect(pageMatches("pantalla completa juego modo banners", "modo  juego ")).toBe(true);
    expect(pageMatches("pantalla completa juego", "modo juego")).toBe(false);
  });

  type Words = { settings: Record<string, { title?: string; keywords?: string }> };
  const page = (cat: Words, id: string) => `${cat.settings[id].title} ${cat.settings[id].keywords ?? ""}`;

  // Words people search for that live on a page whose title does not say them.
  it.each([
    [es, "dictation", "dictado"],
    [es, "drop", "cosas a la vez"],
    [es, "drop", "notch"],
    [es, "panel", "cerrar sola"],
    [es, "sounds", "volumen"],
    [es, "dictation", "micro"],
    [es, "drop", "isla"],
    [es, "about", "licencia"],
    [es, "about", "versión"],
    [en, "dictation", "microphone"],
    [en, "drop", "things at once"],
    [en, "drop", "island"],
    [en, "about", "licence"],
    [ca, "dictation", "micro"],
    [ca, "drop", "coses alhora"],
    [ca, "drop", "illa"],
    [ca, "about", "llicència"],
  ])("finds %#: %s by %s", (cat, id, query) => {
    expect(pageMatches(page(cat as unknown as Words, id), query)).toBe(true);
  });
});

describe("withCurrent", () => {
  it("adds a value set outside Settings so the select shows it", () => {
    expect(withCurrent(["Ctrl+Alt+Space", "Ctrl+Alt+K"], "Win+Shift+K")).toEqual(["Ctrl+Alt+Space", "Ctrl+Alt+K", "Win+Shift+K"]);
    expect(withCurrent([0, 5, 10, 15, 30], 20)).toEqual([0, 5, 10, 15, 20, 30]);
  });

  it("leaves the list alone otherwise", () => {
    expect(withCurrent([0, 5, 10], 5)).toEqual([0, 5, 10]);
    expect(withCurrent(["a", "b"], null)).toEqual(["a", "b"]);
  });
});
