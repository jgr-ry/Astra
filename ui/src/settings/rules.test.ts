import { describe, expect, it } from "vitest";
import es from "../../../locales/es-ES.json";
import type { Rule } from "../shared/bridge";
import { Catalog } from "../shared/i18n";
import { alreadyHas, daysText, newId, problem, ruleText, templates, weekdayNames } from "./rules";

// Looks keys up in the Spanish catalogue, like the app does.
const t = (key: string, args?: Record<string, string>) => {
  let v: unknown = (es as Record<string, unknown>).settings;
  for (const part of key.split(".")) v = (v as Record<string, unknown> | undefined)?.[part];
  if (typeof v !== "string") return `!${key}`;
  return v.replace(/\{(\w+)\}/g, (_, k: string) => args?.[k] ?? `{${k}}`);
};

const es_ = new Catalog("es-ES", "es-ES");
const en_ = new Catalog("en-US", "en-US");

describe("automations in words", () => {
  it("names days the short way when it can", () => {
    expect(daysText([], t, es_)).toBe("todos los días");
    expect(daysText([5, 1, 2, 3, 4], t, es_)).toBe("de lunes a viernes");
    expect(daysText([6, 7], t, es_)).toBe("los fines de semana");
    expect(daysText([1, 3, 5], t, es_)).toBe("lun, mié y vie");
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
    expect(ruleText(rule, t, es_)).toBe("A las 23:00, todos los días, si suena música → Activar No molestar, Reproducir o pausar");
  });

  it("writes times and percentages the user's way", () => {
    const rule: Rule = { id: "r", name: "x", enabled: true, when: { kind: "batteryBelow", percent: 20 }, if: [{ kind: "between", from: "22:00", to: "07:30" }], then: [] };
    expect(ruleText(rule, t, es_)).toBe("Cuando la batería baja del 20\u00a0%, entre las 22:00 y las 7:30 → ");
    expect(ruleText({ ...rule, if: [] }, t, en_)).toContain("20%");
    const at: Rule = { ...rule, when: { kind: "at", time: "23:00", days: [] }, if: [] };
    expect(ruleText(at, t, en_)).toContain("11:00");
  });

  it("every template is complete, valid and fully translated", () => {
    for (const r of templates(t)) {
      expect(problem(r)).toBeNull();
      expect(ruleText(r, t, es_)).not.toContain("!");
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

describe("templates already added", () => {
  it("are not offered again, whatever the rule was renamed to", () => {
    const [night, morning] = templates(t);
    const mine: Rule[] = [{ ...night, id: "r-1", name: "Mi noche" }];
    expect(alreadyHas(mine, night)).toBe(true);
    expect(alreadyHas(mine, morning)).toBe(false);
    // Changed (another hour): it is the user's own rule now.
    const changed: Rule[] = [{ ...night, id: "r-2", when: { kind: "at", time: "22:30", days: [] } }];
    expect(alreadyHas(changed, night)).toBe(false);
  });
});
