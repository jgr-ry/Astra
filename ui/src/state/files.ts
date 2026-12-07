// The Files page (ADR 0015): screenshots, downloads, files from the phone and
// the iPhone's photos (iCloud for Windows) as Rust finds them (`astra://files`).

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { filesBridge, IS_TAURI, on, type FilesPayload, type RecentFile } from "../shared/bridge";

export interface FilesStore {
  items: Accessor<RecentFile[]>;
  thumb(path: string): string | null;
  /** What just arrived (cleared when the drop closes). */
  arrived: Accessor<RecentFile | null>;
  clearArrived(): void;
  ocr: Accessor<boolean>;
  /** Files can be dragged out to other apps here. */
  canDrag: Accessor<boolean>;
  open(f: RecentFile, reveal: boolean): Promise<boolean>;
  forget(f: RecentFile): void;
  /** Reads a picture's text onto the clipboard: the text, or an error code. */
  text(f: RecentFile): Promise<{ ok: true; text: string } | { ok: false; error: string }>;
  drag(f: RecentFile): void;
}

/**
 * The thumbnails to keep: the new ones over those already had (Rust sends only
 * the newest pictures'), for the files still listed. Without the pruning every
 * picture ever shown stayed in memory for as long as ASTRA ran.
 */
export function keepThumbs(had: Record<string, string>, incoming: Record<string, string>, items: { path: string }[]): Record<string, string> {
  const out: Record<string, string> = {};
  for (const { path } of items) {
    const t = incoming[path] ?? had[path];
    if (t !== undefined) out[path] = t;
  }
  return out;
}

export function createFilesStore(onArrival: (f: RecentFile) => void): FilesStore {
  const [items, setItems] = createSignal<RecentFile[]>([]);
  const [thumbs, setThumbs] = createSignal<Record<string, string>>({});
  const [arrived, setArrived] = createSignal<RecentFile | null>(null);
  const [ocr, setOcr] = createSignal(false);
  const [drag, setDrag] = createSignal(false);
  const apply = (p: FilesPayload | null) => {
    if (!p) return;
    setItems(p.items);
    setThumbs((t) => keepThumbs(t, p.thumbs, p.items));
    setOcr(p.ocr);
    setDrag(p.drag);
    if (p.arrived) {
      setArrived(p.arrived);
      onArrival(p.arrived);
    }
  };
  const unlisten = on<FilesPayload>("astra://files", apply);
  void filesBridge.list().then(apply);
  onCleanup(() => void unlisten.then((f) => f()));
  if (!IS_TAURI && new URLSearchParams(location.search).has("files")) {
    const now = Date.now();
    // `?files=iphone`: a photo from the iPhone just arrived (its alert on).
    const iphone: RecentFile = { path: "C:/Users/me/Pictures/iCloud Photos/Photos/IMG_4821.HEIC", name: "IMG_4821.HEIC", size: 1_840_000, source: "iphone", at: now - 8_000, image: true, program: false };
    apply({
      arrived: new URLSearchParams(location.search).get("files") === "iphone" ? iphone : null,
      items: [
        iphone,
        { path: "C:/Users/me/Pictures/Screenshots/Captura 2026-10-08.png", name: "Captura de pantalla 2026-10-08 153012.png", size: 284_000, source: "screenshot", at: now - 30_000, image: true, program: false },
        { path: "C:/Users/me/Pictures/iCloud Photos/Photos/IMG_4820.PNG", name: "IMG_4820.PNG", size: 912_000, source: "iphone", at: now - 240_000, image: true, program: false },
        { path: "C:/Users/me/Downloads/factura-octubre.pdf", name: "factura-octubre.pdf", size: 92_000, source: "download", at: now - 600_000, image: false, program: false },
        { path: "C:/Users/me/Downloads/setup.exe", name: "setup.exe", size: 48_000_000, source: "download", at: now - 7_200_000, image: false, program: true },
      ],
      thumbs: {},
      ocr: true,
      drag: true,
    });
  }
  return {
    items,
    thumb: (path) => thumbs()[path] ?? null,
    arrived,
    clearArrived: () => setArrived(null),
    ocr,
    canDrag: drag,
    async open(f, reveal) {
      return (await filesBridge.open(f.path, reveal)).ok;
    },
    forget(f) {
      setItems((l) => l.filter((x) => x.path !== f.path));
      void filesBridge.forget(f.path);
    },
    async text(f) {
      const r = await filesBridge.text(f.path);
      return r.ok ? { ok: true, text: r.value } : { ok: false, error: r.error };
    },
    drag(f) {
      void filesBridge.drag(f.path);
    },
  };
}
