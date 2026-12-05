import { describe, expect, it } from "vitest";
import { Catalog } from "../shared/i18n";
import type { PrintNow, PrintProblem } from "../shared/bridge";
import { isNewProblem, printedFraction, printerActivity } from "./printer";

const PROBLEMS: PrintProblem[] = ["paperOut", "paperJam", "offline", "doorOpen", "noToner", "needsYou", "error", "paused", "tonerLow"];
const base = { printer: "HP LaserJet", document: "factura.pdf" };

describe("printing on the island", () => {
  const es = new Catalog("es-ES");
  const t = (k: string, a?: Record<string, string | number>) => es.t(k, a);

  it("printing: the document, 3/12 and how far", () => {
    expect(printerActivity({ kind: "printing", ...base, printed: 3, total: 12 }, t)).toEqual({ state: "printing", label: "factura.pdf", text: "3/12", done: 0.25 });
    // Pages not known: the ring turns, no value.
    expect(printerActivity({ kind: "printing", ...base, document: " ", printed: 0, total: 0 }, t)).toEqual({ state: "printing", label: "Documento", text: "", done: null });
    expect(printedFraction({ printed: 20, total: 12 })).toBe(1);
  });

  it("done and problems say it in words; a problem names the printer", () => {
    expect(printerActivity({ kind: "done", ...base, pages: 12 }, t)?.label).toBe("Impreso · factura.pdf");
    expect(printerActivity({ kind: "problem", ...base, problem: "paperOut" }, t)).toEqual({ state: "problem", label: "HP LaserJet", text: "Sin papel", done: null });
    expect(es.t("printer.printedPages", { count: 1 })).toBe("Impreso · 1 página");
  });

  it("every problem is worded in each language", () => {
    for (const tag of ["es-ES", "en-US", "ca-ES"]) {
      const c = new Catalog(tag);
      for (const p of PROBLEMS) expect(c.t(`printer.problem.${p}`), `${tag} ${p}`).not.toContain("printer.");
    }
  });

  it("only a new problem opens the card", () => {
    const paper: PrintNow = { kind: "problem", ...base, problem: "paperOut" };
    const jam: PrintNow = { kind: "problem", ...base, problem: "paperJam" };
    const printing: PrintNow = { kind: "printing", ...base, printed: 1, total: 2 };
    expect(isNewProblem(null, paper)).toBe(true);
    expect(isNewProblem(printing, paper)).toBe(true);
    expect(isNewProblem(paper, jam)).toBe(true);
    expect(isNewProblem(paper, { ...paper })).toBe(false);
    expect(isNewProblem(paper, printing)).toBe(false);
  });

  it("the custom sounds' errors are worded", () => {
    for (const tag of ["es-ES", "en-US", "ca-ES"]) {
      const c = new Catalog(tag);
      for (const code of ["soundTooLarge", "soundTooLong", "soundNotSound", "disk", "invalid"]) expect(c.t(`settings.sounds.error.${code}`)).not.toContain("settings.");
    }
  });
});
