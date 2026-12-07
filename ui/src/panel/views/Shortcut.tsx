// Something an iPhone Shortcut sent (crates/astra-app/src/shortcuts.rs): a
// note with Copy, a link with Open (opened only on that click, http/https
// only), or text that is already on the PC's clipboard. Shown once. The same
// card for «Abrir en el PC» (crates/astra-app/src/iphone.rs, `handoff`): a
// link with Abrir (its domain large) or text with Copiar, cut if long. And
// «Mandar al PC» (crates/astra-app/src/upload.rs, kind "files"): «Del iPhone:
// IMG_1234.HEIC» with Abrir, «Mostrar en la carpeta» and drag-out (as from the
// Files page); several files that landed together, «3 archivos del iPhone»,
// each a chip to open or drag. A program is never opened from here: only shown
// in its folder, with a warning.

import { createSignal, For, Match, Show, Switch, type JSX } from "solid-js";
import type { LandedFile, ShortcutPush } from "../../shared/bridge";
import type { Args, Catalog } from "../../shared/i18n";
import { chips, filesTitleKey, hostOf, type ShortcutStore } from "../../state/shortcut";
import type { ViewSpec } from "../Panel";
import "./shortcut.css";

export function shortcutView(catalog: Catalog, store: ShortcutStore, close: () => void): ViewSpec {
  return {
    id: "shortcut",
    size: { width: 420, height: 132 },
    render: () => <Shortcut catalog={catalog} store={store} close={close} />,
  };
}

const PHONE = "M8.5 2.8h7a1.8 1.8 0 0 1 1.8 1.8v14.8a1.8 1.8 0 0 1-1.8 1.8h-7a1.8 1.8 0 0 1-1.8-1.8V4.6a1.8 1.8 0 0 1 1.8-1.8ZM10.5 4.6h3";
const LINK = "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1";
const CHECK = "M6.5 12.5l3.6 3.6 7.4-8";
/** A file's icon by its kind (when it has no thumbnail). */
const KIND_ICON: Record<LandedFile["kind"], string> = {
  image: "M4.5 6.5h15v11h-15zM4.5 15l4-4 3.5 3.5 2.5-2.5 5 4.5M15.5 9.6h.01",
  video: "M4.5 7h10.5v10H4.5zM15 10.5l4.5-2.6v8.2L15 13.5",
  pdf: "M7 3.5h7l4 4v13H7zM14 3.5v4h4M9.5 13h5M9.5 16h5",
  program: "M12 4.2l8.3 14.6H3.7zM12 10v4.2M12 16.8h.01",
  file: "M7 3.5h7l4 4v13H7zM14 3.5v4h4",
};

/** The same object for the same file across updates, so a chip that is
 *  already there stays (only the new ones pop in). */
function stable(): (files: LandedFile[]) => LandedFile[] {
  const seen = new Map<string, LandedFile>();
  return (files) =>
    files.map((f) => {
      const was = seen.get(f.path);
      if (was && was.size === f.size && was.thumb === f.thumb) return was;
      seen.set(f.path, f);
      return f;
    });
}

function FileThumb(props: { f: LandedFile; big?: boolean }): JSX.Element {
  return (
    <span class="scf-thumb" classList={{ big: !!props.big }} data-kind={props.f.kind}>
      <Show
        when={props.f.thumb}
        fallback={
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d={KIND_ICON[props.f.kind]} />
          </svg>
        }
      >
        {(src) => <img src={src()} alt="" draggable={false} />}
      </Show>
    </span>
  );
}

