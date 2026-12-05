// iPhone Shortcuts → the island (crates/astra-app/src/shortcuts.rs): what a
// Shortcut sent (`astra://shortcut`) — a note to copy, a link to open, or
// text already put on the PC's clipboard.
//
// In a plain browser `?shortcut` fakes a note; `?shortcut=link`, `?shortcut=clipboard`.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, on, shortcutsBridge, type ShortcutPush } from "../shared/bridge";

export interface ShortcutStore {
  pushed: Accessor<ShortcutPush | null>;
  clear(): void;
  copy(): Promise<boolean>;
  open(): Promise<boolean>;
}

/** The host of a link, to show it plainly ("youtube.com"). */
export function hostOf(link: string): string {
  const m = /^https?:\/\/([^/?#]+)/i.exec(link);
  return (m?.[1] ?? link).replace(/^www\./i, "");
}

/** A token shown without giving it away (Settings): its start and end. */
export function maskToken(t: string | null): string {
  if (!t) return "—";
  return t.length <= 10 ? "•".repeat(t.length) : `${t.slice(0, 4)}••••••••${t.slice(-4)}`;
}

export function samplePush(kind: string | null): ShortcutPush | null {
  switch (kind) {
    case null:
      return null;
    case "link":
      return { id: "l", kind: "link", value: "https://www.youtube.com/watch?v=dQw4w9WgXcQ" };
    case "clipboard":
      return { id: "c", kind: "clipboard", value: "Calle Mayor 12, 2.º B" };
    default:
      return { id: "t", kind: "text", value: "Comprar pan y leche al volver. Llamar al fontanero a las 19:00 por lo de la caldera." };
  }
}

export function createShortcutStore(onPush: () => void): ShortcutStore {
  const [pushed, setPushed] = createSignal<ShortcutPush | null>(null);
  const off = on<ShortcutPush>("astra://shortcut", (p) => {
    setPushed(p);
    onPush();
  });
  onCleanup(() => void off.then((f) => f()));
  if (!IS_TAURI) {
    const q = new URLSearchParams(location.search);
    const fake = q.has("shortcut") ? samplePush(q.get("shortcut") || "text") : null;
    if (fake) {
      setPushed(fake);
      queueMicrotask(onPush);
    }
  }
  return {
    pushed,
    clear: () => setPushed(null),
    async copy() {
      const p = pushed();
      if (!p) return false;
      if (!IS_TAURI) return true;
      return (await shortcutsBridge.copy(p.id)).ok;
    },
    async open() {
      const p = pushed();
      if (!p || p.kind !== "link") return false;
      if (!IS_TAURI) return true;
      return (await shortcutsBridge.open(p.id)).ok;
    },
  };
}
