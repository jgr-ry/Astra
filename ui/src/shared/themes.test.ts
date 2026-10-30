// A light-theme rule only adjusts a rule that every theme has. QA 228: an
// edit left `:root[data-theme="light"]` in front of `.setup-scroll`, so the
// notice scrolled only in the light theme; in the dark one its checkbox was
// out of reach and ASTRA could not be accepted.

import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

const SRC = join(__dirname, "..");

function cssFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return cssFiles(path);
    return path.endsWith(".css") ? [path] : [];
  });
}

/** Every selector in a stylesheet, one by one, spaces normalised. */
function selectors(css: string): string[] {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, "");
  return [...text.matchAll(/([^{};]+)\{/g)].flatMap((m) => m[1].split(",").map((s) => s.trim().replace(/\s+/g, " ")));
}

describe("themes", () => {
  it("every light-theme selector also has a rule for every theme", () => {
    const alone: string[] = [];
    for (const file of cssFiles(SRC)) {
      const all = selectors(readFileSync(file, "utf8"));
      const base = new Set(all.filter((s) => !s.startsWith(":root[")));
      for (const s of all) {
        const light = /^:root\[data-theme="light"\] (.+)$/.exec(s);
        if (light && !base.has(light[1])) alone.push(`${file.slice(SRC.length + 1)}: ${s}`);
      }
    }
    expect(alone).toEqual([]);
  });

  it("finds a light-only rule (the check itself works)", () => {
    const all = selectors(':root[data-theme="light"] .a {\n  overflow: auto;\n}\n.b { color: red; }');
    expect(all).toEqual([':root[data-theme="light"] .a', ".b"]);
  });
});
