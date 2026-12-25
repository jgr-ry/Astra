// The Files page (ADR 0026): a place to pass files through. The tray holds
// what was dropped on the island until it is dragged out where it is needed;
// below it, the latest from the folders the user chose, by day, with a search
// that reaches further. A click opens, a drag takes it out; everything else is
// in one sheet (⋯, the right button) and, with several chosen, one bar.
//
// Programs are only shown in their folder, never opened from here. Nothing is
// deleted for good (Recycle Bin, with «Deshacer») and nothing is replaced:
// Rust sees to that (crates/astra-app/src/library.rs).

import { createEffect, createMemo, createSignal, For, Match, on, onCleanup, onMount, Show, Switch, type Accessor, type JSX } from "solid-js";
import type { FileDone, FileEntry, RecentFile } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { keyboard } from "../../shared/keyboard";
import type { FilesStore, Result } from "../../state/files";
import { actionsFor, byDay, extend, filtersFor, matches, NOTHING, splitName, still, toggle, type Action, type Can, type Day, type Filter, type Selection } from "../library";
import type { ViewSpec } from "../Panel";
import "./files.css";

const WIDTH = 480;
const HEIGHT = 432;
/** Below this many characters only what is on the page is filtered. */
const SEARCH_FROM = 2;
const SEARCH_WAIT = 260;
/** What can be undone stays a while; the rest is read at a glance. */
const TOAST_MS = 7000;
const SHORT_TOAST_MS = 3200;

export interface FileHooks {
  /** The chat is on: "Ask the AI" sends the file there. */
  canAsk: () => boolean;
  ask: (path: string) => void;
  close: () => void;
  /** The phone is on: "Send to phone" picks a device. */
  canSend: () => boolean;
  send: (paths: string[]) => void;
  /** A part of the screen can be captured here (screenshots on, a screen ASTRA may read). */
  canSnip: () => boolean;
  snip: () => void;
  /** The screen can be recorded here (Windows, the feature on). */
  canRecord?: () => boolean;
  /** A recording is going on (the button stops it). */
  recording?: () => boolean;
  record?: () => void;
  /** «Bandeja» is on (Settings › Archivos). */
  tray: () => boolean;
  /** The folders added in Settings: places to move files to. */
  folders: () => string[];
  /** Opens Settings › Archivos. */
  settings: () => void;
}

/** What is over the list: the actions of what is chosen, a new name, where to move. */
type Sheet = { kind: "menu" | "rename" | "move"; paths: string[] } | null;

interface Toast {
  text: string;
  undo?: () => void;
  /** Something new to show in its folder. */
  show?: string;
  /** Going on: a spinner (and «Cancelar» for what can be stopped). */
  working?: boolean;
  stop?: boolean;
  bad?: boolean;
}

/** The page's own state: kept by the view, so leaving and coming back in the
 *  same opening finds it as it was, and gone when the island closes. */
function pageState() {
  const [query, setQuery] = createSignal("");
  const [filter, setFilter] = createSignal<Filter>("all");
  const [folder, setFolder] = createSignal<{ path: string; name: string }[]>([]);
  const [sel, setSel] = createSignal<Selection>(NOTHING);
  const [sheet, setSheet] = createSignal<Sheet>(null);
  const [toast, setToast] = createSignal<Toast | null>(null);
  const [typing, setTyping] = createSignal(false);
  return {
    query, setQuery, filter, setFilter, folder, setFolder, sel, setSel, sheet, setSheet, toast, setToast, typing, setTyping,
    reset() {
      setQuery("");
      setFilter("all");
      setFolder([]);
      setSel(NOTHING);
      setSheet(null);
      if (!toast()?.working) setToast(null);
    },
  };
}
type PageState = ReturnType<typeof pageState>;

export function filesView(catalog: Catalog, store: FilesStore, hooks: FileHooks, open: Accessor<boolean>): { page: ViewSpec; arrived: (seeAll: () => void) => ViewSpec; say: (error: string) => void } {
  const s = pageState();
  const act = useDo(catalog, store, hooks, s);
  return {
    // Files dropped on the island could not be kept: said on the page.
    say: (error) => act.say({ text: act.why(error), bad: true }),
    page: {
      id: "files",
      size: { width: WIDTH, height: HEIGHT },
      get stay() {
        return s.typing() || s.sheet() !== null || s.sel().paths.length > 0 || !!s.toast()?.working;
      },
      render: () => <FilesPage catalog={catalog} store={store} hooks={hooks} open={open} s={s} act={act} />,
    },
    arrived: (seeAll) => ({
      id: "fileArrived",
      get size() {
        return { width: 440, height: store.arrived()?.image ? 168 : 128 };
      },
      render: () => (
        <Arrived
          catalog={catalog}
          store={store}
          hooks={hooks}
          seeAll={seeAll}
          more={(path) => {
            s.reset();
            s.setSheet({ kind: "menu", paths: [path] });
            seeAll();
          }}
        />
      ),
    }),
  };
}

// ── Icons (24 px, drawn with a line) ────────────────────────────────────────

