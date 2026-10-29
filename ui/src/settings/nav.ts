// Moving between Settings pages from inside a page (a row that says "this is
// now in Accessibility"): the sidebar listens (Settings.tsx).

const EVENT = "astra:settings-page";

export function goToPage(page: string): void {
  window.dispatchEvent(new CustomEvent<string>(EVENT, { detail: page }));
}

export function onGoToPage(handler: (page: string) => void): () => void {
  const listener = (e: Event) => handler((e as CustomEvent<string>).detail);
  window.addEventListener(EVENT, listener);
  return () => window.removeEventListener(EVENT, listener);
}
