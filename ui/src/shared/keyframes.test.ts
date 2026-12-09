import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

// @keyframes are global to a document: two files that name the same one
// differently both load in the island, and the last one loaded wins for
// every user of the name (QA: the notch's activity popped in with the chat's
// action-row slide, chat.css `act-in`). Same name, same frames, or another name.

const ROOT = join(__dirname, "..");

function cssFiles(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) return cssFiles(p);
    return name.endsWith(".css") ? [p] : [];
  });
}

/** Each @keyframes in `css`, by name, with its frames (spaces folded). */
function keyframes(css: string): Map<string, string> {
  const out = new Map<string, string>();
  const re = /@keyframes\s+([\w-]+)\s*\{/g;
  for (let m = re.exec(css); m; m = re.exec(css)) {
    let depth = 1;
    let i = re.lastIndex;
    for (; i < css.length && depth > 0; i++) depth += css[i] === "{" ? 1 : css[i] === "}" ? -1 : 0;
    out.set(m[1], css.slice(re.lastIndex, i).replace(/\s+/g, " ").trim());
  }
  return out;
}

/** The CSS one window loads: Settings and the setup are windows of their own. */
const WINDOWS: Record<string, (path: string) => boolean> = {
  island: (p) => !/^(settings|setup|snip)\//.test(p),
  settings: (p) => /^(settings|shared)\//.test(p),
};

describe("@keyframes", () => {
  it.each(Object.keys(WINDOWS))("no name means two animations in the %s window", (win) => {
    const seen = new Map<string, { file: string; frames: string }>();
    const clashes: string[] = [];
    for (const file of cssFiles(ROOT)) {
      const rel = relative(ROOT, file).replace(/\\/g, "/");
      if (!WINDOWS[win](rel)) continue;
      for (const [name, frames] of keyframes(readFileSync(file, "utf8"))) {
        const before = seen.get(name);
        if (before && before.frames !== frames) clashes.push(`${name}: ${before.file} vs ${rel}`);
        else if (!before) seen.set(name, { file: rel, frames });
      }
    }
    expect(clashes).toEqual([]);
  });
});