const ICON: Record<Action | "back" | "search" | "close" | "more" | "check" | "folder" | "record" | "snip" | "cloud" | "chooseFolder", string> = {
  open: "M9 6H6.5A1.5 1.5 0 0 0 5 7.5v10A1.5 1.5 0 0 0 6.5 19h10a1.5 1.5 0 0 0 1.5-1.5V15M13 5h6v6M19 5l-8.5 8.5",
  openWith: "M5 5h5.5v5.5H5ZM13.5 5H19v5.5h-5.5ZM5 13.5h5.5V19H5ZM16.25 13.5V19M13.5 16.25H19",
  reveal: "M3.5 8a2 2 0 0 1 2-2h3.7l2 2h7.3a2 2 0 0 1 2 2v6.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z",
  tray: "M4 13.5V17a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3.5h-4.5l-1.5 2h-4l-1.5-2ZM12 4v7M9 8.2l3 3 3-3",
  untray: "M4 13.5V17a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3.5h-4.5l-1.5 2h-4l-1.5-2ZM12 11V4M9 6.8l3-3 3 3",
  pin: "M9 4h6l-.8 5.5 3.3 3v1.5h-11v-1.5l3.3-3ZM12 14v6",
  unpin: "M9 4h6l-.8 5.5 3.3 3v1.5h-11v-1.5l3.3-3ZM12 14v6M4.5 4.5l15 15",
  copy: "M9 9h10v10H9ZM5 15V5h10",
  copyPath: "M10 13.8a3.6 3.6 0 0 0 5.3.2l2.7-2.7a3.6 3.6 0 0 0-5.1-5.1l-1.2 1.2M14 10.2a3.6 3.6 0 0 0-5.3-.2L6 12.7a3.6 3.6 0 0 0 5.1 5.1l1.2-1.2",
  rename: "M5 19h3.5L18.5 9 15 5.5 5 15.5ZM13 7.5l3.5 3.5",
  move: "M3.5 8a2 2 0 0 1 2-2h3.7l2 2h7.3a2 2 0 0 1 2 2v6.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2ZM9 13.2h6M12.8 10.8l2.4 2.4-2.4 2.4",
  zip: "M6 4h12v16H6ZM12 4v2M12 8v2M12 12v2M10.5 16h3",
  unzip: "M6 9V4h12v5M6 15v5h12v-5M12 7v9M9 13.2l3 3 3-3",
  text: "M5 8V5h14v3M12 5v14M9 19h6",
  ask: "M12 4.5l1.7 4.8 4.8 1.7-4.8 1.7L12 17.5l-1.7-4.8L5.5 11l4.8-1.7Z",
  send: "M8.5 3.5h7A1.5 1.5 0 0 1 17 5v14a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 7 19V5a1.5 1.5 0 0 1 1.5-1.5ZM12 15V8.5M9.7 10.8 12 8.5l2.3 2.3",
  trash: "M5 7h14M10 7V5h4v2M7 7l.8 12h8.4L17 7M10.5 10.5v5.5M13.5 10.5v5.5",
  back: "M14.5 6 8.5 12l6 6",
  search: "M10.8 5a5.8 5.8 0 1 1 0 11.6 5.8 5.8 0 0 1 0-11.6ZM15.2 15.2 19.5 19.5",
  close: "M7 7l10 10M17 7 7 17",
  more: "M6 12h.01M12 12h.01M18 12h.01",
  check: "M6.5 12.5l3.5 3.5 7.5-8",
  folder: "M3.5 8a2 2 0 0 1 2-2h3.7l2 2h7.3a2 2 0 0 1 2 2v6.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z",
  record: "M12 4.5a7.5 7.5 0 1 1 0 15 7.5 7.5 0 0 1 0-15ZM12 9.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5Z",
  snip: "M7 3.5V16a1 1 0 0 0 1 1h12.5M3.5 7H16a1 1 0 0 1 1 1v12.5",
  cloud: "M7.5 18a4 4 0 0 1-.5-8 5.2 5.2 0 0 1 10-.5 4.3 4.3 0 0 1-.5 8.5Z",
  chooseFolder: "M3.5 8a2 2 0 0 1 2-2h3.7l2 2h7.3a2 2 0 0 1 2 2v6.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2ZM12 11v5M9.5 13.5h5",
};

function Icon(props: { of: keyof typeof ICON }): JSX.Element {
  return (
    <svg class="fl-svg" viewBox="0 0 24 24" aria-hidden="true" data-dots={props.of === "more" ? "" : undefined}>
      <path d={ICON[props.of]} />
    </svg>
  );
}

const EXT = (name: string) => splitName(name)[1].slice(1, 5).toUpperCase();

/** A small picture of the file: its thumbnail (asked for when it comes into
 *  view), or its extension on a tile of its kind's colour. */
function Preview(props: { store: FilesStore; f: Pick<FileEntry, "path" | "name" | "at"> & Partial<FileEntry>; big?: boolean }): JSX.Element {
  let el!: HTMLSpanElement;
  onMount(() => {
    if (props.f.missing || props.f.dir) return;
    const seen = new IntersectionObserver((e) => {
      if (!e.some((x) => x.isIntersecting)) return;
      seen.disconnect();
      props.store.want(props.f);
    });
    seen.observe(el);
    onCleanup(() => seen.disconnect());
  });
  return (
    <span ref={el} class="fl-preview" classList={{ "fl-big": !!props.big }} data-kind={props.f.kind ?? (props.f.image ? "image" : "other")} aria-hidden="true">
      <Show when={!props.f.dir && props.store.thumb(props.f.path)} fallback={<Show when={props.f.dir} fallback={<span class="fl-ext">{EXT(props.f.name) || "—"}</span>}><Icon of="folder" /></Show>}>
        {(src) => <img src={src()} alt="" draggable={false} />}
      </Show>
    </span>
  );
}

const KNOWN_ERRORS = ["noText", "noLanguage", "tooBig", "gone", "locked", "noBin", "binSmall", "taken", "cloud", "noSpace", "password", "broken", "busy", "full", "same", "unreachable", "clipboard", "nameEmpty", "nameCharacter", "nameReserved", "nameLong", "tooMany"];

