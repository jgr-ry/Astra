// ASTRA's windows are an app, not web pages: no browser menu on right click
// ("Save as…", "Print…", "Back") and no browser shortcuts (print, save, find,
// reload, view source). Text fields keep their own menu (cut, copy, paste),
// and so does text the user has selected (copy).

/** Shortcuts a browser would act on and an app must not. */
const BLOCKED_WITH_CTRL = new Set(["p", "s", "f", "g", "r", "u", "j", "h", "o", "n", "t", "w", "+", "-", "=", "0"]);
const BLOCKED_KEYS = new Set(["F3", "F5", "F7", "BrowserBack", "BrowserForward", "BrowserRefresh"]);

/** Whether a right click there should keep the system's own menu. */
export function keepsMenu(target: EventTarget | null, selection: string): boolean {
  const el = target as { closest?: (sel: string) => unknown } | null;
  if (typeof el?.closest === "function" && el.closest("input, textarea, [contenteditable=''], [contenteditable='true']")) return true;
  return selection.trim().length > 0;
}

/** Whether a key press is a browser shortcut to swallow. */
export function isBrowserKey(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "altKey">): boolean {
  if (BLOCKED_KEYS.has(e.key)) return true;
  if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) return true;
  return (e.ctrlKey || e.metaKey) && BLOCKED_WITH_CTRL.has(e.key.toLowerCase());
}

export function behaveLikeAnApp(): void {
  window.addEventListener("contextmenu", (e) => {
    if (!keepsMenu(e.target, window.getSelection()?.toString() ?? "")) e.preventDefault();
  });
  window.addEventListener(
    "keydown",
    (e) => {
      if (isBrowserKey(e)) e.preventDefault();
    },
    true,
  );
  // Ctrl + wheel would zoom the page.
  window.addEventListener(
    "wheel",
    (e) => {
      if (e.ctrlKey) e.preventDefault();
    },
    { passive: false },
  );
}
