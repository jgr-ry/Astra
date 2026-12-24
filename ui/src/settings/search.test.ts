import { describe, expect, it } from "vitest";
import en from "../../../locales/en-US.json";
import es from "../../../locales/es-ES.json";
import ca from "../../../locales/ca-ES.json";
import { withCurrent } from "./options";
import { fold, marks, pageMatches, settingMatches } from "./search";
import { FEATURES, HOME_SWITCHES, CATEGORIES, categoryOf, homeSwitches, pagePick, PAGES } from "./meta";
import { ROWS } from "./rows";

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

describe("Settings search: single settings", () => {
  const entry = (page: string, key: string, label: string, words = "") => ({ page, key, label, words });
  const all = [
    entry("sounds", "notifications.sounds", "Sonidos", "Un tono suave cuando algo te necesita"),
    entry("sounds", "notifications.volume", "Volumen"),
    entry("drop", "drop.quickSound", "Volumen y micrófono", "Al cambiar o silenciar el volumen"),
    entry("drop", "drop.quickReplaceOsd", "Usar el aviso de volumen de ASTRA", "teclas de volumen"),
    entry("notifications", "general.dnd", "No molestar", "Nada se abre solo"),
    entry("ai", "ai.keep", "Borrar el chat tras", "la conversación se borra"),
  ];

  it("puts a label that starts with the query first, then words in labels, then hints", () => {
    expect(settingMatches(all, "volumen").map((e) => e.key)).toEqual(["notifications.volume", "drop.quickSound", "drop.quickReplaceOsd"]);
    expect(settingMatches(all, "conversacion").map((e) => e.key)).toEqual(["ai.keep"]);
  });

  it("ignores case and accents, and wants every word", () => {
    expect(settingMatches(all, "MICROFONO volumen").map((e) => e.key)).toEqual(["drop.quickSound"]);
    expect(settingMatches(all, "molestar nada").map((e) => e.key)).toEqual(["general.dnd"]);
    expect(settingMatches(all, "volumen pizza")).toEqual([]);
    expect(settingMatches(all, "   ")).toEqual([]);
  });

  it("shows a label once per page, and no more than asked", () => {
    const twice = [...all, entry("sounds", "x", "Volumen")];
    expect(settingMatches(twice, "volumen").filter((e) => e.label === "Volumen")).toHaveLength(1);
    expect(settingMatches(all, "o", 2)).toHaveLength(2);
  });

  it("marks what the query found, keeping the text as written", () => {
    expect(marks("Volumen y micrófono", "microfono")).toEqual([
      { text: "Volumen y ", hit: false },
      { text: "micrófono", hit: true },
    ]);
    expect(marks("No molestar", "mol no")).toEqual([
      { text: "No", hit: true },
      { text: " ", hit: false },
      { text: "mol", hit: true },
      { text: "estar", hit: false },
    ]);
    expect(marks("Tema", "")).toEqual([{ text: "Tema", hit: false }]);
  });

  // Every indexed setting is findable by its own name, in every language.
  it.each([
    ["es-ES", es],
    ["en-US", en],
    ["ca-ES", ca],
  ])("finds every indexed row by its label in %s", (_, cat) => {
    const words = (key: string) => key.split(".").reduce<unknown>((d, k) => (d as Record<string, unknown>)?.[k], (cat as { settings: unknown }).settings) as string;
    const entries = Object.entries(ROWS).flatMap(([page, keys]) => keys.map((key) => entry(page, key, words(key))));
    for (const e of entries) expect(settingMatches(entries, e.label, 100), e.key).toContainEqual(e);
  });
});

describe("Settings pages", () => {
  it("opens Home with no page, a moved page at its new home, an unknown one at Home", () => {
    expect(pagePick(null)).toBe("home");
    expect(pagePick("")).toBe("home");
    expect(pagePick("general")).toBe("general");
    expect(pagePick("about")).toBe("about");
    expect(pagePick("motion")).toBe("accessibility");
    expect(pagePick("plugins")).toBe("features");
    expect(pagePick("nonsense")).toBe("home");
  });

  it("puts every page in exactly one category, Home first, each named", () => {
    expect(CATEGORIES[0].id).toBe("home");
    const placed = CATEGORIES.flatMap((c) => [...c.pages]);
    expect([...placed].sort()).toEqual([...PAGES, "about"].sort());
    expect(categoryOf("sounds").id).toBe("alerts");
    for (const cat of [es, en, ca]) {
      const names = (cat as { settings: { cat: Record<string, string> } }).settings.cat;
      for (const c of CATEGORIES) expect(names[c.id], c.id).toBeTruthy();
    }
    // Few enough to be seen without scrolling.
    expect(CATEGORIES.length).toBeLessThanOrEqual(12);
  });

  it("indexes each setting on one page only (docs/adr/0011)", () => {
    const seen = new Map<string, string>();
    for (const [page, keys] of Object.entries(ROWS)) {
      for (const key of keys) {
        expect(seen.get(key), `${key} on ${page} and ${seen.get(key)}`).toBeUndefined();
        seen.set(key, page);
      }
    }
    expect(Object.keys(ROWS).sort()).toEqual([...PAGES, "about"].sort());
    expect(ROWS.home).toEqual([]);
  });
});

describe("Home's quick switches", () => {
  it("are settings with a home page of their own", () => {
    for (const s of HOME_SWITCHES) {
      expect(PAGES, s.id).toContain(s.page);
      expect(s.page, s.id).not.toBe("home");
      if (s.domain === "features") expect(FEATURES, s.id).toContain(s.key);
    }
    expect(new Set(HOME_SWITCHES.map((s) => s.id)).size).toBe(HOME_SWITCHES.length);
  });

  it("show only what this system can do", () => {
    const ids = (p: Parameters<typeof homeSwitches>[0]) => homeSwitches(p).map((s) => s.id);
    expect(ids(undefined)).toEqual(HOME_SWITCHES.map((s) => s.id));
    const linux = ids({ os: "linux", drop: false, notifications: false, hotkeys: false, clipboard: false, fullscreen: false, terminal: false });
    expect(linux).not.toContain("notifications");
    expect(linux).not.toContain("clipboard");
    expect(linux).not.toContain("gameMode");
    expect(linux).toContain("dnd");
    expect(linux).toContain("media");
  });

  it.each([
    ["es-ES", es],
    ["en-US", en],
    ["ca-ES", ca],
  ])("have words in %s", (_, cat) => {
    const home = (cat as { settings: { home: { switch: Record<string, string> } } }).settings.home;
    for (const s of HOME_SWITCHES) expect(home.switch[s.id], s.id).toBeTruthy();
  });
});