/** What the actions do, and how it is told. */
function useDo(catalog: Catalog, store: FilesStore, hooks: FileHooks, s: Pick<PageState, "setSheet" | "setSel" | "toast" | "setToast">) {
  const t = (k: string, a?: Record<string, string | number>) => catalog.t(`files.${k}`, a);
  let timer = 0;
  const say = (toast: Toast) => {
    window.clearTimeout(timer);
    s.setToast(toast);
    if (!toast.working) timer = window.setTimeout(() => s.setToast((now) => (now === toast ? null : now)), toast.undo || toast.show || toast.bad ? TOAST_MS : SHORT_TOAST_MS);
  };
  const why = (code: string) => t(`error.${KNOWN_ERRORS.includes(code) ? code : "other"}`);
  const bad = (code: string) => say({ text: why(code), bad: true });
  const plain = (r: Result<unknown>, text: string) => (r.ok ? say({ text }) : bad(r.error));
  /** What became of several files: how many, and why the rest stayed. */
  const told = (key: string, r: Result<FileDone>) => {
    if (!r.ok) return bad(r.error);
    const d = r.value;
    if (d.count === 0) return d.failed ? bad(d.failed) : s.setToast(null);
    const text = t(`did.${key}`, { count: d.count, name: d.name });
    say({ text: d.failed ? `${text} · ${t("left", { count: d.left })}: ${why(d.failed)}` : text, undo: d.undo ? () => void undoLast() : undefined, bad: !!d.failed });
  };
  /** The last trip to the bin, move or new name (Rust keeps it). */
  const undoLast = async () => {
    const r = await store.undo();
    if (!r.ok) bad(r.error);
    else if (r.value.failed) bad(r.value.failed);
    else say({ text: t("undone") });
  };
  const done = () => {
    s.setSheet(null);
    s.setSel(NOTHING);
  };
  return {
    t,
    say,
    why,
    async open(f: { path: string; program: boolean }, reveal: boolean) {
      const r = await store.open(f.path, reveal || f.program);
      if (r.ok) hooks.close();
      else bad(r.error === "gone" || r.error === "notFound" ? "gone" : "other");
    },
    async rename(path: string, stem: string): Promise<string | null> {
      const r = await store.rename(path, stem);
      if (!r.ok) return why(r.error);
      done();
      if (r.value.undo) told("rename", r);
      return null;
    },
    async move(paths: string[], to: string | null) {
      done();
      told("move", await store.move(paths, to));
    },
    async run(a: Action, files: FileEntry[]) {
      const paths = files.map((f) => f.path);
      const one = files[0];
      if (!one) return;
      if (a === "rename" || a === "move") return void s.setSheet({ kind: a, paths });
      const count = paths.length;
      switch (a) {
        case "open":
        case "reveal":
          done();
          return this.open(one, a === "reveal");
        case "openWith": {
          done();
          const r = await store.openWith(one.path);
          return r.ok ? hooks.close() : bad(r.error);
        }
        case "tray":
        case "untray":
        case "pin":
        case "unpin": {
          done();
          const place = a === "tray" || a === "untray" ? "tray" : "pins";
          const on = a === "tray" || a === "pin";
          const r = await store.keep(place, paths, on);
          if (!r.ok) return bad(r.error);
          // Taken off by mistake (the whole tray at once): back with one click.
          const back = files.filter((f) => !f.missing).map((f) => f.path);
          const undo = on || back.length === 0 ? undefined : () => void store.keep(place, back, true).then((x) => (x.ok ? say({ text: t("undone") }) : bad(x.error)));
          return say({ text: t(`did.${a}`, { count, name: one.name }), undo });
        }
        case "copy":
          done();
          return plain(await store.copy(paths), t("did.copy", { count, name: one.name }));
        case "copyPath":
          done();
          return plain(await store.copyPath(paths), t("did.copyPath", { count }));
        case "zip":
        case "unzip": {
          done();
          say({ text: t(a === "zip" ? "zipping" : "unzipping"), working: true, stop: true });
          const r = await (a === "zip" ? store.zip(paths) : store.unzip(one.path));
          if (r.ok) say({ text: t(`did.${a}`, { name: r.value.name }), show: r.value.path });
          else if (r.error === "cancelled") s.setToast(null);
          else bad(r.error);
          return;
        }
        case "text": {
          done();
          say({ text: t("reading"), working: true });
          const r = await store.text(one.path);
          return r.ok ? say({ text: t("copied", { count: r.value.length }) }) : bad(r.error);
        }
        case "ask": {
          done();
          const r = await store.give(one.path);
          return r.ok ? hooks.ask(one.path) : bad(r.error);
        }
        case "send":
          done();
          return hooks.send(paths);
        case "trash":
          done();
          return told("trash", await store.trash(paths));
      }
    },
  };
}
type Do = ReturnType<typeof useDo>;

/** The system's own drag, as from Explorer (it lands in any app). */
function dragOut(store: FilesStore, paths: () => string[], tray = false) {
  return (e: DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const p = paths();
    if (p.length > 0) store.drag(p, tray);
  };
}

