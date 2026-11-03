// The «Mientras no estabas» card's layout, pure (tested).

/** The time column of a part's lines: wide enough for its longest time. */
export function timeColumn(lines: { time?: string }[]): string {
  return lines.some((l) => (l.time?.length ?? 0) > 5) ? "70px" : "38px";
}
