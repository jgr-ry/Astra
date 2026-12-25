// The command palette: a global shortcut opens the drop with a field. Type to
// find an action, an app, a recent file, a page of Windows' or ASTRA's
// Settings or something you copied; Enter runs it; anything else is a
// question for Claude. With text selected in the app in front, the palette
// shows its start and offers to act on it first (ADR 0022).

import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, type Accessor, type JSX, untrack } from "solid-js";
import {
  calcBridge,
  parcelsBridge,
  type Tracking,
  clipboardBridge,
  filesBridge,
  paletteBridge,
  settingsBridge,
  type CalcAnswer,
  type ClipItem,
  type PaletteIndex,
  type SelectionInfo,
} from "../../shared/bridge";
import { keyboard } from "../../shared/keyboard";
import { inEveryLanguage, type Catalog } from "../../shared/i18n";
import type { PaletteAction } from "../actions";
import { MAX_ROWS, paletteRows, settingsFinds, type PaletteFinds, type PaletteRow } from "../palette";
import { initialOf, tileColour } from "./notificationGroups";
import type { ViewSpec } from "../Panel";
import { ASK_ICON, selectionActions } from "../selectionActions";
import { MicButton } from "../../shared/MicButton";
import type { DictationStore } from "../../state/dictation";
import type { SelectionStore } from "../../state/selection";
import "./palette.css";

const WIDTH = 560;
const ROW = 40;
/** The tallest the palette gets (the drop's window is 480 px): the list scrolls inside. */
const MAX_HEIGHT = 440;
/** The selected text's card above the results, with its gap. */
const SEL_ROOM = 58;

/** Text selected in the app in front: what acts on it. */
export interface PaletteSelection {
  store: SelectionStore;
  /** The AI that would answer ("Claude"). */
  ai: () => string;
  /** One of its actions, or a question about it, about the selection the palette shows: to the chat. */
  ask: (instruction: string, selection: SelectionInfo) => void;
}

type Result = PaletteRow;

export function paletteView(
  catalog: Catalog,
  actions: Accessor<PaletteAction[]>,
  ask: (text: string) => void,
  remind: (text: string) => Promise<boolean>,
  close: () => void,
  dictation: DictationStore,
  selection: PaletteSelection,
  /** An AI can answer (the chat is on): questions and the selection's actions are offered. */
  canAsk: () => boolean = () => true,
  /** The pages of ASTRA Settings the palette may open (Battery only on a laptop). */
  pages: () => readonly string[] = () => [],
  /** Words to open with, once («Oye ASTRA, búscame…»); read as it opens. */
  seed: () => string | null = () => null,
): ViewSpec {
  const [rows, setRows] = createSignal(4);
  // The dictation's first-time choice or note, under the field.
  const [extra, setExtra] = createSignal(0);
  // The selected text's card is on show.
  const [selShown, setSelShown] = createSignal(false);
  return {
    id: "palette",
    stay: true,
    get size() {
      const sel = selShown() ? SEL_ROOM : 0;
      return { width: WIDTH, height: Math.min(MAX_HEIGHT, 78 + Math.max(1, rows()) * ROW + 12 + extra() + sel) };
    },
    render: () => (
      <Palette
        catalog={catalog}
        actions={actions}
        ask={ask}
        remind={remind}
        close={close}
        onRows={setRows}
        onExtra={setExtra}
        onSel={setSelShown}
        dictation={dictation}
        selection={selection}
        canAsk={canAsk}
        pages={pages}
        seed={seed}
      />
    ),
  };
}