function FilesPage(props: { catalog: Catalog; store: FilesStore; hooks: FileHooks; open: Accessor<boolean>; s: PageState; act: Do }): JSX.Element {
  const { store, hooks, s, act } = props;
  const t = act.t;
  let root!: HTMLDivElement;
  let search!: HTMLInputElement;
  const kb = keyboard.owner("files");
  const take = () => !kb.held() && kb.claim();
  const give = () => {
    kb.release();
    s.setTyping(false);
  };
  onMount(() => store.refresh());
  createEffect(
    on(props.open, (o) => {
      if (o) return;
      give();
      s.reset();
    }),
  );
  onCleanup(give);

  // ── What is listed ──
  const [now, setNow] = createSignal(Date.now());
  createEffect(on(store.shown, () => setNow(Date.now())));
  const [inside, setInside] = createSignal<FileEntry[] | null>(null);
  const [insideError, setInsideError] = createSignal<string | null>(null);
  const here = () => s.folder()[s.folder().length - 1] ?? null;
  const look = async (path: string, again = false) => {
    if (!again) setInside(null);
    setInsideError(null);
    const r = await store.browse(path);
    if (here()?.path !== path) return;
    if (r.ok) setInside(r.value);
    else setInsideError(act.why(r.error === "gone" ? "gone" : "unreachable"));
  };
  createEffect(on(() => here()?.path, (path) => path && void look(path)));
  // Something was moved, renamed or deleted: the folder looked into is read again.
  createEffect(on(store.shown, () => here() && void look(here()!.path, true), { defer: true }));

  const files = () => store.shown()?.files ?? [];
  const pins = () => store.shown()?.pins ?? [];
  const tray = () => (hooks.tray() ? (store.shown()?.tray ?? []) : []);
  const filters = createMemo(() => filtersFor(files()));
  // The last file of a kind went: back to everything.
  const filter = () => (filters().includes(s.filter()) ? s.filter() : "all");
  const typed = () => s.query().trim();
  const base = () => (here() ? (inside() ?? []) : filter() === "pins" ? pins() : filter() === "all" ? files() : files().filter((f) => f.kind === filter()));
  const listed = createMemo(() => {
    const q = typed();
    // A search on the page looks at everything it knows, whatever the filter.
    if (!q) return base();
    const seen = new Set<string>();
    return (here() ? base() : [...tray(), ...pins(), ...files()]).filter((f) => !seen.has(f.path) && !!seen.add(f.path) && matches(f, q));
  });

  // ── The search in the user's folders ──
  const [found, setFound] = createSignal<{ files: FileEntry[]; complete: boolean } | null>(null);
  const [looking, setLooking] = createSignal(false);
  let turn = 0;
  createEffect(
    on(typed, (q) => {
      const mine = ++turn;
      setFound(null);
      const far = q.length >= SEARCH_FROM && !here();
      setLooking(far);
      if (!far) return;
      const timer = window.setTimeout(async () => {
        const r = await store.search(q);
        if (mine !== turn) return;
        setLooking(false);
        setFound(r.ok ? { files: r.value.found, complete: r.value.complete } : { files: [], complete: false });
      }, SEARCH_WAIT);
      onCleanup(() => window.clearTimeout(timer));
    }),
  );
  const far = createMemo(() => {
    const near = new Set(listed().map((f) => f.path));
    return (found()?.files ?? []).filter((f) => !near.has(f.path));
  });

  const dayLabel = (d: Day): string => {
    if (d === "today" || d === "yesterday" || d === "week") return t(`day.${d}`);
    const [y, m] = d.split("-").map(Number) as [number, number];
    const same = y === new Date(now()).getFullYear();
    return props.catalog.date(new Date(y, m, 1), same ? { month: "long" } : { month: "long", year: "numeric" });
  };
  const groups = createMemo<{ label: string | null; files: FileEntry[] }[]>(() => {
    if (typed() || here() || filter() === "pins") return [{ label: null, files: listed() }];
    return byDay(listed(), now()).map((g) => ({ label: dayLabel(g.day), files: g.files }));
  });
  const order = createMemo(() => [...listed(), ...far()].map((f) => f.path));
  const byPath = createMemo(() => new Map([...far(), ...listed(), ...tray(), ...pins()].map((f) => [f.path, f])));
  const entries = (paths: string[]) => paths.flatMap((p) => byPath().get(p) ?? arrivedAs(p) ?? []);
  /** What just arrived may not be in the list yet (its folder is not followed). */
  const arrivedAs = (path: string): FileEntry | null => {
    const f = store.items().find((x) => x.path === path);
    return f ? { ...f, folder: "", dir: false, kind: f.program ? "program" : f.image ? "image" : "other", cloud: false, missing: false } : null;
  };
  // What was chosen and is gone is not chosen any more.
  createEffect(on([order, tray], () => s.setSel((x) => still(x, [...order(), ...tray().map((f) => f.path)])), { defer: true }));
  const chosen = () => s.sel().paths;
  const can: Can = {
    get copy() {
      return store.shown()?.canCopy ?? false;
    },
    get openWith() {
      return store.shown()?.canOpenWith ?? false;
    },
    get ocr() {
      return store.ocr();
    },
    get chat() {
      return hooks.canAsk();
    },
    get phone() {
      return hooks.canSend();
    },
    get tray() {
      return hooks.tray();
    },
    inTray: store.inTray,
    pinned: store.pinned,
  };

  // ── Moving around ──
  const enter = (f: FileEntry) => {
    s.setQuery("");
    s.setSel(NOTHING);
    s.setFolder((l) => [...l, { path: f.path, name: f.name }]);
  };
  const back = () => {
    s.setSel(NOTHING);
    s.setFolder((l) => l.slice(0, -1));
  };
  const go = (f: FileEntry) => {
    if (f.missing) s.setSheet({ kind: "menu", paths: [f.path] });
    else if (f.dir) enter(f);
    else void act.open(f, false);
  };
  const click = (f: FileEntry, e: MouseEvent) => {
    if (e.shiftKey) s.setSel((x) => extend(x, f.path, order()));
    else if (e.ctrlKey || e.metaKey || chosen().length > 0) s.setSel((x) => toggle(x, f.path));
    else return go(f);
    take();
    s.setTyping(true);
  };
  const menu = (paths: string[]) => {
    take();
    s.setSheet({ kind: "menu", paths });
  };
  /** The files an action on this one is about: all the chosen ones if it is among them. */
  const around = (path: string) => (chosen().includes(path) ? chosen() : [path]);

  const rowOf = () => (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-path]") ?? null;
  const focusRow = (step: 1 | -1 | "first" | "last") => {
    const rows = [...root.querySelectorAll<HTMLElement>(".fl-list [data-path]")];
    if (rows.length === 0) return;
    const i = rows.indexOf(rowOf()!);
    const to = step === "first" ? 0 : step === "last" ? rows.length - 1 : i < 0 ? 0 : i + step;
    if (to < 0) return search.focus();
    const row = rows[Math.min(rows.length - 1, to)]!;
    row.querySelector<HTMLElement>(".fl-main")?.focus();
    row.scrollIntoView({ block: "nearest" });
    return row.dataset.path;
  };
  const keys = (e: KeyboardEvent) => {
    if (s.sheet()) {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        s.setSheet(null);
        root.focus();
      }
      return;
    }
    const inSearch = e.target === search;
    const path = rowOf()?.dataset.path;
    const about = path ? around(path) : chosen();
    const run = (a: Action) => {
      const list = entries(about);
      if (!actionsFor(list, can).includes(a)) return;
      e.preventDefault();
      void act.run(a, list);
    };
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === "Escape") {
      // One step back at a time; with nothing left to undo, the island's own Escape.
      if (chosen().length > 0) s.setSel(NOTHING);
      else if (s.query()) s.setQuery("");
      else if (here()) back();
      else return;
      e.preventDefault();
      e.stopPropagation();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const to = focusRow(e.key === "ArrowDown" ? 1 : -1);
      if (e.shiftKey && to) s.setSel((x) => extend(path ? { paths: x.paths.includes(path) ? x.paths : [...x.paths, path], from: x.from ?? path } : x, to, order()));
    } else if (inSearch) {
      if (e.key === "Enter" && listed().length + far().length > 0) {
        e.preventDefault();
        go([...listed(), ...far()][0]!);
      }
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      focusRow(e.key === "Home" ? "first" : "last");
    } else if (mod && e.key.toLowerCase() === "a") {
      e.preventDefault();
      s.setSel({ paths: order(), from: null });
    } else if (mod && e.key.toLowerCase() === "c") run(e.shiftKey ? "copyPath" : "copy");
    else if (mod && e.key.toLowerCase() === "z") {
      e.preventDefault();
      s.toast()?.undo?.();
    } else if (e.key === " " && path) {
      e.preventDefault();
      s.setSel((x) => toggle(x, path));
    } else if (e.key === "F2") run("rename");
    else if (e.key === "Delete") run("trash");
    else if (e.key === "Backspace" && here()) {
      e.preventDefault();
      back();
    } else if ((e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) && about.length > 0) {
      e.preventDefault();
      menu(about);
    } else if (e.key.length === 1 && !mod && !e.altKey && e.key !== " ") {
      // Typing anywhere searches.
      search.focus();
    }
  };

  const Row = (p: { f: FileEntry; far?: boolean; first: boolean }): JSX.Element => {
    const picked = () => chosen().includes(p.f.path);
    const meta = () => {
      if (p.f.missing) return t("missing");
      const from = p.f.source === "phone" || p.f.source === "iphone" || p.f.source === "recording" ? t(`source.${p.f.source}`) : p.f.folder;
      return [here() ? "" : from, p.f.dir ? "" : props.catalog.bytes(p.f.size), filter() === "pins" && !typed() && !here() ? "" : props.catalog.ago(p.f.at, now(), "short"), p.f.cloud ? t("cloud") : ""].filter(Boolean).join(" · ");
    };
    return (
      <div
        class="fl-row"
        role="listitem"
        data-path={p.f.path}
        data-picked={picked() ? "" : undefined}
        data-missing={p.f.missing ? "" : undefined}
        draggable={store.canDrag() && !p.f.missing}
        onDragStart={dragOut(store, () => around(p.f.path))}
        onContextMenu={(e) => {
          e.preventDefault();
          menu(around(p.f.path));
        }}
      >
        <button class="fl-main" tabIndex={p.first ? 0 : -1} title={p.f.name} onClick={(e) => click(p.f, e)}>
          <Preview store={store} f={p.f} />
          <span class="fl-body">
            <span class="fl-name">{p.f.name}</span>
            <span class="fl-meta">{meta()}</span>
          </span>
        </button>
        <button class="fl-check" role="checkbox" aria-checked={picked()} tabIndex={-1} aria-label={t("choose", { name: p.f.name })} onClick={(e) => (e.shiftKey ? click(p.f, e) : (s.setSel((x) => toggle(x, p.f.path)), take(), s.setTyping(true)))}>
          <Icon of="check" />
        </button>
        <span class="fl-actions">
          <Show when={hooks.tray() && !p.f.missing}>
            <button
              class="fl-icon"
              data-on={store.inTray(p.f.path) ? "" : undefined}
              aria-pressed={store.inTray(p.f.path)}
              aria-label={t(store.inTray(p.f.path) ? "do.untray" : "do.tray")}
              title={t(store.inTray(p.f.path) ? "do.untray" : "do.tray")}
              onClick={() => void act.run(store.inTray(p.f.path) ? "untray" : "tray", [p.f])}
            >
              <Icon of="tray" />
            </button>
          </Show>
          <button class="fl-icon" aria-label={t("more", { name: p.f.name })} title={t("moreShort")} onClick={() => menu(around(p.f.path))}>
            <Icon of="more" />
          </button>
        </span>
      </div>
    );
  };

  const empty = () => {
    if (typed()) return t("none.search", { text: typed() });
    if (here()) return t("none.folder");
    if (filter() === "pins") return t("none.pins");
    return t("empty");
  };
  const loading = () => (here() ? inside() === null && insideError() === null : store.shown() === null);

  return (
    <div class="fl" ref={root} tabIndex={-1} onKeyDown={keys}>
      <div class="fl-head">
        <Show when={here()}>
          {(f) => (
            <button class="fl-crumb" onClick={back} aria-label={t("backFrom", { name: f().name })} title={f().path}>
              <Icon of="back" />
              <span>{f().name}</span>
            </button>
          )}
        </Show>
        <label class="fl-search">
          <Icon of="search" />
          <input
            ref={search}
            type="text"
            value={s.query()}
            placeholder={t(here() ? "searchHere" : "search")}
            aria-label={t(here() ? "searchHere" : "search")}
            spellcheck={false}
            maxLength={120}
            onInput={(e) => s.setQuery(e.currentTarget.value)}
            onFocus={() => {
              take();
              s.setTyping(true);
            }}
            onBlur={() => !s.query() && chosen().length === 0 && s.setTyping(false)}
          />
          <Show when={s.query()}>
            <button class="fl-icon fl-clear" aria-label={t("clearSearch")} title={t("clearSearch")} onClick={() => (s.setQuery(""), search.focus())}>
              <Icon of="close" />
            </button>
          </Show>
        </label>
        <Show when={hooks.canRecord?.()}>
          <button
            class="fl-tool"
            data-recording={hooks.recording?.() ? "" : undefined}
            onClick={() => hooks.record?.()}
            aria-label={hooks.recording?.() ? t("recordStop") : t("record")}
            title={hooks.recording?.() ? t("recordStopHint") : t("recordHint")}
          >
            <Icon of="record" />
          </button>
        </Show>
        <Show when={hooks.canSnip()}>
          <button class="fl-tool" onClick={() => hooks.snip()} aria-label={t("snip")} title={t("snipHint")}>
            <Icon of="snip" />
          </button>
        </Show>
      </div>

      <Show when={!typed() && !here()}>
        <Show when={tray().length > 0} fallback={<Show when={hooks.tray() && store.shown() && !store.shown()!.trayUsed}><div class="fl-tray-hint"><Icon of="tray" />{t("tray.hint")}</div></Show>}>
          <div class="fl-tray" role="group" aria-label={t("tray.title")}>
            <button
              class="fl-stack"
              draggable={store.canDrag()}
              onDragStart={dragOut(store, () => tray().filter((f) => !f.missing).map((f) => f.path), true)}
              onClick={() => menu(tray().filter((f) => !f.missing).map((f) => f.path))}
              title={t("tray.allHint")}
              disabled={tray().every((f) => f.missing)}
            >
              <span class="fl-stack-icon" aria-hidden="true">
                <Icon of="untray" />
              </span>
              <span>{t("tray.all", { count: tray().filter((f) => !f.missing).length })}</span>
            </button>
            <div class="fl-tiles scrolls-x">
              <For each={tray()}>
                {(f) => (
                  <div
                    class="fl-tile"
                    data-path={f.path}
                    data-missing={f.missing ? "" : undefined}
                    data-picked={chosen().includes(f.path) ? "" : undefined}
                    draggable={store.canDrag() && !f.missing}
                    onDragStart={dragOut(store, () => around(f.path), true)}
                    onContextMenu={(e) => {
                      e.preventDefault();
                      menu(around(f.path));
                    }}
                  >
                    <button class="fl-main" title={f.missing ? `${f.name} — ${t("missing")}` : f.name} onClick={(e) => click(f, e)}>
                      <Preview store={store} f={f} />
                      <span class="fl-tile-name">{f.name}</span>
                    </button>
                    <button class="fl-off" aria-label={t("tray.off", { name: f.name })} title={t("do.untray")} onClick={() => void act.run("untray", [f])}>
                      <Icon of="close" />
                    </button>
                  </div>
                )}
              </For>
            </div>
            <button class="fl-icon" aria-label={t("tray.empty")} title={t("tray.empty")} onClick={() => void act.run("untray", tray())}>
              <Icon of="close" />
            </button>
          </div>
        </Show>
      </Show>

      <Show when={!here() && !typed() && (files().length > 0 || pins().length > 0)}>
        <div class="fl-filters scrolls-x" role="group" aria-label={t("filters")}>
          <For each={filters()}>
            {(k) => (
              <button class="fl-chip" aria-pressed={filter() === k} onClick={() => (s.setSel(NOTHING), s.setFilter(k))}>
                {t(`filter.${k}`)}
              </button>
            )}
          </For>
        </div>
      </Show>

      <Show when={!here() && (store.shown()?.unreachable.length ?? 0) > 0}>
        <div class="fl-away" role="status">
          {t("unreachable", { list: props.catalog.list(store.shown()!.unreachable) })}
        </div>
      </Show>

      <div class="fl-list scrolls" role="list" aria-label={t("title")} aria-busy={loading()}>
        <Switch>
          <Match when={loading()}>
            <For each={[0, 1, 2, 3]}>{(i) => <div class="fl-row fl-ghost" style={{ "--i": i }} aria-hidden="true"><span class="fl-preview" /><span class="fl-body"><i /><i /></span></div>}</For>
          </Match>
          <Match when={here() && insideError()}>
            <div class="fl-empty" role="status">{insideError()}</div>
          </Match>
          <Match when={true}>
            <For each={groups()}>
              {(g, gi) => (
                <>
                  <Show when={g.label}>
                    <div class="fl-day" role="heading" aria-level={3}>
                      {g.label}
                    </div>
                  </Show>
                  <For each={g.files}>{(f, i) => <Row f={f} first={gi() === 0 && i() === 0} />}</For>
                </>
              )}
            </For>
            <Show when={typed().length >= SEARCH_FROM && !here() && (looking() || far().length > 0)}>
              <div class="fl-day" role="heading" aria-level={3}>
                {t(looking() ? "lookingFar" : "far")}
                <Show when={looking()}>
                  <span class="fl-spin" aria-hidden="true" />
                </Show>
              </div>
            </Show>
            <For each={far()}>{(f, i) => <Row f={f} far first={listed().length === 0 && i() === 0} />}</For>
            <Show when={found() && !found()!.complete && far().length > 0}>
              <div class="fl-more-hint">{t("incomplete")}</div>
            </Show>
            <Show when={listed().length === 0 && far().length === 0 && !looking()}>
              <div class="fl-empty" role="status">
                <span>{empty()}</span>
                <Show when={!typed() && !here()}>
                  <button class="fl-btn" onClick={() => (filter() === "pins" ? void store.pinFolder().then((r) => !r.ok && act.say({ text: act.why(r.error), bad: true })) : hooks.settings())}>
                    {t(filter() === "pins" ? "pinFolder" : "chooseFolders")}
                  </button>
                </Show>
              </div>
            </Show>
            <Show when={!typed() && !here() && filter() === "pins" && pins().length > 0}>
              <button class="fl-btn fl-pin-folder" onClick={() => void store.pinFolder()}>
                {t("pinFolder")}
              </button>
            </Show>
          </Match>
        </Switch>
      </div>

      <Show when={chosen().length > 0 && !s.sheet()}>
        <div class="fl-bar" role="toolbar" aria-label={t("chosen", { count: chosen().length })}>
          <span class="fl-bar-count">{t("chosen", { count: chosen().length })}</span>
          <For each={actionsFor(entries(chosen()), can).filter((a) => BAR.includes(a))}>
            {(a) => (
              <button class="fl-icon" data-red={a === "trash" ? "" : undefined} aria-label={t(`do.${a}`)} title={t(`do.${a}`)} onClick={() => void act.run(a, entries(chosen()))}>
                <Icon of={a} />
              </button>
            )}
          </For>
          <button class="fl-icon" aria-label={t("moreShort")} title={t("moreShort")} onClick={() => menu(chosen())}>
            <Icon of="more" />
          </button>
          <button class="fl-icon" aria-label={t("chooseNone")} title={t("chooseNone")} onClick={() => s.setSel(NOTHING)}>
            <Icon of="close" />
          </button>
        </div>
      </Show>

      <Show when={chosen().length === 0 && !s.sheet() && s.toast()}>
        {(x) => (
          <div class="fl-toast" role="status" data-bad={x().bad ? "" : undefined}>
            <Show when={x().working}>
              <span class="fl-spin" aria-hidden="true" />
            </Show>
            <span class="fl-toast-text" title={x().text}>
              {x().text}
            </span>
            <Show when={x().undo}>
              <button class="fl-link" onClick={() => x().undo?.()}>
                {t("undo")}
              </button>
            </Show>
            <Show when={x().show}>
              {(path) => (
                <button class="fl-link" onClick={() => void act.open({ path: path(), program: false }, true)}>
                  {t("show")}
                </button>
              )}
            </Show>
            <Show when={x().stop}>
              <button class="fl-link" onClick={() => store.cancel()}>
                {t("cancel")}
              </button>
            </Show>
          </div>
        )}
      </Show>

      <Show when={s.sheet()} keyed>
        {(sheet) => <SheetOver catalog={props.catalog} store={store} hooks={hooks} s={s} act={act} can={can} sheet={sheet} files={entries(sheet.paths)} back={() => root.focus()} />}
      </Show>
    </div>
  );
}

