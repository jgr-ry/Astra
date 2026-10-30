// The command palette: a global shortcut opens the drop with a field. Type to
// find an action or something you copied; Enter runs it; anything else is a
// question for Claude.

import { createMemo, createSignal, For, onCleanup, onMount, Show, type Accessor, type JSX, untrack } from "solid-js";
import { clipboardBridge, type ClipItem } from "../../shared/bridge";
import { keyboard } from "../../shared/keyboard";
import type { Catalog } from "../../shared/i18n";
import type { PaletteAction } from "../actions";
import { looksLikeReminder, rank } from "../palette";
import type { ViewSpec } from "../Panel";
import { MicButton } from "../../shared/MicButton";
import type { DictationStore } from "../../state/dictation";
import "./palette.css";

const WIDTH = 560;
const ROW = 40;
const MAX_ROWS = 7;

type Result =
  | { kind: "action"; action: PaletteAction }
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
): ViewSpec {
  const [rows, setRows] = createSignal(4);
  // The dictation's first-time choice or note, under the field.
  const [extra, setExtra] = createSignal(0);
  return {
    id: "palette",
    stay: true,
    get size() {
      return { width: WIDTH, height: 78 + Math.max(1, rows()) * ROW + 12 + extra() };
    },
    render: () => (
      <Palette catalog={catalog} actions={actions} ask={ask} remind={remind} close={close} onRows={setRows} onExtra={setExtra} dictation={dictation} />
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
  dictation: DictationStore;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.catalog.t(k, a);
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
    const acts = rank(q, props.actions(), (a) => `${a.label} ${a.keywords ?? ""}`).slice(0, q ? 5 : 6);
    // Copied text only shows when searched for: a password copied a minute
    // ago never appears just by opening the palette.
    const cl = q ? rank(q, clips(), (c) => c.text).slice(0, 3) : [];
    const out: Result[] = [...acts.map((action) => ({ kind: "action" as const, action })), ...cl.map((clip) => ({ kind: "clip" as const, clip }))];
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
    if (r.kind === "action") r.action.run();
    else if (r.kind === "clip") {
      void clipboardBridge.copy(r.clip.id).then(() => props.close());
    } else if (r.kind === "remind") void props.remind(r.text);
    else props.ask(r.text);
  };

  const onKey = (e: KeyboardEvent) => {
    const n = results().length;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      setSelected((i) => (n ? (i + 1) % n : 0));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setSelected((i) => (n ? (i - 1 + n) % n : 0));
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
