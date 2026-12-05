import { describe, expect, it } from "vitest";
import type { RecentFile } from "../shared/bridge";
import { Catalog } from "../shared/i18n";
import { astraPages, FIND_CAPS, findRows, fitRows, looksLikeReminder, MAX_LISTED, paletteRows, rank, score, settingsFinds, type PaletteFinds, type PaletteRow } from "./palette";

describe("palette matching", () => {
  it("needs every word, ignoring case and accents", () => {
    expect(score("musica pausa", "Música · Pausar")).toBeGreaterThan(0);
    expect(score("ajustes xyz", "Abrir Ajustes · Inteligencia artificial")).toBe(0);
    expect(score("ajustes int", "Abrir Ajustes · Inteligencia artificial")).toBeGreaterThan(0);
    expect(score("zzz", "Abrir Ajustes")).toBe(0);
  });
  it("ranks word starts and prefixes first", () => {
    const items = ["Copiar enlace", "Nueva conversación", "No molestar"];
    expect(rank("co", items, (x) => x)).toEqual(["Copiar enlace", "Nueva conversación"]);
    expect(rank("", items, (x) => x)).toEqual(items);
  });
});

describe("a reminder typed in the palette", () => {
  it("is offered when the words say when, in any of the three languages", () => {
    for (const q of [
      "llamar a Ana a las 17:00",
      "sacar la pizza en 20 min",
      "mañana comprar pan",
      "recuérdame regar las plantas",
      "call mom at 5pm",
      "stretch in an hour",
      "remind me to stretch",
      "demà a les 9 dentista",
      "d'aquí a 10 minuts trucar al Pau",
      "el viernes a las 10 informe",
    ]) {
      expect(looksLikeReminder(q), q).toBe(true);
    }
  });

  it("is not offered for a plain question or a search", () => {
    for (const q of ["qué tiempo hace", "abrir ajustes", "música", "ne", "how do I cook rice", "temporizador"]) {
      expect(looksLikeReminder(q), q).toBe(false);
    }
  });
});

describe("the rows that fit", () => {
  const keep = (r: string) => r.startsWith("ask") || r.startsWith("remind");
  it("keeps what was typed as a question when actions and copies fill the list", () => {
    const rows = ["a1", "a2", "a3", "a4", "a5", "c1", "c2", "c3", "ask"];
    expect(fitRows(rows, keep, 7)).toEqual(["a1", "a2", "a3", "a4", "a5", "c1", "ask"]);
  });
  it("keeps a reminder and a question, in their order", () => {
    const rows = ["a1", "a2", "a3", "a4", "a5", "c1", "c2", "c3", "remind", "ask"];
    expect(fitRows(rows, keep, 7)).toEqual(["a1", "a2", "a3", "a4", "a5", "remind", "ask"]);
  });
  it("leaves a short list as it is", () => {
    expect(fitRows(["a1", "ask"], keep, 7)).toEqual(["a1", "ask"]);
  });
});