/** The actions of the bar with several chosen: the rest is in «Más». */
const BAR: Action[] = ["tray", "untray", "copy", "move", "zip", "trash"];

/** Over the list: what can be done, a new name, or where to move. */
function SheetOver(props: { catalog: Catalog; store: FilesStore; hooks: FileHooks; s: PageState; act: Do; can: Can; sheet: NonNullable<Sheet>; files: FileEntry[]; back: () => void }): JSX.Element {
  const { s, act } = props;
  const t = act.t;
  // As they were when it opened: the list may be read again under it.
  const files = props.files;
  const one = files.length === 1 ? files[0]! : null;
  const close = () => {
    s.setSheet(null);
    props.back();
  };
  let box!: HTMLDivElement;
  onMount(() => {
    if (files.length === 0) return void s.setSheet(null);
    requestAnimationFrame(() => box?.querySelector<HTMLElement>("input, .fl-do")?.focus());
  });
  const walk = (e: KeyboardEvent) => {
    const step = { ArrowDown: 2, ArrowUp: -2, ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!step || e.target instanceof HTMLInputElement) return;
    e.preventDefault();
    e.stopPropagation();
    const all = [...box.querySelectorAll<HTMLElement>(".fl-do")];
    const n = props.sheet.kind === "menu" ? step : Math.sign(step);
    all[Math.min(all.length - 1, Math.max(0, all.indexOf(document.activeElement as HTMLElement) + n))]?.focus();
  };
  const [stem, ext] = splitName(one?.name ?? "");
  const [name, setName] = createSignal(stem);
  const [wrong, setWrong] = createSignal<string | null>(null);
  const save = async () => one && setWrong(await act.rename(one.path, name()));
  const places = () => {
    const pinned = (props.store.shown()?.pins ?? []).filter((f) => f.dir && !f.missing).map((f) => ({ path: f.path, name: f.name }));
    const added = props.hooks.folders().filter((p) => !pinned.some((x) => x.path === p));
    return [...pinned, ...added.map((p) => ({ path: p, name: p.split(/[\\/]/).filter(Boolean).pop() ?? p }))];
  };
  return (
    <div class="fl-sheet" onClick={(e) => e.target === e.currentTarget && close()}>
      <div class="fl-sheet-box scrolls" ref={box} role="dialog" aria-label={one?.name ?? t("chosen", { count: files.length })} onKeyDown={walk}>
        <div class="fl-sheet-head">
          <Show when={one}>{(f) => <Preview store={props.store} f={f()} />}</Show>
          <span class="fl-body">
            <span class="fl-name" title={one?.path}>{one?.name ?? t("chosen", { count: files.length })}</span>
            <span class="fl-meta">
              {props.sheet.kind === "move"
                ? t("moveWhere")
                : one
                  ? one.missing
                    ? t("missing")
                    : [one.folder, one.dir ? "" : props.catalog.bytes(one.size), one.program ? t("programHint") : ""].filter(Boolean).join(" · ")
                  : props.catalog.bytes(files.reduce((n, f) => n + f.size, 0))}
            </span>
          </span>
          <button class="fl-icon" aria-label={t("closeSheet")} title={t("closeSheet")} onClick={close}>
            <Icon of="close" />
          </button>
        </div>
        <Switch>
          <Match when={props.sheet.kind === "menu"}>
            <div class="fl-dos">
              <For each={actionsFor(files, props.can)}>
                {(a) => (
                  <button class="fl-do" data-red={a === "trash" ? "" : undefined} onClick={() => void act.run(a, files)}>
                    <Icon of={a} />
                    <span>{t(`do.${a}`)}</span>
                  </button>
                )}
              </For>
            </div>
          </Match>
          <Match when={props.sheet.kind === "rename"}>
            <form
              class="fl-rename"
              onSubmit={(e) => {
                e.preventDefault();
                void save();
              }}
            >
              <span class="fl-field" data-wrong={wrong() ? "" : undefined}>
                <input type="text" value={name()} maxLength={250} spellcheck={false} aria-label={t("newName")} aria-invalid={!!wrong()} onFocus={(e) => e.currentTarget.select()} onInput={(e) => (setWrong(null), setName(e.currentTarget.value))} />
                <span>{ext}</span>
              </span>
              <Show when={wrong()}>
                <span class="fl-wrong" role="alert">
                  {wrong()}
                </span>
              </Show>
              <span class="fl-rename-foot">
                <button type="button" class="fl-btn" onClick={close}>
                  {t("cancel")}
                </button>
                <button type="submit" class="fl-btn fl-primary" disabled={!name().trim()}>
                  {t("save")}
                </button>
              </span>
            </form>
          </Match>
          <Match when={props.sheet.kind === "move"}>
            <div class="fl-dos fl-places">
              <For each={places()}>
                {(p) => (
                  <button class="fl-do" title={p.path} onClick={() => void act.move(files.map((f) => f.path), p.path)}>
                    <Icon of="folder" />
                    <span>{p.name}</span>
                  </button>
                )}
              </For>
              <button class="fl-do" onClick={() => void act.move(files.map((f) => f.path), null)}>
                <Icon of="chooseFolder" />
                <span>{t("otherFolder")}</span>
              </button>
            </div>
          </Match>
        </Switch>
      </div>
    </div>
  );
}

