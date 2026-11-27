// The command palette: a global shortcut opens the drop with a field. Type to
// find an action or something you copied; Enter runs it; anything else is a
// question for Claude. With text selected in the app in front, the palette
// shows its start and offers to act on it first (ADR 0022).

import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, type Accessor, type JSX, untrack } from "solid-js";
import { calcBridge, clipboardBridge, type CalcAnswer, type ClipItem, type SelectionInfo } from "../../shared/bridge";
import { keyboard } from "../../shared/keyboard";
import type { Catalog } from "../../shared/i18n";
import type { PaletteAction } from "../actions";
import { MAX_ROWS, paletteRows, type PaletteRow } from "../palette";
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

  // A sum or a conversion typed: Rust reads it (the page only shows it).
  const [calc, setCalc] = createSignal<{ text: string; answer: CalcAnswer } | null>(null);
  let calcAsked = 0;
  createEffect(() => {
    const q = query().trim();
    const n = ++calcAsked;
    if (!q || !/[\d√]/.test(q)) return setCalc(null);
    void calcBridge.eval(q).then((a) => n === calcAsked && setCalc(a ? { text: q, answer: a } : null));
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
    });
    props.onRows(Math.min(MAX_ROWS, total));
    // The list can shrink under the highlight (music stopped, an agent
    // finished): it stays on a row that exists, so Enter runs what is shown.
    if (untrack(selected) >= rows.length) setSelected(Math.max(0, rows.length - 1));
    return rows;
  });

  let reminding = false;
  const run = (r: Result | undefined) => {
    if (!r) return;
    const s = shownSel();
    if (r.kind === "action") r.action.run();
    else if (r.kind === "sel") s && props.selection.ask(r.act.instruction, s);
    else if (r.kind === "selAsk") s && props.selection.ask(r.text, s);
    else if (r.kind === "clip") {
      void clipboardBridge.copy(r.clip.id).then(() => props.close());
    } else if (r.kind === "calc") {
      void calcBridge.copy(r.text, decimalComma()).then(() => props.close());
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
                            : r.kind === "calc"
                              ? "M6 4.5h12v15H6ZM8.5 7.5h7v3h-7ZM9 13.5h.01M12 13.5h.01M15 13.5h.01M9 16.5h.01M12 16.5h.01M15 16.5h.01"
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
                      : r.kind === "calc"
                        ? <span class="pal-calc">= {calcText(r.answer)}</span>
                        : t("palette.ask", { text: r.text })}
              </span>
              <Show when={r.kind === "calc"}>
                <span class="pal-hint">{t("palette.copy")}</span>
              </Show>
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
