/// <reference types="node" />
// Every command the UI calls must be registered in Rust, listed in build.rs
// (so it gets a permission) and granted to the window that calls it — and no
// window gets a command it doesn't use. Read straight from the source files.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import { describe, expect, it } from "vitest";

const root = join(__dirname, "../../..");
const read = (p: string) => readFileSync(join(root, p), "utf8");

const lib = read("crates/astra-app/src/lib.rs");
const handler = lib.slice(lib.indexOf("generate_handler!["), lib.indexOf("])", lib.indexOf("generate_handler![")));
const registered = [...handler.matchAll(/^\s+\w+::(\w+),$/gm)].map((m) => m[1]);
const manifest = [...read("crates/astra-app/build.rs").matchAll(/^\s+"(\w+)",$/gm)].map((m) => m[1]);
const slug = (cmd: string) => `allow-${cmd.replaceAll("_", "-")}`;

function granted(window: string): Set<string> {
  const out = new Set<string>();
  for (const f of readdirSync(join(root, "crates/astra-app/capabilities"))) {
    const cap = JSON.parse(read(`crates/astra-app/capabilities/${f}`)) as { windows: string[]; permissions: string[] };
    if (cap.windows.includes(window)) for (const p of cap.permissions) out.add(p);
  }
  return out;
}

// bridge.ts: `name: (…) => call<…>("command"` → which object.method calls which command.
const bridge = read("ui/src/shared/bridge.ts");
const methods = new Map<string, string>();
let owner = "";
for (const line of bridge.split("\n")) {
  const o = /^export const (\w+) = \{/.exec(line);
  if (o) owner = o[1];
  const m = /^\s+(\w+): \(/.exec(line);
  if (owner && m) {
    const after = bridge.slice(bridge.indexOf(line)).split("\n").slice(0, 3).join(" ");
    const c = /(?:call|attempt)<[^(]*>\("(\w+)"/.exec(after);
    if (c) methods.set(`${owner}.${m[1]}`, c[1]);
  }
}

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? files(p) : /\.tsx?$/.test(n) && !n.includes(".test.") ? [p] : [];
  });
}

type Window = "surface" | "settings" | "setup" | "snip";

/** Which window a source file is part of. The setup window is built from its
 *  own files and the Settings pieces it imports (store, connecting a key). */
function windowsOf(rel: string): Window[] {
  if (rel.startsWith("setup/")) return ["setup"];
  if (rel.startsWith("snip/")) return ["snip"];
  if (rel === "settings/store.ts" || rel === "settings/connect.tsx") return ["settings", "setup"];
  if (rel.startsWith("settings/")) return ["settings"];
  return ["surface"];
}

function used(window: Window): Set<string> {
  const out = new Set<string>();
  for (const f of files(join(root, "ui/src"))) {
    const rel = relative(join(root, "ui/src"), f).replaceAll("\\", "/");
    if (rel === "shared/bridge.ts" || !windowsOf(rel).includes(window)) continue;
    const text = readFileSync(f, "utf8");
    for (const [method, cmd] of methods) if (new RegExp(`\\b${method.replace(".", "\\.")}\\(`).test(text)) out.add(cmd);
  }
  return out;
}

describe("command permissions", () => {
  it("lib.rs and build.rs list the same commands", () => {
    expect(registered.length).toBeGreaterThan(40);
    expect([...manifest].sort()).toEqual([...registered].sort());
  });

  it("the bridge only calls registered commands", () => {
    for (const cmd of methods.values()) expect(registered, cmd).toContain(cmd);
  });

  for (const window of ["surface", "settings", "setup", "snip"] as const) {
    it(`${window} may call what it uses, and only that`, () => {
      const need = used(window);
      const have = granted(window);
      for (const cmd of need) expect(have.has(slug(cmd)), `${window} needs ${cmd}`).toBe(true);
      const commandsGranted = [...have].filter((p) => p.startsWith("allow-"));
      for (const p of commandsGranted) expect([...need].map(slug), `${window} has ${p} but never calls it`).toContain(p);
    });
  }

  it("the drop can't touch keys, backups or Claude Code's settings", () => {
    const s = granted("surface");
    for (const cmd of ["ai_key_set", "integration_key_set", "claude_hooks_apply", "backup_restore", "autostart_set", "automations_set"]) {
      expect(s.has(slug(cmd)), cmd).toBe(false);
    }
  });
});

describe("Settings pages", () => {
  it("every page can be opened from the drop (Rust's list of pages)", () => {
    const rust = read("crates/astra-app/src/settings.rs");
    const list = rust.slice(rust.indexOf("const PAGES: &[&str] = &["), rust.indexOf("];", rust.indexOf("const PAGES")));
    const allowed = [...list.matchAll(/"(\w+)"/g)].map((m) => m[1]);
    const ui = read("ui/src/settings/meta.ts");
    const pages = [...ui.slice(ui.indexOf("export const PAGES"), ui.indexOf("] as const")).matchAll(/"(\w+)"/g)].map((m) => m[1]);
    expect(pages.length).toBeGreaterThan(10);
    for (const p of [...pages, "about"]) expect(allowed, p).toContain(p);
  });
});
