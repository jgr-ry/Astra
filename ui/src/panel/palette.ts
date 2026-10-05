// Matching for the command palette: every word typed must appear (ignoring
// case and accents); words that start a word in the target rank higher.

export function fold(s: string): string {
  return s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase();
}

/** 0 = no match; higher is better. */
export function score(query: string, target: string): number {
  const q = fold(query).trim();
  if (!q) return 1;
  const t = fold(target);
  let total = 0;
  for (const word of q.split(/\s+/)) {
    const i = t.indexOf(word);
    if (i < 0) return 0;
    const atStart = i === 0 || /[\s·/\-(]/.test(t[i - 1]);
    total += atStart ? 3 : 1;
  }
  return total + (t.startsWith(q) ? 5 : 0);
}

/** The items that match, best first (stable for equal scores). */
export function rank<T>(query: string, items: T[], text: (item: T) => string): T[] {
  return items
    .map((item, i) => ({ item, i, s: score(query, text(item)) }))
    .filter((x) => x.s > 0)
    .sort((a, b) => b.s - a.s || a.i - b.i)
    .map((x) => x.item);
}