describe("the palette's rows", () => {
  const action = (label: string) => ({ id: label, label, icon: "", run: () => {} });
  const sel = [{ id: "summarize" as const, label: "Resumir", keywords: "", instruction: "", icon: "" }];
  it("offers to ask the AI only while the chat can answer", () => {
    const on = paletteRows({ query: "hola", actions: [], clips: [], selection: null, canAsk: true });
    expect(on.rows.map((r) => r.kind)).toEqual(["ask"]);
    const off = paletteRows({ query: "hola", actions: [], clips: [], selection: null, canAsk: false });
    expect(off.rows).toEqual([]);
  });
  it("leaves the selection's actions out without an AI", () => {
    const off = paletteRows({ query: "", actions: [action("Pausar")], clips: [], selection: sel, canAsk: false });
    expect(off.rows.map((r) => r.kind)).toEqual(["action"]);
    const on = paletteRows({ query: "", actions: [action("Pausar")], clips: [], selection: sel, canAsk: true });
    expect(on.rows.map((r) => r.kind)).toEqual(["sel", "action"]);
  });
  it("with a selection, an action named by what was typed comes before asking about it", () => {
    const rows = (q: string) => paletteRows({ query: q, actions: [action("Abrir la nota")], clips: [], selection: sel, canAsk: true }).rows.map((r) => r.kind);
    // "nota" names an action: Enter opens the note, asking about the text is next.
    expect(rows("nota")).toEqual(["action", "selAsk", "ask"]);
    // "resum" names what acts on the selection: that first.
    expect(rows("resum")).toEqual(["sel", "selAsk", "ask"]);
    // A question: asked about the selection.
    expect(rows("¿qué significa?")).toEqual(["selAsk", "ask"]);
  });

  it("keeps the question when actions, finds and copied texts match", () => {
    const actions = ["e1", "e2", "e3", "e4", "e5", "e6"].map(action);
    const clips = [1, 2, 3].map((id) => ({ id, text: `e clip ${id}`, copiedAtMs: 0 }));
    const r = paletteRows({ query: "e", actions, clips, selection: null, canAsk: true });
    expect(r.rows.map((x) => x.kind)).toEqual(["action", "action", "action", "action", "action", "clip", "clip", "clip", "ask"]);
    // Apps and files fill the list past what it holds: the question stays, last.
    const finds: PaletteFinds = {
      apps: ["e a1", "e a2", "e a3", "e a4", "e a5", "e a6"].map((name) => ({ name, id: name })),
      files: [1, 2, 3, 4, 5].map((n) => file(`e${n}.txt`)),
      settings: [],
    };
    const full = paletteRows({ query: "e", actions, clips, selection: null, canAsk: true, finds });
    expect(full.rows).toHaveLength(MAX_LISTED);
    expect(full.rows[full.rows.length - 1]).toEqual({ kind: "ask", text: "e" });
    expect(full.total).toBe(MAX_LISTED);
  });
});

describe("a sum typed in the palette", () => {
  it("comes first with its result, and stays when the list is full", () => {
    const { rows } = paletteRows({ query: "23*1,21", actions: [], clips: [], selection: null, canAsk: true, calc: { value: 27.83 } });
    expect(rows.map((r) => r.kind)).toEqual(["calc", "ask"]);
    expect(rows[0]).toEqual({ kind: "calc", text: "23*1,21", answer: { value: 27.83 } });
    // Not a sum: no row.
    expect(paletteRows({ query: "hola", actions: [], clips: [], selection: null, canAsk: true, calc: null }).rows.map((r) => r.kind)).toEqual(["ask"]);
  });
});

function file(name: string, source: RecentFile["source"] = "download"): RecentFile {
  return { path: `/home/u/Descargas/${name}`, name, size: 1, source, at: 0, image: false, program: false };
}

