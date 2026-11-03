// Choices for a Settings select.

/** The choices plus the value in use when it is not one of them (written in
 *  the settings file by hand, by an older ASTRA or by a restored backup).
 *  Without it the select shows another choice ("Off", or a blank) while the
 *  setting is still on, and choosing anything replaces it unseen. Numbers are
 *  kept in order; anything else gets the extra value at the end. */
export function withCurrent<T extends string | number>(choices: readonly T[], current: T | null | undefined): T[] {
  if (current === null || current === undefined || choices.includes(current)) return [...choices];
  const all = [...choices, current];
  return typeof current === "number" ? all.sort((a, b) => (a as number) - (b as number)) : all;
}
