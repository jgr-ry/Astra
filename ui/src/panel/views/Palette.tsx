// The command palette: a global shortcut opens the drop with a field. Type to
// find an action or something you copied; Enter runs it; anything else is a
// question for Claude.

import { createMemo, createSignal, For, onCleanup, onMount, Show, type Accessor, type JSX } from "solid-js";
import { chatBridge, clipboardBridge, settingsBridge, type ClipItem, type FeaturesConfig } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import { rank } from "../palette";
import type { ViewSpec } from "../Panel";
import "./palette.css";

export interface PaletteAction {
  id: string;
  label: string;
  /** Extra words that find it. */
  keywords?: string;
  icon: string;
  run: () => void;
}

const WIDTH = 560;
const ROW = 40;
const MAX_ROWS = 7;

type Result = { kind: "action"; action: PaletteAction } | { kind: "clip"; clip: ClipItem } | { kind: "ask"; text: string };

export function paletteView(catalog: Catalog, actions: Accessor<PaletteAction[]>, ask: (text: string) => void, close: () => void): ViewSpec {
  const [rows, setRows] = createSignal(4);
  return {
    id: "palette",
    stay: true,
    get size() {
      return { width: WIDTH, height: 78 + Math.max(1, rows()) * ROW + 12 };
    },
    render: () => <Palette catalog={catalog} actions={actions} ask={ask} close={close} onRows={setRows} />,
  };
}

