import type { Catalog } from "./i18n";

/** The numbered lines under `base` (`base.1`, `base.2`…), as many as there are. */
export function linesOf(catalog: Catalog, base: string): string[] {
  const out: string[] = [];
  for (let i = 1; i <= 30 && catalog.has(`${base}.${i}`); i++) out.push(catalog.t(`${base}.${i}`));
  return out;
}
