import { describe, expect, it } from "vitest";
import { fitRows, looksLikeReminder, paletteRows, rank, score } from "./palette";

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

  it("keeps the question when actions and copied texts match", () => {
    const actions = ["e1", "e2", "e3", "e4", "e5", "e6"].map(action);
    const clips = [1, 2, 3].map((id) => ({ id, text: `e clip ${id}`, copiedAtMs: 0 }));
    const r = paletteRows({ query: "e", actions, clips, selection: null, canAsk: true });
    expect(r.rows).toHaveLength(7);
    expect(r.rows[r.rows.length - 1]).toEqual({ kind: "ask", text: "e" });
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
