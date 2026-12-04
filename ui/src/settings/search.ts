// Finding a Settings page, or one setting on it, from the sidebar's search
// field (Settings.tsx).

/** Lower case, no accents: "Música" and "musica" match. */
export function fold(text: string): string {
  return text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
}

/** Does a page (its title and search words) answer the query? Every word of
 *  the query must be there, in any order: "modo juego" finds a page whose
 *  words say "juego modo", "texto grande" one that says "grande … texto". */
export function pageMatches(words: string, query: string): boolean {
  const hay = fold(words);
  const wanted = fold(query).split(/\s+/).filter(Boolean);
  return wanted.every((w) => hay.includes(w));
}

/** A setting the search can find (rows.ts): its label, the page it lives
 *  on, and the words around it (its hint, its details) that find it too. */
export interface SettingEntry {
  page: string;
  key: string;
  label: string;
  words: string;
}

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** Does a word of `text` (already folded) start with `w`? */
function startsWord(text: string, w: string): boolean {
  return new RegExp(`(^|[^\\p{L}\\p{N}])${escape(w)}`, "u").test(text);
}

/** The settings that answer the query, best first: a label that starts with
 *  it, then labels with every word at the start of one of theirs, then labels
 *  with every word anywhere, then rows whose hint or details have them. A
 *  label shows once per page; at most `limit` of them. */
export function settingMatches(entries: SettingEntry[], query: string, limit = 8): SettingEntry[] {
  const wanted = fold(query).split(/\s+/).filter(Boolean);
  if (wanted.length === 0) return [];
  const whole = wanted.join(" ");
  const seen = new Set<string>();
  const found: { entry: SettingEntry; score: number; order: number }[] = [];
  entries.forEach((entry, order) => {
    const label = fold(entry.label);
    const all = `${label} ${fold(entry.words)}`;
    if (!wanted.every((w) => all.includes(w))) return;
    const once = `${entry.page}\n${label}`;
    if (seen.has(once)) return;
    seen.add(once);
    const score = label.startsWith(whole)
      ? 0
      : wanted.every((w) => startsWord(label, w))
        ? 1
        : wanted.every((w) => label.includes(w))
          ? 2
          : 3;
    found.push({ entry, score, order });
  });
  return found
    .sort((a, b) => a.score - b.score || a.order - b.order)
    .slice(0, limit)
    .map((f) => f.entry);
}

/** `text` in pieces, the ones the query's words found marked (to show them
 *  in bold in the results). Case and accents are ignored as in the search,
 *  but the pieces keep the text as written. */
export function marks(text: string, query: string): { text: string; hit: boolean }[] {
  const wanted = fold(query).split(/\s+/).filter(Boolean);
  const chars = [...text];
  // One folded piece per character, so a match in the folded text maps back.
  const folded = chars.map((c) => fold(c));
  const owner: number[] = [];
  folded.forEach((f, i) => {
    for (let k = 0; k < f.length; k++) owner.push(i);
  });
  const flat = folded.join("");
  const hit = chars.map(() => false);
  for (const w of wanted) {
    for (let at = flat.indexOf(w); at >= 0; at = flat.indexOf(w, at + w.length)) {
      for (let k = at; k < at + w.length; k++) hit[owner[k]] = true;
    }
  }
  const out: { text: string; hit: boolean }[] = [];
  chars.forEach((c, i) => {
    const last = out[out.length - 1];
    if (last && last.hit === hit[i]) last.text += c;
    else out.push({ text: c, hit: hit[i] });
  });
  return out;
}