function Palette(props: {
  catalog: Catalog;
  actions: Accessor<PaletteAction[]>;
  ask: (text: string) => void;
  remind: (text: string) => Promise<boolean>;
  close: () => void;
  onRows: (n: number) => void;
  onExtra: (px: number) => void;
  onSel: (shown: boolean) => void;
  dictation: DictationStore;
  selection: PaletteSelection;
  canAsk: () => boolean;
  pages: () => readonly string[];
  seed: () => string | null;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(k, a);
  const selActs = createMemo(() => selectionActions(props.catalog));
  let input!: HTMLInputElement;
  let micSlot: HTMLDivElement | undefined;
  // What the microphone shows under the field takes room of its own.
  const micRoom = new ResizeObserver(() => props.onExtra(micSlot?.offsetHeight ?? 0));
  onCleanup(() => {
    micRoom.disconnect();
    props.onExtra(0);
  });
  const [query, setQuery] = createSignal(untrack(() => props.seed()) ?? "");
  const [clips, setClips] = createSignal<ClipItem[]>([]);
  const [selected, setSelected] = createSignal(0);
  // The selected text this palette acts on. It is read after the palette
  // opens (UI Automation may take a moment): it comes in only while the user
  // has neither typed nor moved through the list, never sliding new rows
  // under what Enter was about to run.
  const [sel, setSel] = createSignal<SelectionInfo | null>(untrack(() => props.selection.store.current()));
  createEffect(
    on(
      () => props.selection.store.current(),
      (s) => {
        if (!s) setSel(null);
        else if (!untrack(query).trim() && untrack(selected) === 0) setSel(s);
      },
      { defer: true },
    ),
  );
  // Without an AI the selection has nothing to go to: no card, no actions.
  const shownSel = () => (props.canAsk() ? sel() : null);
  createEffect(() => props.onSel(shownSel() !== null));
  onCleanup(() => props.onSel(false));

  const kb = keyboard.owner("palette");
  // The user went elsewhere (Alt-Tab, a click on another window the mouse
  // never crossed the drop to reach): a palette that stays open would sit over
  // the top of their screen until something pressed near it (QA 164).
  const away = () => {
    // `activeElement` stays the field when the whole window loses focus: what
    // says the user went elsewhere is the document no longer having it.
    if (document.hasFocus()) return;
    props.close();
  };
  // What can be found on the PC (apps, recent files, Windows Settings pages):
  // asked once per palette opened (Rust keeps the apps' list a while).
  const [index, setIndex] = createSignal<PaletteIndex | null>(null);
  onMount(() => {
    kb.claim();
    requestAnimationFrame(() => input.focus());
    void clipboardBridge.items().then((items) => setClips(items ?? []));
    void paletteBridge.index().then((i) => i && setIndex(i));
    window.addEventListener("blur", away);
  });
  onCleanup(() => {
    window.removeEventListener("blur", away);
    kb.release();
  });

  // A sum or a conversion typed: Rust reads it (the page only shows it).
  const [calc, setCalc] = createSignal<{ text: string; answer: CalcAnswer } | null>(null);
  let calcAsked = 0;
  createEffect(() => {
    const q = query().trim();
    const n = ++calcAsked;
    if (!q || !/[\d√]/.test(q)) return setCalc(null);
    void calcBridge.eval(q).then((a) => n === calcAsked && setCalc(a ? { text: q, answer: a } : null));
  });
  // A tracking number pasted: Rust says whose it may be (nothing is looked up).
  const [track, setTrack] = createSignal<Tracking | null>(null);
  let trackAsked = 0;
  createEffect(() => {
    const q = query().trim();
    const n = ++trackAsked;
    if (q.length < 8 || q.length > 40 || !/\d{4}/.test(q) || !/^[\w\s-]+$/.test(q)) return setTrack(null);
    void parcelsBridge.detect(q).then((t) => n === trackAsked && setTrack(t));
  });
  // Where a file came from finds it too, in every language ("captura").
  const sourceWords = (src: "screenshot" | "download" | "phone") =>
    [t(`files.source.${src}`), ...inEveryLanguage(`files.source.${src}`)].join(" ");
  const finds = createMemo<PaletteFinds>(() => {
    const i = index();
    return {
      apps: i?.apps ?? [],
      files: i?.files ?? [],
      settings: settingsFinds(props.catalog, i?.windowsSettings ?? [], props.pages()),
      sourceWords: { screenshot: sourceWords("screenshot"), download: sourceWords("download"), phone: sourceWords("phone") },
    };
  });
  const results = createMemo<Result[]>(() => {
    const c = calc();
    const { rows, total } = paletteRows({
      calc: c && c.text === query().trim() ? c.answer : null,
      query: query(),
      actions: props.actions(),
      clips: clips(),
      selection: shownSel() ? selActs() : null,
      canAsk: props.canAsk(),
      finds: finds(),
      track: track(),
    });
    props.onRows(Math.min(MAX_ROWS, total));
    // The list can shrink under the highlight (music stopped, an agent
    // finished): it stays on a row that exists, so Enter runs what is shown.
    if (untrack(selected) >= rows.length) setSelected(Math.max(0, rows.length - 1));
    return rows;
  });

  // The apps' icons (Windows draws them; elsewhere the initial on a colour),
  // asked for the apps listed only, once each.
  const [icons, setIcons] = createSignal<Record<string, string | null>>({});
  const askedIcons = new Set<string>();
  createEffect(() => {
    for (const r of results()) {
      if (r.kind !== "app" || askedIcons.has(r.app.id)) continue;
      const id = r.app.id;
      askedIcons.add(id);
      void paletteBridge.appIcon(id).then((url) => setIcons((m) => ({ ...m, [id]: url ?? null })));
    }
  });

  // An app, a file or a page that would not open: its row says so (the
  // palette stays, so the user sees it and can pick something else).
  const keyOf = (r: Result) =>
    r.kind === "app" ? `app:${r.app.id}` : r.kind === "file" ? `file:${r.file.path}` : r.kind === "setting" ? `setting:${r.setting.where}:${r.setting.id}` : "";
  const [failed, setFailed] = createSignal("");
  const didFail = (r: Result) => failed() !== "" && failed() === keyOf(r);
  let opening = false;
  const open = (r: Result, done: Promise<{ ok: boolean }>) => {
    // Once: a second Enter while Windows starts it would start it twice.
    if (opening) return;
    opening = true;
    void done.then((o) => {
      opening = false;
      if (o.ok) props.close();
      else setFailed(keyOf(r));
    });
  };

  let reminding = false;
  const run = (r: Result | undefined) => {
    if (!r) return;
    const s = shownSel();
    if (r.kind === "action") r.action.run();
    else if (r.kind === "app") open(r, paletteBridge.launch(r.app.id));
    // A program is shown in its folder (Rust decides): never run from here.
    else if (r.kind === "file") open(r, filesBridge.open(r.file.path, false));
    else if (r.kind === "setting" && r.setting.where === "windows") open(r, paletteBridge.windowsSettings(r.setting.id));
    else if (r.kind === "setting") {
      void settingsBridge.open(r.setting.id);
      props.close();
    }
    else if (r.kind === "sel") s && props.selection.ask(r.act.instruction, s);
    else if (r.kind === "selAsk") s && props.selection.ask(r.text, s);
    else if (r.kind === "clip") {
      void clipboardBridge.copy(r.clip.id).then(() => props.close());
    } else if (r.kind === "calc") {
      void calcBridge.copy(r.text, decimalComma()).then(() => props.close());
    } else if (r.kind === "track") {
      void parcelsBridge.track(r.carrier, r.number).then(() => props.close());
    } else if (r.kind === "remind") {
      // Set once: a second Enter while Rust reads the phrase would set it twice.
      if (reminding) return;
      reminding = true;
      void props.remind(r.text).finally(() => (reminding = false));
    }
    else props.ask(r.text);
  };

  // A list taller than the palette scrolls: the highlighted row stays in view.
  const reveal = (i: number) => requestAnimationFrame(() => document.getElementById(`pal-opt-${i}`)?.scrollIntoView({ block: "nearest" }));
  const onKey = (e: KeyboardEvent) => {
    const n = results().length;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setSelected((i) => (n ? (i + 1) % n : 0));
      reveal(selected());
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSelected((i) => (n ? (i - 1 + n) % n : 0));
      reveal(selected());
    } else if (e.key === "Enter") {
      e.preventDefault();
      run(results()[Math.min(selected(), n - 1)]);
    } else if (e.key === "Escape") {
      e.preventDefault();
      props.close();
    }
  };

  const preview = (text: string) => text.replace(/\s+/g, " ").slice(0, 90);
  const iconPath = (r: Result): string => {
    switch (r.kind) {
      case "action":
        return r.action.icon;
      case "sel":
        return r.act.icon;
      case "selAsk":
        return ASK_ICON;
      case "clip":
        return "M9 4h6v2H9ZM7 5H6v15h12V5h-1M9 11h6M9 15h4";
      case "remind":
        return "M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14zM10 20.5a2 2 0 0 0 4 0";
      case "calc":
        return "M6 4.5h12v15H6ZM8.5 7.5h7v3h-7ZM9 13.5h.01M12 13.5h.01M15 13.5h.01M9 16.5h.01M12 16.5h.01M15 16.5h.01";
      case "track":
        return "M4 8.2 12 4.5l8 3.7v8.6L12 20.5l-8-3.7ZM4 8.2l8 3.7 8-3.7M12 11.9v8.6";
      case "file":
        // A picture, or a page with its corner folded.
        return r.file.image
          ? "M4.5 5.5h15v13h-15ZM4.5 15l4-4 3.5 3.5 2.5-2.5 5 5M15 9.5h.01"
          : "M7 3.5h6.5l4 4v13H7ZM13.5 3.5v4h4M9.5 12h5M9.5 15.5h5";
      case "setting":
        // Windows' pages: sliders; ASTRA's: the gear its own Settings action has.
        return r.setting.where === "windows"
          ? "M5 7h9M18 7h1M5 12h3M12 12h7M5 17h11M20 17h-1M16 5v4M10 10v4M18 15v4"
          : "M12 8.6a3.4 3.4 0 1 0 0 6.8 3.4 3.4 0 0 0 0-6.8ZM12 3v2.2M12 18.8V21M3 12h2.2M18.8 12H21M5.6 5.6l1.6 1.6M16.8 16.8l1.6 1.6M5.6 18.4l1.6-1.6M16.8 7.2l1.6-1.6";
      case "app":
        return "";
      default:
        return "M12 3l1.9 5.3L19 10l-5.1 1.7L12 17l-1.9-5.3L5 10l5.1-1.7Z";
    }
  };
  const label = (r: Result): string => {
    switch (r.kind) {
      case "action":
        return r.action.label;
      case "sel":
        return r.act.label;
      case "selAsk":
        return t("selection.ask", { text: r.text });
      case "clip":
        return preview(r.clip.text);
      case "remind":
        return t("palette.remind", { text: r.text });
      case "app":
        return r.app.name;
      case "file":
        return r.file.name;
      case "setting":
        return r.setting.label;
      case "calc":
        return "";
      case "track":
        return t("parcels.trackWith", { carrier: t(`parcels.carrier.${r.carrier}`), number: r.number });
      default:
        return t("palette.ask", { text: r.text });
    }
  };
  /** What a row is, or what Enter does with it, at its end. */
  const hint = (r: Result): string | null => {
    switch (r.kind) {
      case "calc":
      case "clip":
        return t("palette.copy");
      case "track":
        return t("parcels.kind");
      case "app":
        return t("palette.kind.app");
      case "file":
        return r.file.program ? t("files.do.reveal") : t(`files.source.${r.file.source}`);
      case "setting":
        return t(`palette.kind.${r.setting.where}`);
      default:
        return null;
    }
  };
  // The result as the interface writes numbers (its decimal mark), and what is copied the same way.
  const decimalComma = () => new Intl.NumberFormat(props.catalog.tag).format(1.5).includes(",");
  const calcText = (a: CalcAnswer) => {
    const n = Math.abs(a.value) >= 1e15 || (a.value !== 0 && Math.abs(a.value) < 1e-9)
      ? a.value.toExponential(6)
      : new Intl.NumberFormat(props.catalog.tag, { maximumSignificantDigits: a.unit ? 6 : 10, useGrouping: false }).format(a.value);
    return a.unit ? `${n} ${a.unit}` : n;
  };

  return (
    <div class="pal">
      <div class="pal-field">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M10.5 4a6.5 6.5 0 1 0 4 11.6l4 4 1.4-1.4-4-4A6.5 6.5 0 0 0 10.5 4Zm0 2a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9Z" />
        </svg>
        <input
          ref={input}
          class="pal-input"
          role="combobox"
          aria-expanded="true"
          aria-controls="pal-results"
          aria-autocomplete="list"
          aria-activedescendant={results().length ? `pal-opt-${selected()}` : undefined}
          aria-label={props.canAsk() ? t("palette.placeholder") : t("palette.placeholderNoAi")}
          placeholder={props.canAsk() ? t("palette.placeholder") : t("palette.placeholderNoAi")}
          value={query()}
          onInput={(e) => {
            setQuery(e.currentTarget.value);
            setSelected(0);
            setFailed("");
          }}
          onKeyDown={onKey}
          onPointerDown={() => kb.claim()}
        />
        <MicButton
          store={props.dictation}
          owner="palette"
          catalog={props.catalog}
          slot={() => micSlot}
          onText={(text) => {
            // What was said is what was typed: the results follow it; Enter runs the first.
            setQuery(text);
            setSelected(0);
            kb.claim();
            requestAnimationFrame(() => input?.focus());
          }}
        />
      </div>
      <div
        class="pal-mic"
        ref={(el) => {
          micSlot = el;
          micRoom.observe(el);
        }}
      />
      <Show when={shownSel()}>
        {(s) => (
          <div class="pal-sel">
            <span class="pal-sel-mark" aria-hidden="true">
              <svg viewBox="0 0 24 24">
                <path d="M6 17c-1.5-1.5-2-3-2-5 0-3 2-5.5 5-6.5l.6 1.4C7.7 7.8 6.8 9.3 6.8 11H10v6Zm9 0c-1.5-1.5-2-3-2-5 0-3 2-5.5 5-6.5l.6 1.4c-1.9.9-2.8 2.4-2.8 4.1H19v6Z" />
              </svg>
            </span>
            <span class="pal-sel-text">
              <span class="pal-sel-preview">{s().preview}</span>
              <span class="pal-sel-meta">
                {s().cut ? t("selection.cut", { count: s().chars }) : t("selection.chars", { count: s().chars })} · {t("selection.with", { ai: props.selection.ai() })}
              </span>
            </span>
            <button
              class="pal-sel-x"
              aria-label={t("selection.dismiss")}
              title={t("selection.dismiss")}
              onClick={() => {
                props.selection.store.dismiss();
                setSel(null);
                setSelected(0);
                requestAnimationFrame(() => input?.focus());
              }}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M7 7l10 10M17 7 7 17" />
              </svg>
            </button>
          </div>
        )}
      </Show>
      <div class="pal-results" role="listbox" id="pal-results">
        <For each={results()}>
          {(r, i) => (
            <button
              class="pal-row"
              style={{ "--i": i() }}
              id={`pal-opt-${i()}`}
              tabIndex={-1}
              role="option"
              aria-selected={i() === selected()}
              data-on={i() === selected() ? "" : undefined}
              onPointerEnter={() => setSelected(i())}
              onClick={() => run(r)}
            >
              <Show
                when={r.kind === "app" && r.app}
                fallback={
                  <span class="pal-icon" data-kind={r.kind}>
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d={iconPath(r)} />
                    </svg>
                  </span>
                }
              >
                {(app) => (
                  <span
                    class="pal-icon"
                    data-kind="app"
                    data-plain={icons()[app().id] ? undefined : ""}
                    style={icons()[app().id] ? undefined : { "--tile": tileColour(app().name) }}
                    aria-hidden="true"
                  >
                    <Show when={icons()[app().id]} fallback={<span class="pal-initial">{initialOf(app().name)}</span>}>
                      {(url) => <img src={url()} alt="" draggable={false} onError={() => setIcons((m) => ({ ...m, [app().id]: null }))} />}
                    </Show>
                  </span>
                )}
              </Show>
              <span class="pal-label">{r.kind === "calc" ? <span class="pal-calc">= {calcText(r.answer)}</span> : label(r)}</span>
              <Show when={hint(r)}>
                {(h) => (
                  <span class="pal-hint" data-failed={didFail(r) ? "" : undefined} role={didFail(r) ? "status" : undefined}>
                    {didFail(r) ? t("palette.openFailed") : h()}
                  </span>
                )}
              </Show>
              <Show when={i() === selected()}>
                <span class="pal-enter">↵</span>
              </Show>
            </button>
          )}
        </For>
        <Show when={results().length === 0}>
          <div class="pal-empty">{t("palette.empty")}</div>
        </Show>
      </div>
    </div>
  );
}
