import { describe, expect, it } from "vitest";
import type { FeaturesConfig, SoundOutput } from "../shared/bridge";
import { Catalog } from "../shared/i18n";
import { buildActions } from "./actions";
import { rank } from "./palette";

const ALL: FeaturesConfig = {
  media: true,
  lyrics: true,
  agents: true,
  chat: true,
  integrations: true,
  clipboard: true,
  palette: true,
  system: true,
  automations: true,
  notifications: true,
  screenshots: true,
  downloads: true,
  phone: false,
  dictation: true,
  inUse: true,
  selection: true,
  away: true,
  steam: true,
  airpods: true,
  shortcuts: false,
  printer: true,
  screenTime: false,
  smartHome: false,
  morning: true,
  record: true,
  wakeWord: false,
  screenLook: true,
  remote: false,
  presentation: true,
  output: true,
  watching: false,
};
const c = new Catalog("en-US");
const ids = (over: Partial<Parameters<typeof buildActions>[1]> = {}) =>
  buildActions(c, {
    features: ALL,
    hasMedia: true,
    playing: false,
    media: () => {},
    dnd: false,
    setDnd: () => {},
    newChat: () => {},
    agentSession: "s",
    openTerminal: () => {},
    openEditor: () => {},
    quit: () => {},
    close: () => {},
    ...over,
  }).map((a) => a.id);

describe("the iPhone's notes and reminders in the palette", () => {
  const rem = (title: string, list: string | null = null) => ({ title, due: null, allDay: false, list, done: false });
  const build = (over: Partial<Parameters<typeof buildActions>[1]>) =>
    buildActions(c, { features: ALL, hasMedia: false, playing: false, media: () => {}, dnd: false, setDnd: () => {}, newChat: () => {}, agentSession: null, quit: () => {}, close: () => {}, ...over });

  it("offers «Send the note to the iPhone» only when it can, beside the note", () => {
    expect(build({}).map((a) => a.id)).not.toContain("note-iphone");
    const list = build({ note: () => {}, noteToIphone: () => {} }).map((a) => a.id);
    expect(list.indexOf("note-iphone")).toBe(list.indexOf("note") + 1);
    // «nota» (Spanish) finds it too.
    const found = rank("nota iphone", build({ note: () => {}, noteToIphone: () => {} }), (a) => `${a.label} ${a.keywords ?? ""}`);
    expect(found[0]?.id).toBe("note-iphone");
  });

  it("lists the reminders last, found by title, list or «recordatorio», opening Today", () => {
    let shown = 0;
    const acts = build({ iphoneReminders: { list: [rem("Comprar pan", "Casa"), rem("Llamar a Ana")], when: (r) => (r.title === "Comprar pan" ? "Today" : ""), show: () => shown++ } });
    const tail = acts.slice(-2);
    expect(tail.map((a) => a.label)).toEqual(["Comprar pan · Today", "Llamar a Ana"]);
    const find = (q: string) => rank(q, acts, (a) => `${a.label} ${a.keywords ?? ""}`).map((a) => a.label);
    expect(find("pan")[0]).toBe("Comprar pan · Today");
    expect(find("casa")).toContain("Comprar pan · Today");
    expect(find("recordatorio").length).toBeGreaterThanOrEqual(2);
    tail[1].run();
    expect(shown).toBe(1);
  });
});

