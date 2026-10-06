import { describe, expect, it } from "vitest";
import { parseBlocks, parseInline, plain, safeHref } from "./markdown";

describe("the chat's Markdown", () => {
  it("reads bold, italics, code and links, and nothing else as markup", () => {
    expect(parseInline("Abre **Spotify** y *pon* `lofi`")).toEqual([
      { t: "text", v: "Abre " },
      { t: "b", c: [{ t: "text", v: "Spotify" }] },
      { t: "text", v: " y " },
      { t: "i", c: [{ t: "text", v: "pon" }] },
      { t: "text", v: " " },
      { t: "code", v: "lofi" },
    ]);
    // snake_case, 2*3*4 and a lone asterisk stay as they are.
    expect(plain(parseInline("my_var_name = 2*3*4 * x"))).toBe("my_var_name = 2*3*4 * x");
    expect(parseInline("my_var_name").length).toBe(1);
    expect(parseInline("ver [la web](https://example.com/a?b=1) o https://astra.dev/x.")).toEqual([
      { t: "text", v: "ver " },
      { t: "link", href: "https://example.com/a?b=1", c: [{ t: "text", v: "la web" }] },
      { t: "text", v: " o " },
      { t: "link", href: "https://astra.dev/x", c: [{ t: "text", v: "https://astra.dev/x" }] },
      { t: "text", v: "." },
    ]);
  });

  it("never makes a link the page should not open", () => {
    expect(safeHref("javascript:alert(1)")).toBeNull();
    expect(safeHref("file:///C:/x")).toBeNull();
    expect(safeHref("ms-msdt:/id x")).toBeNull();
    expect(safeHref("mailto:a@b.c")).toBe("mailto:a@b.c");
    const bad = parseInline("[clic](javascript:alert(1))");
    expect(bad.some((n) => n.t === "link")).toBe(false);
    expect(plain(bad)).toBe("clic)");
    // HTML is text, never markup.
    expect(plain(parseInline("<img src=x onerror=alert(1)>"))).toBe("<img src=x onerror=alert(1)>");
  });

  it("splits a reply into paragraphs, lists, quotes and code", () => {
    const blocks = parseBlocks("Hola.\nSegunda línea.\n\n- uno\n- **dos**\n  sigue\n1. a\n2. b\n\n> cita\n\n```rust\nfn main() {}\n```\n## Título\n---");
    expect(blocks.map((b) => b.t)).toEqual(["p", "list", "list", "quote", "code", "h", "hr"]);
    expect(blocks[0]).toEqual({ t: "p", c: [{ t: "text", v: "Hola." }, { t: "br" }, { t: "text", v: "Segunda línea." }] });
    const list = blocks[1] as Extract<(typeof blocks)[number], { t: "list" }>;
    expect(list.items).toHaveLength(2);
    expect(plain(list.items[1].c)).toBe("dos\nsigue");
    expect(blocks[2]).toMatchObject({ t: "list", ordered: true, start: 1 });
    expect(blocks[4]).toEqual({ t: "code", lang: "rust", v: "fn main() {}", open: false });
  });

  it("reads a reply still being written without breaking", () => {
    // An open fence is code until it closes; an open ** is text.
    expect(parseBlocks("Mira:\n```py\nprint(1)")).toEqual([
      { t: "p", c: [{ t: "text", v: "Mira:" }] },
      { t: "code", lang: "py", v: "print(1)", open: true },
    ]);
    expect(plain(parseInline("esto es **impor"))).toBe("esto es **impor");
    // Long replies parse quickly (every streamed word parses it again).
    const long = "palabra **negrita** y `código` ".repeat(3000);
    const t0 = performance.now();
    parseBlocks(long);
    expect(performance.now() - t0).toBeLessThan(500);
  });
});
