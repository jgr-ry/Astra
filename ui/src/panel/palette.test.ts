import { describe, expect, it } from "vitest";
import { rank, score } from "./palette";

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
