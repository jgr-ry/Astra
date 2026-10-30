import { describe, expect, it } from "vitest";
import { looksLikeReminder, rank, score } from "./palette";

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