describe("what the palette finds on the PC", () => {
  const es = new Catalog("es-ES");
  const kinds = (rows: PaletteRow[]) => rows.map((r) => r.kind);
  const names = (rows: PaletteRow[]) =>
    rows.map((r) => (r.kind === "app" ? r.app.name : r.kind === "file" ? r.file.name : r.kind === "setting" ? `${r.setting.where}:${r.setting.id}` : r.kind));
  const finds = (o: Partial<PaletteFinds>): PaletteFinds => ({ apps: [], files: [], settings: [], ...o });

  it("shows nothing new until something is typed", () => {
    const f = finds({ apps: [{ name: "Google Chrome", id: "Chrome" }], files: [file("chrome.zip")], settings: settingsFinds(es, ["bluetooth"], ["sounds"]) });
    expect(findRows("", f)).toEqual([]);
    expect(findRows("   ", f)).toEqual([]);
    expect(paletteRows({ query: "", actions: [], clips: [], selection: null, canAsk: true, finds: f }).rows).toEqual([]);
  });

  it("caps each kind: five apps, four files, four Settings pages", () => {
    const f = finds({
      apps: Array.from({ length: 9 }, (_, i) => ({ name: `Foto ${i}`, id: `app${i}` })),
      files: Array.from({ length: 9 }, (_, i) => file(`foto-${i}.png`)),
      settings: Array.from({ length: 9 }, (_, i) => ({ where: "astra" as const, id: `p${i}`, label: `Foto ${i}`, keywords: "" })),
    });
    const rows = findRows("foto", f);
    expect(rows.filter((r) => r.kind === "app")).toHaveLength(FIND_CAPS.app);
    expect(rows.filter((r) => r.kind === "file")).toHaveLength(FIND_CAPS.file);
    expect(rows.filter((r) => r.kind === "setting")).toHaveLength(FIND_CAPS.setting);
    expect([FIND_CAPS.app, FIND_CAPS.file, FIND_CAPS.setting]).toEqual([5, 4, 4]);
    // Windows' and ASTRA's pages share their four.
    const both = findRows("so", finds({ settings: settingsFinds(es, ["sound", "notifications", "focus", "bluetooth", "wifi"], ["sounds", "notifications", "privacy"]) }));
    expect(both.length).toBeLessThanOrEqual(FIND_CAPS.setting);
  });

  it("puts the best match first, an app before a page or a file on a tie", () => {
    const f = finds({
      apps: [{ name: "Grabadora de sonido", id: "rec" }],
      files: [file("sonido.mp3")],
      settings: settingsFinds(es, ["sound"], ["sounds"]),
    });
    // "Sonido" and "Sonidos" start with what was typed; the app only has the word.
    expect(names(findRows("sonido", f))).toEqual(["windows:sound", "astra:sounds", "file", "app"].map((n) => (n === "file" ? "sonido.mp3" : n === "app" ? "Grabadora de sonido" : n)));
    const tie = finds({ apps: [{ name: "Notas", id: "n" }], files: [file("Notas.txt")], settings: [{ where: "astra", id: "x", label: "Notas", keywords: "" }] });
    expect(kinds(findRows("notas", tie))).toEqual(["app", "setting", "file"]);
  });

  it("comes after the sum, the selection and the actions named, before copied texts and the question", () => {
    const f = finds({ apps: [{ name: "Nota Pro", id: "np" }], files: [file("nota.txt")], settings: [] });
    const clips = [{ id: 1, text: "una nota copiada", copiedAtMs: 0 }];
    const act = { id: "note", label: "Abrir la nota", icon: "", run: () => {} };
    const rows = paletteRows({ query: "nota", actions: [act], clips, selection: null, canAsk: true, finds: f }).rows;
    expect(kinds(rows)).toEqual(["action", "app", "file", "clip", "ask"]);
    const sel = [{ id: "summarize" as const, label: "Resumir", keywords: "", instruction: "", icon: "" }];
    const withSel = paletteRows({ query: "nota", actions: [act], clips: [], selection: sel, canAsk: true, finds: f }).rows;
    expect(kinds(withSel)).toEqual(["action", "selAsk", "app", "file", "ask"]);
    const sum = paletteRows({ query: "2+2", actions: [], clips: [], selection: null, canAsk: true, calc: { value: 4 }, finds: finds({ files: [file("2+2.txt")] }) }).rows;
    expect(kinds(sum)).toEqual(["calc", "file", "ask"]);
  });

  it("is offered without an AI too", () => {
    const rows = paletteRows({ query: "chrome", actions: [], clips: [], selection: null, canAsk: false, finds: finds({ apps: [{ name: "Google Chrome", id: "Chrome" }] }) }).rows;
    expect(rows).toEqual([{ kind: "app", app: { name: "Google Chrome", id: "Chrome" } }]);
  });

  it("finds a Windows Settings page by its name or its words, in any language", () => {
    const f = finds({ settings: settingsFinds(es, ["bluetooth", "wifi", "colors", "update"], []) });
    expect(names(findRows("blue", f))).toEqual(["windows:bluetooth"]);
    expect(names(findRows("wifi", f))).toEqual(["windows:wifi"]);
    // Its English name and words, with the interface in Spanish.
    expect(names(findRows("dark mode", f))).toEqual(["windows:colors"]);
    expect(names(findRows("modo oscuro", f))).toEqual(["windows:colors"]);
    expect(names(findRows("actualizaciones", f))).toEqual(["windows:update"]);
    const row = findRows("bluetooth", f)[0];
    expect(row.kind === "setting" && row.setting.label).toBe("Bluetooth y dispositivos");
    // Off Windows Rust offers none: only ASTRA's pages.
    expect(settingsFinds(es, [], ["sounds"]).map((x) => x.where)).toEqual(["astra"]);
  });

  it("finds ASTRA's own pages, but not one an action already opens", () => {
    const f = finds({ settings: settingsFinds(es, [], astraPages("desktop")) });
    expect(names(findRows("sonidos", f))).toEqual(["astra:sounds"]);
    // Its words, in another language than the interface's.
    expect(names(findRows("backups", f))).toEqual(["astra:backups"]);
    const label = findRows("acerca", f)[0];
    expect(label.kind === "setting" && label.setting.label).toBe("Acerca de");
    const integrations = { id: "integrations", label: "Abrir Ajustes de integraciones", icon: "", page: "integrations", run: () => {} };
    // (Features lists integrations among its words too.)
    expect(names(findRows("integraciones", f))).toEqual(["astra:integrations", "astra:features"]);
    expect(names(findRows("integraciones", f, [integrations]))).toEqual(["astra:features"]);
  });

  it("lists Battery only where Settings does", () => {
    expect(astraPages("desktop")).not.toContain("system");
    expect(astraPages("portable")).toContain("system");
    expect(astraPages(null)).toContain("system");
    expect(astraPages("desktop")).toContain("about");
    for (const id of astraPages("portable")) {
      for (const tag of ["es-ES", "en-US", "ca-ES"]) {
        const c = new Catalog(tag);
        expect(c.t(`settings.${id}.title`), `${tag} ${id}`).not.toBe(`settings.${id}.title`);
      }
    }
  });

  it("finds a recent file by its name or by where it came from", () => {
    const f = finds({
      files: [file("Screenshot 2026-12-03 101500.png", "screenshot"), file("factura_enero.pdf"), file("IMG_2041.jpg", "phone")],
      sourceWords: { screenshot: "Captura Screenshot Captura", download: "Descarga Download Baixada", phone: "Del móvil From the phone Del mòbil" },
    });
    expect(names(findRows("captura", f))).toEqual(["Screenshot 2026-12-03 101500.png"]);
    expect(names(findRows("enero", f))).toEqual(["factura_enero.pdf"]);
    expect(names(findRows("movil", f))).toEqual(["IMG_2041.jpg"]);
    expect(names(findRows("pdf", f))).toEqual(["factura_enero.pdf"]);
  });

  it("reads the words of a file's name apart", () => {
    expect(score("enero", "factura_enero.pdf")).toBeGreaterThan(score("ner", "factura_enero.pdf"));
    expect(score("pdf", "factura.pdf")).toBe(3);
  });
});

describe("tracking numbers in the palette", () => {
  it("offers each carrier it may be from first, kept when the list is long", () => {
    const { rows } = paletteRows({ query: "1234567890", actions: [], clips: [], selection: null, canAsk: true, track: { number: "1234567890", carriers: ["dhl", "seur"] } });
    expect(rows.slice(0, 2)).toEqual([
      { kind: "track", number: "1234567890", carrier: "dhl" },
      { kind: "track", number: "1234567890", carrier: "seur" },
    ]);
    expect(rows[rows.length - 1].kind).toBe("ask");
  });
});