/** What just arrived, alone: open it, keep it at hand, or drag it out. */
function Arrived(props: { catalog: Catalog; store: FilesStore; hooks: FileHooks; seeAll: () => void; more: (path: string) => void }): JSX.Element {
  const [toast, setToast] = createSignal<Toast | null>(null);
  const act = useDo(props.catalog, props.store, props.hooks, { toast, setToast, setSheet: () => null, setSel: () => NOTHING } as unknown as PageState);
  const t = act.t;
  const entry = (f: RecentFile): FileEntry => ({ ...f, folder: "", dir: false, kind: f.program ? "program" : f.image ? "image" : "other", cloud: false, missing: false });
  return (
    <Show when={props.store.arrived()}>
      {(f) => (
        <div class="fl-one">
          <div class="fl-one-main" draggable={props.store.canDrag()} onDragStart={dragOut(props.store, () => [f().path])}>
            <Preview store={props.store} f={f()} big={f().image} />
            <div class="fl-body">
              <span class="fl-kind">{t(`arrived.${f().source}`)}</span>
              <span class="fl-name" title={f().name}>
                {f().name}
              </span>
              <span class="fl-meta">
                {props.catalog.bytes(f().size)}
                <Show when={props.store.canDrag()}> · {t("dragHint")}</Show>
              </span>
            </div>
          </div>
          <div class="fl-one-actions">
            <button class="fl-btn fl-primary" title={f().program ? t("programHint") : undefined} onClick={() => void act.open(f(), false)}>
              {t(f().program ? "do.reveal" : "do.open")}
            </button>
            <Show when={props.hooks.tray()}>
              <button class="fl-btn" disabled={props.store.inTray(f().path)} onClick={() => void act.run("tray", [entry(f())])}>
                {t(props.store.inTray(f().path) ? "tray.in" : "do.tray")}
              </button>
            </Show>
            <Show when={f().image && props.store.ocr()} fallback={null}>
              <button class="fl-btn" disabled={toast()?.working} onClick={() => void act.run("text", [entry(f())])}>
                {t("do.text")}
              </button>
            </Show>
            <button class="fl-icon" aria-label={t("more", { name: f().name })} title={t("moreShort")} onClick={() => props.more(f().path)}>
              <Icon of="more" />
            </button>
            <span class="fl-one-note" role="status" title={toast()?.text}>
              {toast()?.text ?? ""}
            </span>
            <button class="fl-btn" onClick={() => props.seeAll()}>
              {t("seeAll")}
            </button>
          </div>
        </div>
      )}
    </Show>
  );
}
