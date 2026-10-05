import { describe, expect, it } from "vitest";
import es from "../../../locales/es-ES.json";
import type { Rule } from "../shared/bridge";
import { daysText, newId, problem, ruleText, templates, weekdayNames } from "./rules";

// Looks keys up in the Spanish catalogue, like the app does.
const t = (key: string, args?: Record<string, string>) => {
  let v: unknown = (es as Record<string, unknown>).settings;
  for (const part of key.split(".")) v = (v as Record<string, unknown> | undefined)?.[part];
  if (typeof v !== "string") return `!${key}`;
  return v.replace(/\{(\w+)\}/g, (_, k: string) => args?.[k] ?? `{${k}}`);
};

describe("automations in words", () => {
  it("names days the short way when it can", () => {
    expect(daysText([], t, "es-ES")).toBe("todos los días");
    expect(daysText([5, 1, 2, 3, 4], t, "es-ES")).toBe("de lunes a viernes");
    expect(daysText([6, 7], t, "es-ES")).toBe("los fines de semana");
    expect(weekdayNames("en-US")[0]).toBe("Mon");
  });

  it("reads a rule as one sentence", () => {
    const rule: Rule = {
      id: "r1",
      name: "Noche",
      enabled: true,
      when: { kind: "at", time: "23:00", days: [] },
      if: [{ kind: "mediaPlaying", on: true }],
      then: [
        { kind: "doNotDisturb", on: true },
        { kind: "media", command: "toggle" },
      ],
    };
    expect(ruleText(rule, t, "es-ES")).toBe("A las 23:00, todos los días, si suena música → Activar No molestar, Reproducir o pausar");
  });

  it("every template is complete, valid and fully translated", () => {
    for (const r of templates(t)) {
      expect(problem(r)).toBeNull();
      expect(ruleText(r, t, "es-ES")).not.toContain("!");
      expect(r.name).not.toContain("!");
    }
  });

  it("says what is missing before saving", () => {
    const base: Rule = { id: "r", name: "x", enabled: true, when: { kind: "started" }, if: [], then: [{ kind: "notify", text: "hola" }] };
    expect(problem(base)).toBeNull();
    expect(problem({ ...base, name: " " })).toBe("name");
    expect(problem({ ...base, when: { kind: "at", time: "7:00", days: [] } })).toBe("when");
    expect(problem({ ...base, if: [{ kind: "days", days: [] }] })).toBe("if");
    expect(problem({ ...base, then: [{ kind: "openUrl", url: "http://x" }] })).toBe("then");
    expect(problem({ ...base, then: [] })).toBe("then");
  });

  it("makes ids Rust accepts", () => {
    expect(newId(1_700_000_000_000, 0.5)).toMatch(/^r-[0-9a-z]+$/);
  });
});