/** Files from the iPhone: one with its actions, or several as chips. */
function FilesCard(props: { catalog: Catalog; store: ShortcutStore; p: ShortcutPush; close: () => void }): JSX.Element {
  const t = (k: string, a?: Args) => props.catalog.t(`shortcut.${k}`, a);
  const [note, setNote] = createSignal<string | null>(null);
  const keep = stable();
  const files = () => keep(props.p.files ?? []);
  const count = () => props.p.count ?? files().length;
  const last = () => files()[files().length - 1];
  const one = () => count() === 1 && files().length === 1;
  const view = () => chips(files(), count());
  const program = () => files().some((f) => f.program);
  const act = async (f: LandedFile, reveal: boolean) => {
    if (await props.store.openFile(f, reveal)) {
      props.store.clear();
      props.close();
    } else setNote(t("filesFailed"));
  };
  const dragOut = (e: DragEvent, f: LandedFile) => {
    // The system's own drag, as from Explorer and the Files page.
    e.preventDefault();
    props.store.drag(f);
  };
  return (
    <div class="sc scf" data-kind="files" data-many={one() ? undefined : ""}>
      <Show
        when={one()}
        fallback={
          <span class="sc-icon" aria-hidden="true">
            <svg viewBox="0 0 24 24">
              <path d={PHONE} />
            </svg>
          </span>
        }
      >
        <span class="scf-main" draggable={!!props.p.drag} onDragStart={(e) => dragOut(e, last())} title={props.p.drag ? t("filesDrag") : undefined}>
          <FileThumb f={last()} big />
        </span>
      </Show>
      <div class="sc-body">
        <Show when={count()} keyed>
          {(n) => (
            <span class="sc-title scf-title">
              {note() ?? (filesTitleKey(n) === "filesOne" ? t("filesOne") : t("filesMany", { count: n }))}
            </span>
          )}
        </Show>
        <Show
          when={one()}
          fallback={
            <>
            <div class="scf-chips" role="list">
              <For each={view().shown}>
                {(f) => (
                  <button
                    type="button"
                    role="listitem"
                    class="scf-chip"
                    data-program={f.program ? "" : undefined}
                    title={f.program ? `${f.name} · ${t("filesProgram")}` : f.name}
                    draggable={!!props.p.drag}
                    onDragStart={(e) => dragOut(e, f)}
                    onClick={() => void act(f, f.program)}
                  >
                    <FileThumb f={f} />
                  </button>
                )}
              </For>
              <Show when={view().more > 0}>
                <span class="scf-more">{t("filesMore", { count: view().more })}</span>
              </Show>
            </div>
            <span class="sc-url scf-names">{view().shown.map((f) => f.name).join(", ")}</span>
            </>
          }
        >
          <span class="sc-host scf-name" title={last().name}>
            {last().name}
          </span>
          <span class="sc-url">
            {props.catalog.bytes(last().size)}
            <Show when={props.p.drag && !last().program}> · {t("filesDrag")}</Show>
          </span>
        </Show>
        <Show when={program()}>
          <span class="scf-warn">{t("filesProgram")}</span>
        </Show>
      </div>
      <div class="sc-actions">
        <Show when={one() && !last().program}>
          <button class="pill primary" onClick={() => void act(last(), false)}>
            {t("open")}
          </button>
        </Show>
        <button class={`pill${one() && !last().program ? "" : " primary"}`} onClick={() => void act(last(), true)}>
          {t("filesReveal")}
        </button>
        <button
          class="pill"
          onClick={() => {
            props.store.clear();
            props.close();
          }}
        >
          {t("close")}
        </button>
      </div>
    </div>
  );
}

function Shortcut(props: { catalog: Catalog; store: ShortcutStore; close: () => void }): JSX.Element {
  const t = (k: string) => props.catalog.t(`shortcut.${k}`);
  const [note, setNote] = createSignal<string | null>(null);
  return (
    <>
    <Show when={props.store.pushed()?.kind === "files" ? props.store.pushed() : null}>
      {(p) => <FilesCard catalog={props.catalog} store={props.store} p={p()} close={props.close} />}
    </Show>
    <Show when={props.store.pushed()?.kind !== "files" ? props.store.pushed() : null}>
      {(p) => {
        const copy = async () => setNote((await props.store.copy()) ? t("copied") : t("copyFailed"));
        const open = async () => {
          if (await props.store.open()) {
            props.store.clear();
            props.close();
          } else setNote(t("openFailed"));
        };
        return (
          <div class="sc" data-kind={p().kind}>
            <span class="sc-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24">
                <path d={p().kind === "link" ? LINK : p().kind === "clipboard" ? CHECK : PHONE} />
              </svg>
            </span>
            <div class="sc-body">
              <span class="sc-title">
                {note() ?? t(p().handoff ? (p().kind === "link" ? "titleHandoff" : "titleHandoffText") : p().kind === "link" ? "titleLink" : p().kind === "clipboard" ? "titleClipboard" : "titleText")}
                <Show when={p().cut && !note()}>
                  <span class="sc-cut"> · {t("cut")}</span>
                </Show>
              </span>
              <Switch>
                <Match when={p().kind === "link"}>
                  <span class="sc-host">{hostOf(p().value)}</span>
                  <span class="sc-url">{p().value}</span>
                </Match>
                <Match when={true}>
                  <span class="sc-text">{p().value}</span>
                </Match>
              </Switch>
            </div>
            <div class="sc-actions">
              <Switch>
                <Match when={p().kind === "link"}>
                  <button class="pill primary" onClick={() => void open()}>
                    {t("open")}
                  </button>
                  <button class="pill" onClick={() => void copy()}>
                    {t("copy")}
                  </button>
                </Match>
                <Match when={p().kind === "text"}>
                  <button class="pill primary" onClick={() => void copy()}>
                    {t("copy")}
                  </button>
                </Match>
              </Switch>
              <button
                class="pill"
                onClick={() => {
                  props.store.clear();
                  props.close();
                }}
              >
                {t("close")}
              </button>
            </div>
          </div>
        );
      }}
    </Show>
    </>
  );
}
