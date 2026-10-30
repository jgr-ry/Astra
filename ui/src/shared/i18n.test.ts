import { createRoot, createEffect } from "solid-js";
import { describe, expect, it } from "vitest";
import en from "../../../locales/en-US.json";
import es from "../../../locales/es-ES.json";
import ca from "../../../locales/ca-ES.json";
import { Catalog, forSystem, matchTag } from "./i18n";

describe("i18n", () => {
  it("matches tags like the Rust side", () => {
    expect(matchTag("es-ES")).toBe("es-ES");
    expect(matchTag("es-MX")).toBe("es-ES");
    expect(matchTag("es_419")).toBe("es-ES");
    expect(matchTag("en-GB")).toBe("en-US");
    expect(matchTag("ca-ES-valencia")).toBe("ca-ES");
    expect(matchTag("ca")).toBe("ca-ES");
    expect(matchTag("ja-JP")).toBeNull();
  });

  it("Catalan is whole: every key of the other two, with the same placeholders, and pluralised", () => {
    type T = { [k: string]: string | T };
    const flat = (t: T, p = "", out: Record<string, string> = {}) => {
      for (const [k, v] of Object.entries(t)) {
        if (typeof v === "string") out[p + k] = v;
        else flat(v, `${p}${k}.`, out);
      }
      return out;
    };
    const [fen, fes, fca] = [flat(en as T), flat(es as T), flat(ca as T)];
    expect(Object.keys(fca).sort()).toEqual(Object.keys(fen).sort());
    expect(Object.keys(fca).sort()).toEqual(Object.keys(fes).sort());
    const holes = (s: string) => (s.match(/\{[^}]+\}/g) ?? []).sort();
    for (const k of Object.keys(fen)) expect(holes(fca[k]), k).toEqual(holes(fen[k]));
    const c = new Catalog("ca-ES");
    expect(c.t("tray.quit")).toBe("Surt de l'ASTRA");
    expect(c.t("integrations.contributions", { count: 1 })).toBe("1 contribució aquest any");
    expect(c.t("integrations.contributions", { count: 3 })).toBe("3 contribucions aquest any");
    expect(c.percent(76)).toMatch(/^76\s%$/);
  });

  it("falls back to English, then to the key", () => {
    expect(new Catalog("ja-JP").tag).toBe("en-US");
    const es = new Catalog("es-ES");
    expect(es.t("tray.quit")).toBe("Salir de ASTRA");
    expect(es.t("missing.key")).toBe("missing.key");
    expect(es.t("notice.configRecovered", { file: "x.json" })).toContain("x.json");
  });

  it("picks the plural form for a count", () => {
    const es = new Catalog("es-ES");
    const en = new Catalog("en-US");
    expect(es.t("integrations.contributions", { count: 1 })).toBe("1 contribución este año");
    expect(es.t("integrations.contributions", { count: 3 })).toBe("3 contribuciones este año");
    expect(en.t("integrations.contributions", { count: 1 })).toBe("1 contribution this year");
    expect(en.t("integrations.contributions", { count: 1200 })).toBe("1,200 contributions this year");
  });

  it("formats numbers, percentages and sizes the language's way", () => {
    const es = new Catalog("es-ES");
    const en = new Catalog("en-US");
    expect(es.percent(76)).toMatch(/^76\s%$/);
    expect(en.percent(76)).toBe("76%");
    expect(es.bytes(11.2 * 1024 ** 3)).toMatch(/^11,2\sGB$/);
    expect(en.bytes(11.2 * 1024 ** 3)).toBe("11.2 GB");
  });

  it("uses the region's clock", () => {
    const h24 = new Catalog("en-US", "es-ES");
    const h12 = new Catalog("en-US", "en-US");
    expect(h24.clock("23:05")).toBe("23:05");
    expect(h12.clock("23:05")).toMatch(/11:05\sPM/);
  });

  it("switches language live", () => {
    const c = new Catalog("en-US");
    const seen: string[] = [];
    createRoot((dispose) => {
      createEffect(() => seen.push(c.t("tray.quit")));
      c.setTag("es-ES");
      dispose();
    });
    expect(c.tag).toBe("es-ES");
    expect(c.t("tray.quit")).toBe("Salir de ASTRA");
  });

  it("on Linux the few Windows words become the system's", () => {
    const m = forSystem({ "settings.general.autostart": "Start with Windows", "linux.settings.general.autostart": "Start with the session" }, true);
    expect(m["settings.general.autostart"]).toBe("Start with the session");
    const off = forSystem({ a: "Windows", "linux.a": "Linux" }, false);
    expect(off.a).toBe("Windows");
    // jsdom's agent is not Linux's WebKitGTK: tests read the Windows words.
    expect(new Catalog("en-US").t("settings.general.autostart")).toBe("Start with Windows");
  });

  it("relative times: each boundary, the future, and a malformed date", () => {
    const c = new Catalog("en-US");
    const now = Date.UTC(2026, 9, 5, 12, 0, 0);
    expect(c.ago(now - 44_000, now)).toBe("now");
    expect(c.ago(now - 46_000, now)).toBe("1 minute ago");
    expect(c.ago(now - 59 * 60_000, now)).toBe("59 minutes ago");
    expect(c.ago(now - 3 * 3_600_000, now)).toBe("3 hours ago");
    expect(c.ago(now - 86_400_000, now)).toBe("yesterday");
    expect(c.ago(now + 2 * 3_600_000, now)).toBe("in 2 hours");
    // Older than 30 days: a date instead.
    expect(c.ago(now - 40 * 86_400_000, now)).toMatch(/Aug/);
    // Notion's lastEditedAt malformed: nothing, and no RangeError.
    expect(c.ago(Date.parse("not a date"), now)).toBe("");
    expect(c.ago(Number.NaN)).toBe("");
  });

  it("both catalogues have the same keys and placeholders", () => {
    type T = { [k: string]: string | T };
    const flat = (t: T, p = "", out: Record<string, string> = {}) => {
      for (const [k, v] of Object.entries(t)) {
        if (typeof v === "string") out[p + k] = v;
        else flat(v, `${p}${k}.`, out);
      }
      return out;
    };
    const a = flat(en as T);
    const b = flat(es as T);
    // Plural forms may differ per language (e.g. "many"); the base keys may not.
    const base = (k: string) => k.replace(/\.(zero|one|two|few|many|other)$/, "");
    expect([...new Set(Object.keys(a).map(base))].sort()).toEqual([...new Set(Object.keys(b).map(base))].sort());
    const holes = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join();
    for (const k of Object.keys(a)) {
      if (k in b && k !== "$language") expect(holes(b[k]), k).toBe(holes(a[k]));
    }
  });
});
