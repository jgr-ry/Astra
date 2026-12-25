// iPhone Shortcuts → the island (crates/astra-app/src/shortcuts.rs): what a
// Shortcut sent (`astra://shortcut`) — a note to copy, a link to open, or
// text already put on the PC's clipboard.
//
// In a plain browser `?shortcut` fakes a note; `?shortcut=link`, `?shortcut=clipboard`,
// and «Abrir en el PC»: `?shortcut=handoff` (a link), `?shortcut=handofftext` (cut text).
//
// «Mandar al PC» (crates/astra-app/src/upload.rs, `astra://iphone-files`): files
// from the iPhone's share sheet, on the same card (kind "files"), with Abrir,
// «Mostrar en la carpeta» and drag-out (the Files page's own commands: the files
// are on its list, tagged «Del iPhone»). Files that land close together share
// one card. Preview: `?shortcut=files` (one photo), `?shortcut=files3` (three),
// `?shortcut=program` (a program: never opened from here).

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { filesBridge, IS_TAURI, on, shortcutsBridge, type IphoneFiles, type LandedFile, type ShortcutPush } from "../shared/bridge";

export interface ShortcutStore {
  pushed: Accessor<ShortcutPush | null>;
  clear(): void;
  copy(): Promise<boolean>;
  open(): Promise<boolean>;
  /** «Mandar al PC»: opens a file (or shows it in its folder: always for programs). */
  openFile(f: LandedFile, reveal: boolean): Promise<boolean>;
  /** Drags a file out to another app (call with the button down). */
  drag(f: LandedFile): void;
}

/** The card for files from the iPhone, as the store keeps it. */
export function filesPush(p: IphoneFiles): ShortcutPush {
  return { id: p.id, kind: "files", value: "", files: p.files, count: p.count, drag: p.drag };
}

/** The card's title: «Del iPhone» for one file, «3 archivos del iPhone» for more. */
export function filesTitleKey(count: number): "filesOne" | "filesMany" {
  return count > 1 ? "filesMany" : "filesOne";
}

/** The files a card shows as chips (the rest: «y N más»). */
export const CARD_CHIPS = 4;
export function chips(files: LandedFile[], count: number): { shown: LandedFile[]; more: number } {
  const shown = files.slice(-CARD_CHIPS);
  return { shown, more: Math.max(0, count - shown.length) };
}

/** A grey-blue square standing in for a photo's thumbnail in the preview. */
const SWATCH = (hue: number) =>
  `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${hue},70%,62%)"/><stop offset="1" stop-color="hsl(${hue + 40},65%,38%)"/></linearGradient></defs><rect width="40" height="40" fill="url(#g)"/><circle cx="28" cy="12" r="5" fill="#fff" opacity=".8"/><path d="M0 34l12-12 9 9 7-6 12 11v4H0z" fill="#000" opacity=".25"/></svg>`)}`;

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
    case "handoff":
      return { id: "h", kind: "link", value: "https://www.elpais.com/tecnologia/2026-12-06/la-isla-dinamica-llega-al-pc.html", handoff: true };
    case "files":
      return filesPush({
        id: "f1",
        count: 1,
        drag: true,
        files: [{ path: "C:/Users/me/Downloads/ASTRA del iPhone/IMG_1234.HEIC", name: "IMG_1234.HEIC", size: 2_410_000, kind: "image", program: false, thumb: SWATCH(200) }],
      });
    case "files3":
      return filesPush({
        id: "f3",
        count: 3,
        drag: true,
        files: [
          { path: "C:/Users/me/Downloads/ASTRA del iPhone/IMG_1235.HEIC", name: "IMG_1235.HEIC", size: 2_100_000, kind: "image", program: false, thumb: SWATCH(20) },
          { path: "C:/Users/me/Downloads/ASTRA del iPhone/IMG_1236.MOV", name: "IMG_1236.MOV", size: 48_300_000, kind: "video", program: false, thumb: null },
          { path: "C:/Users/me/Downloads/ASTRA del iPhone/Factura diciembre.pdf", name: "Factura diciembre.pdf", size: 182_000, kind: "pdf", program: false, thumb: null },
        ],
      });
    case "program":
      return filesPush({
        id: "fp",
        count: 1,
        drag: true,
        files: [{ path: "C:/Users/me/Downloads/ASTRA del iPhone/instalar.bat", name: "instalar.bat", size: 1_200, kind: "program", program: true, thumb: null }],
      });
    case "handofftext":
      return { id: "ht", kind: "text", value: "Receta de la abuela: 4 huevos, 200 g de azúcar, 250 g de harina, un sobre de levadura, la ralladura de un limón y un vaso de aceite suave. Batir los huevos con el azúcar hasta que blanqueen…", handoff: true, cut: true };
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
  const offFiles = on<IphoneFiles>("astra://iphone-files", (p) => {
    setPushed(filesPush(p));
    onPush();
  });
  onCleanup(() => void offFiles.then((f) => f()));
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
    async openFile(f, reveal) {
      if (!IS_TAURI) return true;
      return (await filesBridge.open(f.path, reveal || f.program)).ok;
    },
    drag(f) {
      if (IS_TAURI) void filesBridge.drag([f.path], false);
    },
  };
}
