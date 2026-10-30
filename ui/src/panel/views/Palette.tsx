// The command palette: a global shortcut opens the drop with a field. Type to
// find an action or something you copied; Enter runs it; anything else is a
// question for Claude. With text selected in the app in front, the palette
// shows its start and offers to act on it first (ADR 0022).

import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, type Accessor, type JSX, untrack } from "solid-js";
import { clipboardBridge, type ClipItem, type SelectionInfo } from "../../shared/bridge";
import { keyboard } from "../../shared/keyboard";
import type { Catalog } from "../../shared/i18n";
import type { PaletteAction } from "../actions";
import { looksLikeReminder, rank } from "../palette";
import type { ViewSpec } from "../Panel";
import { ASK_ICON, selectionActions, type SelectionAction } from "../selectionActions";
import { MicButton } from "../../shared/MicButton";
import type { DictationStore } from "../../state/dictation";
import type { SelectionStore } from "../../state/selection";
import "./palette.css";

const WIDTH = 560;
const ROW = 40;
const MAX_ROWS = 7;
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

type Result =
  | { kind: "action"; action: PaletteAction }
  /** Something to do with the selected text. */
  | { kind: "sel"; act: SelectionAction }
  /** What was typed, as a question about the selected text. */
  | { kind: "selAsk"; text: string }
  | { kind: "clip"; clip: ClipItem }
  /** What was typed, as a reminder (it reads like one). */
  | { kind: "remind"; text: string }
  | { kind: "ask"; text: string };

export function paletteView(
  catalog: Catalog,
  actions: Accessor<PaletteAction[]>,
  ask: (text: string) => void,
  remind: (text: string) => Promise<boolean>,
  close: () => void,
  dictation: DictationStore,
  selection: PaletteSelection,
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
  const [query, setQuery] = createSignal("");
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
  createEffect(() => props.onSel(sel() !== null));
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
  onMount(() => {
    kb.claim();
    requestAnimationFrame(() => input.focus());
    void clipboardBridge.items().then((items) => setClips(items ?? []));
    window.addEventListener("blur", away);
  });
  onCleanup(() => {
    window.removeEventListener("blur", away);
    kb.release();
  });

  const results = createMemo<Result[]>(() => {
    const q = query();
    // With a selection, what acts on it comes first: the actions that match
    // what is typed, then what is typed as a question about it.
    const onSel: Result[] = sel()
      ? [
          ...rank(q, selActs(), (a) => `${a.label} ${a.keywords}`).map((act) => ({ kind: "sel" as const, act })),
          ...(q.trim() ? [{ kind: "selAsk" as const, text: q.trim() }] : []),
        ]
      : [];
    const acts = rank(q, props.actions(), (a) => `${a.label} ${a.keywords ?? ""}`).slice(0, sel() ? (q ? 3 : 2) : q ? 5 : 6);
    // Copied text only shows when searched for: a password copied a minute
    // ago never appears just by opening the palette.
    const cl = q ? rank(q, clips(), (c) => c.text).slice(0, 3) : [];
    const out: Result[] = [
      ...onSel,
      ...acts.map((action) => ({ kind: "action" as const, action })),
      ...cl.map((clip) => ({ kind: "clip" as const, clip })),
    ];
    if (looksLikeReminder(q)) out.push({ kind: "remind", text: q.trim() });
    if (q.trim()) out.push({ kind: "ask", text: q.trim() });
    props.onRows(Math.min(MAX_ROWS, out.length));
    const rows = out.slice(0, MAX_ROWS);
    // The list can shrink under the highlight (music stopped, an agent
    // finished): it stays on a row that exists, so Enter runs what is shown.
    if (untrack(selected) >= rows.length) setSelected(Math.max(0, rows.length - 1));
    return rows;
  });

  const run = (r: Result | undefined) => {
    if (!r) return;
    const s = sel();
    if (r.kind === "action") r.action.run();
    else if (r.kind === "sel") s && props.selection.ask(r.act.instruction, s);
    else if (r.kind === "selAsk") s && props.selection.ask(r.text, s);
    else if (r.kind === "clip") {
      void clipboardBridge.copy(r.clip.id).then(() => props.close());
    } else if (r.kind === "remind") void props.remind(r.text);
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
          aria-label={t("palette.placeholder")}
          placeholder={t("palette.placeholder")}
          value={query()}
          onInput={(e) => {
            setQuery(e.currentTarget.value);
            setSelected(0);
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
      <Show when={sel()}>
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
              <span class="pal-icon" data-kind={r.kind}>
                <svg viewBox="0 0 24 24" aria-hidden="true">
                  <path
                    d={
                      r.kind === "action"
                        ? r.action.icon
                        : r.kind === "sel"
                          ? r.act.icon
                          : r.kind === "selAsk"
                            ? ASK_ICON
                            : r.kind === "clip"
                          ? "M9 4h6v2H9ZM7 5H6v15h12V5h-1M9 11h6M9 15h4"
                          : r.kind === "remind"
                            ? "M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14zM10 20.5a2 2 0 0 0 4 0"
                            : "M12 3l1.9 5.3L19 10l-5.1 1.7L12 17l-1.9-5.3L5 10l5.1-1.7Z"
                    }
                  />
                </svg>
              </span>
              <span class="pal-label">
                {r.kind === "action"
                  ? r.action.label
                  : r.kind === "sel"
                    ? r.act.label
                    : r.kind === "selAsk"
                      ? t("selection.ask", { text: r.text })
                      : r.kind === "clip"
                    ? preview(r.clip.text)
                    : r.kind === "remind"
                      ? t("palette.remind", { text: r.text })
                      : t("palette.ask", { text: r.text })}
              </span>
              <Show when={r.kind === "clip"}>
                <span class="pal-hint">{t("palette.copy")}</span>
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