function Palette(props: {
  catalog: Catalog;
  actions: Accessor<PaletteAction[]>;
  ask: (text: string) => void;
  close: () => void;
  onRows: (n: number) => void;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.catalog.t(k, a);
  let input!: HTMLInputElement;
  const [query, setQuery] = createSignal("");
  const [clips, setClips] = createSignal<ClipItem[]>([]);
  const [selected, setSelected] = createSignal(0);

  onMount(() => {
    void chatBridge.setFocusable(true);
    requestAnimationFrame(() => input.focus());
    void clipboardBridge.items().then((items) => setClips(items ?? []));
  });
  onCleanup(() => void chatBridge.setFocusable(false));

  const results = createMemo<Result[]>(() => {
    const q = query();
    const acts = rank(q, props.actions(), (a) => `${a.label} ${a.keywords ?? ""}`).slice(0, q ? 5 : 6);
    // Copied text only shows when searched for: a password copied a minute
    // ago never appears just by opening the palette.
    const cl = q ? rank(q, clips(), (c) => c.text).slice(0, 3) : [];
    const out: Result[] = [...acts.map((action) => ({ kind: "action" as const, action })), ...cl.map((clip) => ({ kind: "clip" as const, clip }))];
    if (q.trim()) out.push({ kind: "ask", text: q.trim() });
    props.onRows(Math.min(MAX_ROWS, out.length));
    return out.slice(0, MAX_ROWS);
  });

  const run = (r: Result | undefined) => {
    if (!r) return;
    if (r.kind === "action") r.action.run();
    else if (r.kind === "clip") {
      void clipboardBridge.copy(r.clip.id).then(() => props.close());
    } else props.ask(r.text);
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
          onPointerDown={() => void chatBridge.setFocusable(true)}
        />
      </div>
      <div class="pal-results" role="listbox" id="pal-results">
        <For each={results()}>
          {(r, i) => (
            <button
              class="pal-row"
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
                          : "M12 3l1.9 5.3L19 10l-5.1 1.7L12 17l-1.9-5.3L5 10l5.1-1.7Z"
                    }
                  />
                </svg>
              </span>
              <span class="pal-label">
                {r.kind === "action" ? r.action.label : r.kind === "clip" ? preview(r.clip.text) : t("palette.ask", { text: r.text })}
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

/** The actions the palette offers, given what is going on. Search words come
 *  from the catalogue (`palette.keywords.<id>`), so each language finds its own. */
export function buildActions(
  catalog: Catalog,
  ctx: {
    features: FeaturesConfig;
    hasMedia: boolean;
    playing: boolean;
    media: (a: "toggle" | "next" | "previous") => void;
    dnd: boolean;
    setDnd: (on: boolean) => void;
    newChat: () => void;
    agentSession: string | null;
    /** Set when the system lets ASTRA bring a terminal to the front. */
    openTerminal?: (id: string) => void;
    /** Set when VS Code is installed. */
    openEditor?: (id: string) => void;
    quit: () => void;
    close: () => void;
  },
): PaletteAction[] {
  const t = (k: string) => catalog.t(`palette.actions.${k}`);
  const words = (k: string) => catalog.t(`palette.keywords.${k}`);
  const after = (f: () => void) => () => {
    f();
    ctx.close();
  };
  const f = ctx.features;
  const list: PaletteAction[] = [];
  if (f.media && ctx.hasMedia) {
    list.push(
      {
        id: "media-toggle",
        label: ctx.playing ? t("pause") : t("play"),
        keywords: words("media"),
        icon: ctx.playing ? "M8 5h3v14H8ZM13 5h3v14h-3Z" : "M8 5.5v13l10-6.5Z",
        run: () => ctx.media("toggle"),
      },
      { id: "media-next", label: t("next"), keywords: words("media"), icon: "M6 6l8 6-8 6ZM16 6h2v12h-2Z", run: () => ctx.media("next") },
      { id: "media-prev", label: t("previous"), keywords: words("media"), icon: "M18 6l-8 6 8 6ZM6 6h2v12H6Z", run: () => ctx.media("previous") },
    );
  }
  if (f.agents && ctx.agentSession) {
    const id = ctx.agentSession;
    const openTerminal = ctx.openTerminal;
    if (openTerminal) {
      list.push({ id: "agent-terminal", label: t("terminal"), keywords: words("terminal"), icon: "M5 7l4 5-4 5M11 17h8", run: after(() => openTerminal(id)) });
    }
    const openEditor = ctx.openEditor;
    if (openEditor) {
      list.push({ id: "agent-editor", label: t("editor"), keywords: words("editor"), icon: "M9 7 4 12l5 5M15 7l5 5-5 5", run: after(() => openEditor(id)) });
    }
  }
  list.push({
    id: "dnd",
    label: ctx.dnd ? t("dndOff") : t("dndOn"),
    keywords: words("dnd"),
    icon: "M15 3.5a8.5 8.5 0 1 0 5.5 15A7 7 0 0 1 15 3.5Z",
    run: after(() => ctx.setDnd(!ctx.dnd)),
  });
  if (f.chat) list.push({ id: "new-chat", label: t("newChat"), keywords: words("chat"), icon: "M12 5v14M5 12h14", run: ctx.newChat });
  list.push({
    id: "settings",
    label: t("settings"),
    keywords: words("settings"),
    icon: "M12 8.6a3.4 3.4 0 1 0 0 6.8 3.4 3.4 0 0 0 0-6.8Z",
    run: after(() => void settingsBridge.open()),
  });
  if (f.integrations) {
    list.push({
      id: "integrations",
      label: t("integrations"),
      keywords: words("integrations"),
      icon: "M9.5 14.5l5-5M8 11l-2 2a3.2 3.2 0 0 0 4.5 4.5l2-2M16 13l2-2a3.2 3.2 0 0 0-4.5-4.5l-2 2",
      run: after(() => void settingsBridge.open("integrations")),
    });
  }
  if (f.clipboard) {
    list.push({ id: "clip-clear", label: t("clipClear"), keywords: words("clipboard"), icon: "M6 7h12M9 7V5h6v2M8 7l1 12h6l1-12", run: after(() => void clipboardBridge.clear()) });
  }
  list.push({ id: "quit", label: t("quit"), keywords: words("quit"), icon: "M12 4v8M7.8 6.8a7 7 0 1 0 8.4 0", run: after(ctx.quit) });
  return list;
}
