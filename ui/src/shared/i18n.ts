// Localisation: the same locales/*.json files the Rust side embeds.
// Fallback chain: exact tag → same language → en-US → the key itself.

import enUS from "@locales/en-US.json";
import esES from "@locales/es-ES.json";

type Tree = { [key: string]: string | Tree };

const BUNDLED: Record<string, Tree> = { "en-US": enUS as Tree, "es-ES": esES as Tree };
export const FALLBACK = "en-US";

function flatten(tree: Tree, prefix = "", out: Record<string, string> = {}): Record<string, string> {
  for (const [k, v] of Object.entries(tree)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (typeof v === "string") out[key] = v;
    else flatten(v, key, out);
  }
  return out;
}

export function matchTag(wanted: string, supported = Object.keys(BUNDLED)): string | null {
  const w = wanted.replace("_", "-").toLowerCase();
  const exact = supported.find((s) => s.toLowerCase() === w);
  if (exact) return exact;
  const lang = w.split("-")[0];
  return supported.find((s) => s.toLowerCase().split("-")[0] === lang) ?? null;
}

export class Catalog {
  readonly tag: string;
  private messages: Record<string, string>;
  private fallback: Record<string, string>;

  constructor(tag: string) {
    this.tag = matchTag(tag) ?? FALLBACK;
    this.messages = flatten(BUNDLED[this.tag]);
    this.fallback = flatten(BUNDLED[FALLBACK]);
  }

  t(key: string, args: Record<string, string> = {}): string {
    const raw = this.messages[key] ?? this.fallback[key];
    if (raw === undefined) return key;
    return raw.replace(/\{(\w+)\}/g, (m, name: string) => args[name] ?? m);
  }
}
