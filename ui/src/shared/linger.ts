// Keeps the last value on show for a moment after it goes away, so what was
// there can animate out (shrinking and fading as the island closes) instead
// of vanishing: `leaving()` is true while it does. A new value cancels the
// exit at once. `ms` 0 (reduced motion) lets it go straight away.

import { createComputed, createSignal, onCleanup, untrack, type Accessor } from "solid-js";

export function linger<T>(value: Accessor<T | null | undefined>, ms: Accessor<number>): { shown: Accessor<T | null>; leaving: Accessor<boolean> } {
  const [shown, setShown] = createSignal<T | null>(value() ?? null);
  const [leaving, setLeaving] = createSignal(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  createComputed(() => {
    const v = value() ?? null;
    clearTimeout(timer);
    if (v !== null) {
      setLeaving(false);
      setShown(() => v);
      return;
    }
    if (untrack(shown) === null) return;
    const wait = ms();
    if (wait <= 0) {
      setLeaving(false);
      setShown(null);
      return;
    }
    setLeaving(true);
    timer = setTimeout(() => {
      setLeaving(false);
      setShown(null);
    }, wait);
  });
  onCleanup(() => clearTimeout(timer));
  return { shown, leaving };
}
