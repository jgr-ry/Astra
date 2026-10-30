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

/**
 * Whether what was typed reads as a reminder — a delay ("en 20 min", "in an
 * hour"), a time ("a las 17:30", "at 5pm"), a day ("mañana", "tomorrow",
 * "demà"), or the word for it. Rust reads the phrase for real; this only
 * decides whether to offer it.
 */
export function looksLikeReminder(query: string): boolean {
  const q = ` ${fold(query).trim()} `;
  if (q.trim().length < 4) return false;
  const delay = /\s(en|in|dentro de|d'aqui a|d'aqui|dins de|dintre de)\s+(\d+|un|una|uno|an|a|dos|tres|two|three|dues|media|half|mitja)\s*(s|seg|min|minuto|minut|minute|h|hr|hora|hour|hores|dia|day)/;
  const clock = /\s(a las?|a les|at|hacia las|sobre las)\s+(\d{1,2}([:.h]\d{0,2})?|una|one|noon|mediodia|migdia|medianoche|midnight)/;
  const day = /\s(manana|tomorrow|dema|pasado manana|lunes|martes|miercoles|jueves|viernes|sabado|domingo|monday|tuesday|wednesday|thursday|friday|saturday|sunday|dilluns|dimarts|dimecres|dijous|divendres|dissabte|diumenge)\s/;
  const word = /^\s(recuerdame|recordarme|recordatorio|avisame|remind me|reminder|recorda'm|recordam|avisa'm)\b/;
  return delay.test(q) || clock.test(q) || day.test(q) || word.test(q);
}