describe("palette actions", () => {
  it("«Buscar mi iPhone» shows with its switch on and «Abrir Buscar» beside it", () => {
    const find = { findPhone: () => {}, openFind: () => {} };
    expect(ids(find)).not.toContain("find-phone");
    const on = buildActions(c, {
      features: { ...ALL, remote: true },
      hasMedia: false,
      playing: false,
      media: () => {},
      dnd: false,
      setDnd: () => {},
      newChat: () => {},
      agentSession: null,
      quit: () => {},
      close: () => {},
      ...find,
    });
    expect(on.map((a) => a.id)).toEqual(expect.arrayContaining(["find-phone", "open-find"]));
    expect(on.find((a) => a.id === "find-phone")?.label).toBe("Find my iPhone");
    // Found by its words in every language.
    expect(on.find((a) => a.id === "find-phone")?.keywords).toContain("cercar");
    const off = buildActions(c, { features: { ...ALL, remote: true }, hasMedia: false, playing: false, media: () => {}, dnd: false, setDnd: () => {}, newChat: () => {}, agentSession: null, quit: () => {}, close: () => {}, openFind: () => {} });
    expect(off.map((a) => a.id)).not.toContain("open-find");
  });

  it("each action shows only when it can do something", () => {
    expect(ids()).toEqual(["media-toggle", "media-next", "media-prev", "agent-terminal", "agent-editor", "dnd", "new-chat", "settings", "integrations", "clip-clear", "quit"]);
    // Nothing playing: no media controls.
    expect(ids({ hasMedia: false })).not.toContain("media-toggle");
    // No session, or no way to bring its terminal / editor forward.
    expect(ids({ agentSession: null })).not.toContain("agent-terminal");
    expect(ids({ openTerminal: undefined })).not.toContain("agent-terminal");
    expect(ids({ openEditor: undefined })).not.toContain("agent-editor");
    // Features switched off take their actions with them.
    const off = ids({ features: { ...ALL, chat: false, media: false, agents: false, integrations: false, clipboard: false } });
    expect(off).toEqual(["dnd", "settings", "quit"]);
  });

  it("finds an action by its words in any of ASTRA's languages", () => {
    // Windows in English, the person types in Spanish or Catalan.
    const list = buildActions(c, {
      features: ALL,
      hasMedia: false,
      playing: false,
      media: () => {},
      dnd: false,
      setDnd: () => {},
      newChat: () => {},
      agentSession: null,
      quit: () => {},
      close: () => {},
    });
    const top = (q: string) => rank(q, list, (a) => `${a.label} ${a.keywords ?? ""}`)[0]?.id;
    expect(top("settings")).toBe("settings");
    expect(top("ajustes")).toBe("settings");
    expect(top("configuració")).toBe("settings");
  });

  it("the labels follow the state, and running one closes the palette", () => {
    let closed = 0;
    let dnd: boolean | null = null;
    const list = buildActions(c, {
      features: ALL,
      hasMedia: true,
      playing: true,
      media: () => {},
      dnd: true,
      setDnd: (on) => (dnd = on),
      newChat: () => {},
      agentSession: null,
      quit: () => {},
      close: () => closed++,
    });
    const toggle = list.find((a) => a.id === "media-toggle")!;
    expect(toggle.label).toBe(c.t("palette.actions.pause"));
    const quiet = list.find((a) => a.id === "dnd")!;
    expect(quiet.label).toBe(c.t("palette.actions.dndOff"));
    quiet.run();
    expect(dnd).toBe(false);
    expect(closed).toBe(1);
  });

  it("typing the word for Settings finds Settings first, in each language", () => {
    for (const [tag, word] of [["es-ES", "ajustes"], ["en-US", "settings"]] as const) {
      const cat = new Catalog(tag);
      const list = buildActions(cat, {
        features: ALL,
        hasMedia: false,
        playing: false,
        media: () => {},
        dnd: false,
        setDnd: () => {},
        newChat: () => {},
        agentSession: null,
        quit: () => {},
        close: () => {},
      });
      const found = rank(word, list, (a) => `${a.label} ${a.keywords ?? ""}`);
      expect(found[0]?.id, tag).toBe("settings");
    }
  });
});

describe("timer actions", () => {
  const timer = (state: "idle" | "running" | "paused") => ({
    state,
    start: () => {},
    pause: () => {},
    resume: () => {},
    stop: () => {},
    show: () => {},
  });
  it("offer what the timer can do now", () => {
    expect(ids({ timer: timer("idle") })).toEqual(expect.arrayContaining(["timer-5", "timer-10", "timer-25"]));
    expect(ids({ timer: timer("idle") })).not.toContain("timer-stop");
    expect(ids({ timer: timer("running") })).toEqual(expect.arrayContaining(["timer-pause", "timer-stop"]));
    expect(ids({ timer: timer("running") })).not.toContain("timer-5");
    expect(ids({ timer: timer("paused") })).toEqual(expect.arrayContaining(["timer-resume", "timer-stop"]));
  });
});

