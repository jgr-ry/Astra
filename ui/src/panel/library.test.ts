import { describe, expect, it } from "vitest";
import type { FileEntry } from "../shared/bridge";
import { actionsFor, byDay, dayOf, extend, filtersFor, matches, NOTHING, splitName, still, toggle, type Can } from "./library";

const file = (name: string, more: Partial<FileEntry> = {}): FileEntry => ({
  path: `C:\\x\\${name}`, name, folder: "Descargas", dir: false, size: 1, at: 0, kind: "document", source: null, image: false, program: false, cloud: false, missing: false, ...more,
});
const can = (more: Partial<Can> = {}): Can => ({ copy: true, openWith: true, ocr: true, chat: true, phone: true, tray: true, inTray: () => false, pinned: () => false, ...more });

describe("the Files page", () => {
  it("offers only the filters of what there is", () => {
    expect(filtersFor([])).toEqual(["all", "pins"]);
    expect(filtersFor([file("a.pdf")])).toEqual(["all", "pins"]);
    expect(filtersFor([file("a.zip", { kind: "archive" }), file("b.png", { kind: "image" })])).toEqual(["all", "pins", "image", "archive"]);
  });

  it("finds by any words, without accents or capitals, in the name or the folder", () => {
    const f = file("Factura Camión 2026.pdf");
    for (const q of ["camion", "2026 FACT", "descargas factura", ""]) expect(matches(f, q), q).toBe(true);
    expect(matches(f, "factura coche")).toBe(false);
  });

  it("groups by day on the calendar, not by hours", () => {
    const now = new Date(2026, 11, 25, 0, 30).getTime();
    const at = (d: number, h = 12) => new Date(2026, 11, d, h).getTime();
    expect(dayOf(now - 60_000, now)).toBe("today");
    expect(dayOf(at(24, 23), now)).toBe("yesterday");
    expect(dayOf(at(19), now)).toBe("week");
    expect(dayOf(at(18), now)).toBe("2026-11");
    expect(dayOf(now + 9e6, now)).toBe("today");
    const l = [file("a", { at: now }), file("b", { at: at(24) }), file("c", { at: at(24, 3) }), file("d", { at: new Date(2025, 0, 2).getTime() })];
    expect(byDay(l, now).map((g) => [g.day, g.files.length])).toEqual([["today", 1], ["yesterday", 2], ["2025-0", 1]]);
  });

  it("chooses one by one, by range, and forgets what is gone", () => {
    const order = ["a", "b", "c", "d"];
    let s = toggle(NOTHING, "b");
    s = extend(s, "d", order);
    expect(s.paths).toEqual(["b", "c", "d"]);
    // The range is from where it started, back too.
    expect(extend(s, "a", order).paths.sort()).toEqual(["a", "b", "c", "d"]);
    expect(toggle(s, "c").paths).toEqual(["b", "d"]);
    expect(still(s, ["a", "d"])).toEqual({ paths: ["d"], from: null });
    expect(still(s, order)).toBe(s);
    expect(extend(NOTHING, "c", order).paths).toEqual(["c"]);
  });

  it("splits the name to change it without its extension", () => {
    expect(splitName("informe.final.pdf")).toEqual(["informe.final", ".pdf"]);
    expect(splitName(".gitignore")).toEqual([".gitignore", ""]);
    expect(splitName("LEEME")).toEqual(["LEEME", ""]);
  });

  it("a program is never opened, only shown", () => {
    const a = actionsFor([file("setup.exe", { program: true, kind: "program" })], can());
    expect(a).not.toContain("open");
    expect(a).not.toContain("openWith");
    expect(a).not.toContain("ask");
    expect(a[0]).toBe("reveal");
  });

  it("a folder is never renamed, moved nor deleted", () => {
    const d = file("Facturas", { dir: true, kind: "folder" });
    for (const l of [[d], [d, file("a.pdf")]]) for (const no of ["rename", "move", "trash", "send"] as const) expect(actionsFor(l, can())).not.toContain(no);
    expect(actionsFor([d], can())).toEqual(["open", "reveal", "tray", "pin", "copy", "copyPath", "zip"]);
  });

  it("what is gone can only be taken off where it was kept", () => {
    const gone = file("a.pdf", { missing: true });
    expect(actionsFor([gone], can({ inTray: () => true }))).toEqual(["untray"]);
    expect(actionsFor([gone], can({ pinned: () => true }))).toEqual(["unpin"]);
  });

  it("a file only in the cloud is not read, and several share what fits them all", () => {
    const cloud = actionsFor([file("a.png", { cloud: true, image: true })], can());
    expect(cloud).not.toContain("zip");
    expect(cloud).not.toContain("text");
    expect(cloud).not.toContain("move");
    expect(cloud).not.toContain("trash");
    expect(cloud).toContain("open");
    expect(actionsFor([file("a.pdf"), file("b.pdf")], can())).toEqual(["tray", "pin", "copy", "copyPath", "move", "zip", "send", "trash"]);
    expect(actionsFor([file("a.zip", { kind: "archive" })], can())).toContain("unzip");
    // Off in Settings, or not possible here: not offered.
    const less = actionsFor([file("a.png", { image: true })], can({ tray: false, chat: false, phone: false, ocr: false, copy: false }));
    for (const no of ["tray", "ask", "send", "text", "copy"] as const) expect(less).not.toContain(no);
    expect(actionsFor([], can())).toEqual([]);
  });
});
