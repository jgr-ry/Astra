// The Files page in a plain browser (`?files`): invented files that can be
// chosen, renamed, moved and undone in memory, so the whole page is tried
// without touching a real one. `?files=empty|loading|iphone|download`.

import type { EntryKind, FileDone, FileEntry, FilePlace, FilesPayload, RecentFile } from "../shared/bridge";
import { splitName } from "../panel/library";

type Answer<T> = Promise<{ ok: true; value: T } | { ok: false; error: string }>;

const HOUR = 3_600_000;
const DAY = 24 * HOUR;

function picture(a: string, b: string): string {
  return `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="160" height="120"><defs><linearGradient id="g" x2="1" y2="1"><stop stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient></defs><rect width="160" height="120" fill="url(#g)"/><circle cx="118" cy="34" r="13" fill="#fff" fill-opacity=".75"/><path d="M0 120 52 58l34 38 22-22 52 46Z" fill="#000" fill-opacity=".25"/></svg>`,
  )}`;
}

const HOME = "C:\\Users\\me";

export function createFilesPreview(emit: (p: FilesPayload) => void) {
  const mode = new URLSearchParams(location.search).get("files") ?? "";
  const now = Date.now();
  const make = (dir: string, name: string, kind: EntryKind, size: number, ago: number, more: Partial<FileEntry> = {}): FileEntry => ({
    path: `${dir}\\${name}`,
    name,
    folder: dir.split("\\").pop()!.replace("Downloads", "Descargas").replace("Screenshots", "Capturas"),
    dir: kind === "folder",
    size,
    at: now - ago,
    kind,
    source: null,
    image: kind === "image" && !/heic$/i.test(name),
    program: kind === "program",
    cloud: false,
    missing: false,
    ...more,
  });
  const down = `${HOME}\\Downloads`;
  const shots = `${HOME}\\Pictures\\Screenshots`;
  const work = `${HOME}\\Documents\\Proyecto Faro`;
  let files: FileEntry[] =
    mode === "empty"
      ? []
      : [
          make(shots, "Captura 2026-12-25 101512.png", "image", 284_000, 60_000, { source: "screenshot" }),
          make(down, "Factura diciembre.pdf", "document", 92_000, 9 * 60_000, { source: "download" }),
          make(work, "Presupuesto cocina.xlsx", "document", 48_000, 35 * 60_000),
          make(down, "fotos-excursion.zip", "archive", 38_400_000, HOUR, { source: "download" }),
          make(down, "instalador-editor.exe", "program", 88_000_000, DAY, { source: "download" }),
          make(work, "Plano del salón.png", "image", 1_900_000, DAY + HOUR),
          make(work, "Vídeo de la obra.mp4", "video", 214_000_000, DAY + 2 * HOUR),
          make(down, "Entradas museo.pdf", "document", 310_000, 3 * DAY),
          make(work, "Contrato firmado.pdf", "document", 640_000, 4 * DAY, { cloud: true }),
          make(shots, "Captura 2026-12-20 184003.png", "image", 512_000, 5 * DAY, { source: "screenshot" }),
          make(down, "nota de voz.m4a", "audio", 2_100_000, 33 * DAY),
        ];
  let tray: FileEntry[] =
    mode === "empty" || mode === "bare"
      ? []
      : [files[1]!, files[5]!, make(work, "Lista de materiales.docx", "document", 31_000, 2 * HOUR), make(work, "Boceto antiguo.pdf", "document", 0, DAY, { missing: true })];
  let pins: FileEntry[] =
    mode === "empty" ? [] : [make(`${HOME}\\Documents`, "Proyecto Faro", "folder", 0, 9 * DAY), make(`${HOME}\\Documents`, "Facturas", "folder", 0, 20 * DAY), files[7]!];
  let used = mode !== "empty" && mode !== "bare";
  let undo: (() => void) | null = null;
  const others = [make(`${HOME}\\Documents\\Facturas`, "Factura luz noviembre.pdf", "document", 81_000, 41 * DAY), make(`${HOME}\\Documents\\Facturas`, "Factura agua octubre.pdf", "document", 77_000, 70 * DAY)];

  const ever = [...tray, ...pins, ...others];

  const wait = (ms = 60) => new Promise((r) => window.setTimeout(r, ms));
  const ok = async <T>(value: T, ms?: number): Answer<T> => (await wait(ms), { ok: true, value });
  const done = (d: Partial<FileDone>): FileDone => ({ count: 1, name: "", path: "", failed: null, left: 0, undo: false, ...d });
  const arrived: RecentFile | null =
    mode === "iphone"
      ? { path: `${HOME}\\Pictures\\iCloud Photos\\IMG_4821.HEIC`, name: "IMG_4821.HEIC", size: 1_840_000, source: "iphone", at: now, image: true, program: false }
      : mode === "download"
        ? { path: files[1]!.path, name: files[1]!.name, size: files[1]!.size, source: "download", at: now, image: false, program: false }
        : null;
  const payload = (first = false): FilesPayload => ({
    items: files.filter((f) => f.source).map((f) => ({ path: f.path, name: f.name, size: f.size, source: f.source!, at: f.at, image: f.image, program: f.program })),
    thumbs: {},
    arrived: first ? arrived : null,
    ocr: true,
    drag: true,
    files,
    tray,
    pins,
    unreachable: mode === "offline" ? ["Servidor"] : [],
    trayUsed: used,
    canCopy: true,
    canOpenWith: true,
  });
  const every = (change: (l: FileEntry[]) => FileEntry[]) => {
    const before = [files, tray, pins] as const;
    files = change(files);
    tray = change(tray);
    pins = change(pins);
    undo = () => ([files, tray, pins] = before);
    emit(payload());
  };
  if (mode !== "loading") window.setTimeout(() => emit(payload(true)), 0);
  return {
    list: async () => (await wait(), mode === "loading" ? new Promise<null>(() => {}) : payload()),
    open: (_path: string, _reveal: boolean) => ok(undefined),
    openWith: (_path: string) => ok(undefined),
    async thumb(path: string): Promise<string | null> {
      await wait();
      if (/captura/i.test(path)) return picture("#5e8bff", "#a15eff");
      if (/plano/i.test(path)) return picture("#ffb35c", "#ff6a88");
      if (/vídeo/i.test(path)) return picture("#2ed3a5", "#1177aa");
      return null;
    },
    browse: (path: string) => ok(/Facturas$/.test(path) ? others : [make(path, "Planos", "folder", 0, 2 * DAY), ...files.filter((f) => f.path.startsWith(path))]),
    search: (text: string) => ok({ found: /fact/i.test(text) ? others : [], complete: true }, 500),
    keep(place: FilePlace, paths: string[], on: boolean) {
      const all = [...files, ...tray, ...pins, ...ever];
      const had = place === "tray" ? tray : pins;
      const next = on ? [...had, ...paths.filter((p) => !had.some((f) => f.path === p)).flatMap((p) => all.find((f) => f.path === p) ?? [])] : had.filter((f) => !paths.includes(f.path));
      if (place === "tray") {
        tray = next;
        used = true;
      } else pins = next;
      emit(payload());
      return ok(paths.length);
    },
    pinFolder: () => ok(false),
    copy: (paths: string[]) => ok(paths.length),
    copyPath: (_paths: string[]) => ok(undefined),
    rename(path: string, stem: string) {
      if (/[\\/:*?"<>|]/.test(stem)) return Promise.resolve({ ok: false as const, error: "nameCharacter" });
      const old = path.split("\\").pop()!;
      const name = stem.trim() + splitName(old)[1];
      const to = path.slice(0, -old.length) + name;
      every((l) => l.map((f) => (f.path === path ? { ...f, path: to, name } : f)));
      return ok(done({ name, path: to, undo: true }));
    },
    move(paths: string[], to: string | null) {
      if (to === null) return ok(done({ count: 0 }));
      const name = paths[0]!.split("\\").pop()!;
      every((l) => l.map((f) => (paths.includes(f.path) ? { ...f, path: `${to}\\${f.name}`, folder: to.split("\\").pop()! } : f)));
      return ok(done({ count: paths.length, name, undo: true }));
    },
    trash(paths: string[]) {
      const name = paths[0]!.split("\\").pop()!;
      every((l) => l.filter((f) => !paths.includes(f.path)));
      return ok(done({ count: paths.length, name, undo: true }));
    },
    undo() {
      undo?.();
      undo = null;
      emit(payload());
      return ok(done({}));
    },
    async zip(paths: string[]) {
      await wait(2500);
      const name = `${paths.length === 1 ? splitName(paths[0]!.split("\\").pop()!)[0] : "Archivos"}.zip`;
      files = [make(down, name, "archive", 900_000, 0), ...files];
      emit(payload());
      return { ok: true as const, value: done({ name, path: `${down}\\${name}` }) };
    },
    unzip: (path: string) => ok(done({ name: splitName(path.split("\\").pop()!)[0], path }), 1500),
    cancel: () => {},
    give: (_path: string) => ok(undefined),
    text: (_path: string) => ok("Hola"),
    drag: (_paths: string[], _tray: boolean) => ok(undefined),
  };
}
