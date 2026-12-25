// The Files page (ADR 0015, 0026): what arrives, what is in the user's
// folders, the tray and the pins, as Rust finds them (`astra://files`), and
// what can be done with them. Pictures are asked for as they come into view.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { filesBridge, IS_TAURI, on, type FileDone, type FileEntry, type FilePlace, type FilesPayload, type RecentFile } from "../shared/bridge";
import { createFilesPreview } from "./filesPreview";

export type Result<T> = { ok: true; value: T } | { ok: false; error: string };

export interface FilesStore {
  /** What arrived while ASTRA watched. */
  items: Accessor<RecentFile[]>;
  /** Everything the page shows (null until the first answer). */
  shown: Accessor<FilesPayload | null>;
  thumb(path: string): string | null;
  /** This file is in view: its picture is asked for, once. */
  want(f: { path: string; at: number }): void;
  /** What just arrived (cleared when the drop closes). */
  arrived: Accessor<RecentFile | null>;
  clearArrived(): void;
  ocr: Accessor<boolean>;
  /** Files can be dragged out to other apps here. */
  canDrag: Accessor<boolean>;
  /** Looks at the folders again (the page opened). */
  refresh(): void;
  inTray(path: string): boolean;
  pinned(path: string): boolean;
  open(path: string, reveal: boolean): Promise<Result<void>>;
  openWith(path: string): Promise<Result<void>>;
  browse(path: string): Promise<Result<FileEntry[]>>;
  search(text: string): Promise<Result<{ found: FileEntry[]; complete: boolean }>>;
  keep(place: FilePlace, paths: string[], on: boolean): Promise<Result<number>>;
  pinFolder(): Promise<Result<boolean>>;
  copy(paths: string[]): Promise<Result<number>>;
  copyPath(paths: string[]): Promise<Result<void>>;
  rename(path: string, stem: string): Promise<Result<FileDone>>;
  move(paths: string[], to: string | null): Promise<Result<FileDone>>;
  trash(paths: string[]): Promise<Result<FileDone>>;
  undo(): Promise<Result<FileDone>>;
  zip(paths: string[]): Promise<Result<FileDone>>;
  unzip(path: string): Promise<Result<FileDone>>;
  cancel(): void;
  give(path: string): Promise<Result<void>>;
  text(path: string): Promise<Result<string>>;
  drag(paths: string[], tray?: boolean): void;
}

/** Pictures kept at most: the ones seen last (a long afternoon of folders). */
export const MAX_THUMBS = 300;

/** The pictures kept, with new ones added last and the oldest gone past the limit. */
export function keepThumbs(had: Record<string, string>, incoming: Record<string, string>, max = MAX_THUMBS): Record<string, string> {
  const out = { ...had };
  for (const [path, t] of Object.entries(incoming)) {
    delete out[path];
    out[path] = t;
  }
  const keys = Object.keys(out);
  for (const k of keys.slice(0, Math.max(0, keys.length - max))) delete out[k];
  return out;
}

export function createFilesStore(onArrival: (f: RecentFile) => void): FilesStore {
  const [shown, setShown] = createSignal<FilesPayload | null>(null);
  const [thumbs, setThumbs] = createSignal<Record<string, string>>({});
  const [arrived, setArrived] = createSignal<RecentFile | null>(null);
  const apply = (p: FilesPayload | null) => {
    if (!p) return;
    setShown(p);
    setThumbs((t) => keepThumbs(t, p.thumbs));
    if (p.arrived) {
      setArrived(p.arrived);
      onArrival(p.arrived);
    }
  };
  // In a plain browser there are only the preview's invented files.
  const fake = !IS_TAURI && new URLSearchParams(location.search).has("files") ? createFilesPreview(apply) : null;
  const refresh = () => void (fake ? fake.list() : filesBridge.list()).then(apply);
  const offs = [on<FilesPayload>("astra://files", apply), on<unknown>("astra://files-changed", () => seen && refresh())];
  // Until the page is opened, only what arrives matters: a change in a folder
  // is read when there is someone to see it.
  let seen = false;
  if (!fake) refresh();
  onCleanup(() => offs.forEach((o) => void o.then((f) => f())));

  // Asked once for each file as it is now (another file of that name later is another).
  const asked = new Set<string>();
  const has = (list: FileEntry[] | undefined, path: string) => list?.some((f) => f.path === path) ?? false;
  return {
    items: () => shown()?.items ?? [],
    shown,
    thumb: (path) => thumbs()[path] ?? null,
    want({ path, at }) {
      const key = `${at} ${path}`;
      if (asked.has(key)) return;
      if (asked.size > 4 * MAX_THUMBS) asked.clear();
      asked.add(key);
      void Promise.resolve(fake ? fake.thumb(path) : filesBridge.thumb(path)).then((t) => t && setThumbs((had) => keepThumbs(had, { [path]: t })));
    },
    arrived,
    clearArrived: () => setArrived(null),
    ocr: () => shown()?.ocr ?? false,
    canDrag: () => shown()?.drag ?? false,
    refresh() {
      seen = true;
      if (!fake) refresh();
    },
    inTray: (path) => has(shown()?.tray, path),
    pinned: (path) => has(shown()?.pins, path),
    open: (path, reveal) => (fake ? fake.open(path, reveal) : filesBridge.open(path, reveal)),
    openWith: (path) => (fake ? fake.openWith(path) : filesBridge.openWith(path)),
    browse: (path) => (fake ? fake.browse(path) : filesBridge.browse(path)),
    search: (text) => (fake ? fake.search(text) : filesBridge.search(text)),
    keep: (place, paths, on) => (fake ? fake.keep(place, paths, on) : filesBridge.keep(place, paths, on)),
    pinFolder: () => (fake ? fake.pinFolder() : filesBridge.pinFolder()),
    copy: (paths) => (fake ? fake.copy(paths) : filesBridge.copy(paths)),
    copyPath: (paths) => (fake ? fake.copyPath(paths) : filesBridge.copyPath(paths)),
    rename: (path, stem) => (fake ? fake.rename(path, stem) : filesBridge.rename(path, stem)),
    move: (paths, to) => (fake ? fake.move(paths, to) : filesBridge.move(paths, to)),
    trash: (paths) => (fake ? fake.trash(paths) : filesBridge.trash(paths)),
    undo: () => (fake ? fake.undo() : filesBridge.undo()),
    zip: (paths) => (fake ? fake.zip(paths) : filesBridge.zip(paths)),
    unzip: (path) => (fake ? fake.unzip(path) : filesBridge.unzip(path)),
    cancel: () => void (fake ? fake.cancel() : filesBridge.cancel()),
    give: (path) => (fake ? fake.give(path) : filesBridge.give(path)),
    text: (path) => (fake ? fake.text(path) : filesBridge.text(path)),
    drag: (paths, tray = false) => void (fake ? fake.drag(paths, tray) : filesBridge.drag(paths, tray)),
  };
}
