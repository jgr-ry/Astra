import { describe, expect, it } from "vitest";
import { Catalog, matchTag } from "./i18n";

describe("i18n", () => {
  it("matches tags like the Rust side", () => {
    expect(matchTag("es-ES")).toBe("es-ES");
    expect(matchTag("es-MX")).toBe("es-ES");
    expect(matchTag("en-GB")).toBe("en-US");
    expect(matchTag("ja-JP")).toBeNull();
  });

  it("falls back to English, then to the key", () => {
    expect(new Catalog("ja-JP").tag).toBe("en-US");
    const es = new Catalog("es-ES");
    expect(es.t("tray.quit")).toBe("Salir de ASTRA");
    expect(es.t("missing.key")).toBe("missing.key");
    expect(es.t("notice.configRecovered", { file: "x.json" })).toContain("x.json");
  });
});