describe("sound output actions", () => {
  const outs: SoundOutput[] = [
    { id: "a", name: "Altavoces (Realtek(R) Audio)", kind: "speakers", current: true },
    { id: "b", name: "AirPods Pro", kind: "headphones", current: false },
    { id: "c", name: "LG ULTRAGEAR (NVIDIA High Definition Audio)", kind: "display", current: false },
  ];
  const build = (over: Partial<Parameters<typeof buildActions>[1]>, catalog = c) =>
    buildActions(catalog, {
      features: ALL,
      hasMedia: false,
      playing: false,
      media: () => {},
      dnd: false,
      setDnd: () => {},
      newChat: () => {},
      agentSession: null,
      quit: () => {},
      close: () => {},
      ...over,
    });

  it("one per output but the one in use, and choosing one closes the palette", () => {
    const chosen: string[] = [];
    let closed = 0;
    const list = build({ outputs: { list: outs, choose: (id) => chosen.push(id) }, close: () => closed++ });
    const mine = list.filter((a) => a.id.startsWith("output:"));
    expect(mine.map((a) => a.label)).toEqual(["Sound through AirPods Pro", "Sound through LG ULTRAGEAR (NVIDIA High Definition Audio)"]);
    mine[0].run();
    expect(chosen).toEqual(["b"]);
    expect(closed).toBe(1);
    // Found by its name and by the words, in any language.
    const top = (q: string) => rank(q, list, (a) => `${a.label} ${a.keywords ?? ""}`)[0]?.id;
    expect(top("airpods")).toBe("output:b");
    expect(top("auriculares")).toMatch(/^output:/);
    expect(new Catalog("es-ES").t("palette.actions.output", { name: "AirPods Pro" })).toBe("Sonido por AirPods Pro");
    expect(new Catalog("ca-ES").t("palette.actions.output", { name: "AirPods Pro" })).toBe("So per AirPods Pro");
  });

  it("nothing with the feature off, or nothing to switch to", () => {
    const has = (over: Partial<Parameters<typeof buildActions>[1]>) => build(over).some((a) => a.id.startsWith("output:"));
    expect(has({ features: { ...ALL, output: false }, outputs: { list: outs, choose: () => {} } })).toBe(false);
    expect(has({ outputs: { list: outs.slice(0, 1), choose: () => {} } })).toBe(false);
    expect(has({ outputs: { list: [], choose: () => {} } })).toBe(false);
    expect(has({})).toBe(false);
  });

  it("the AirPods' listening modes but the one on, only when they can be set", () => {
    const set: string[] = [];
    const status = { supported: true, on: true, device: "AirPods Pro", mode: "anc" as const, modes: ["off", "anc", "transparency", "adaptive"] as ("off" | "anc" | "transparency" | "adaptive")[] };
    const list = build({ noise: { status, set: (m) => set.push(m) } });
    const mine = list.filter((a) => a.id.startsWith("noise:"));
    expect(mine.map((a) => a.id)).toEqual(["noise:off", "noise:transparency", "noise:adaptive"]);
    expect(mine.map((a) => a.label)).toContain("Transparency mode");
    mine[1].run();
    expect(set).toEqual(["transparency"]);
    const top = (q: string) => rank(q, list, (a) => `${a.label} ${a.keywords ?? ""}`)[0]?.id;
    expect(top("transparency mode")).toBe("noise:transparency");
    expect(top("transparencia")).toMatch(/^noise:/);
    const none = (over: Partial<Parameters<typeof buildActions>[1]>) => build(over).some((a) => a.id.startsWith("noise:"));
    expect(none({ noise: { status: { ...status, device: null }, set: () => {} } })).toBe(false);
    expect(none({ noise: { status: { ...status, supported: false }, set: () => {} } })).toBe(false);
    expect(none({})).toBe(false);
    expect(new Catalog("es-ES").t("palette.actions.noise.anc")).toBe("Cancelación de ruido");
  });
});
