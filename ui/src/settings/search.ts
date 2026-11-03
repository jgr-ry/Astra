// Finding a Settings page from the sidebar's search field (Settings.tsx).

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
