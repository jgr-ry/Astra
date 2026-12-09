import type { Catalog } from "./i18n";

/** The numbered lines under `base` (`base.1`, `base.2`…), as many as there
 *  are: no cap (the privacy lists grow with each feature), and they stop at
 *  the first gap, so keys.test.ts checks that the lists have none. */
export function linesOf(catalog: Catalog, base: string): string[] {
  const out: string[] = [];
  for (let i = 1; catalog.has(`${base}.${i}`); i++) out.push(catalog.t(`${base}.${i}`));
  return out;
}
