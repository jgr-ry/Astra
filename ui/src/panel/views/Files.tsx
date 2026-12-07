// The Files page (ADR 0015): screenshots, downloads, what the phone sent and
// the iPhone's photos (iCloud for Windows, «Del iPhone»), newest first, each with what can be done with it. A picture's text can be
// copied (read on the PC), anything can go to the chat or be dragged to
// another app; programs are only shown in their folder, never opened from here.
// When one arrives, the drop opens on it alone (`fileArrivedView`).

import { leave } from "../../shared/leave";
import { createSignal, For, Show, type JSX } from "solid-js";
import type { RecentFile } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { FilesStore } from "../../state/files";
import type { ViewSpec } from "../Panel";
import "./files.css";

const ROW = 56;
const MAX_HEIGHT = 440;

export interface FileHooks {
  /** The chat is on: "Ask the AI" sends the file there. */
  canAsk: () => boolean;
  ask: (f: RecentFile) => void;
  close: () => void;
  /** The phone is on: "Send to phone" picks a device. */
  canSend: () => boolean;
  send: (f: RecentFile) => void;
  /** A part of the screen can be captured here (screenshots on, a screen ASTRA may read). */
  canSnip: () => boolean;
  snip: () => void;
  /** The screen can be recorded here (Windows, the feature on). */
  canRecord?: () => boolean;
  /** A recording is going on (the button stops it). */
  recording?: () => boolean;
  record?: () => void;
}

export function filesView(catalog: Catalog, store: FilesStore, hooks: FileHooks): ViewSpec {
  return {
    id: "files",
    get size() {
      const n = Math.max(1, store.items().length);
      return { width: 440, height: Math.min(MAX_HEIGHT, 66 + n * ROW + 20) };
    },
    render: () => <FilesPanel catalog={catalog} store={store} hooks={hooks} />,
  };
}

export function fileArrivedView(catalog: Catalog, store: FilesStore, hooks: FileHooks & { seeAll: () => void }): ViewSpec {
  return {
    id: "fileArrived",
    get size() {
      return { width: 440, height: store.arrived()?.image ? 168 : 128 };
    },
    render: () => <Arrived catalog={catalog} store={store} hooks={hooks} />,
  };
}

const EXT = (name: string) => (name.includes(".") ? name.split(".").pop()!.slice(0, 4).toUpperCase() : "");

/** A small picture of the file: its thumbnail, or its extension on a tile. A
 *  picture Windows cannot draw (an iPhone's HEIC without Microsoft's HEIF
 *  extension) gets a generic photo with its extension: still draggable. */
function Preview(props: { store: FilesStore; f: RecentFile; big?: boolean }): JSX.Element {
  const fallback = () =>
    props.f.image ? (
      <span class="fl-ext fl-photo">
        <svg viewBox="0 0 24 24">
          <path d="M5 5.5h14A1.5 1.5 0 0 1 20.5 7v10a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 17V7A1.5 1.5 0 0 1 5 5.5Zm0 1.5v8.6l3.7-3.7 2.8 2.8 4.3-4.3 3.2 3.2V7Zm4 1.2a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2Z" />
        </svg>
        <span>{EXT(props.f.name)}</span>
      </span>
    ) : (
      <span class="fl-ext">{EXT(props.f.name) || "?"}</span>
    );
  return (
    <span class="fl-preview" classList={{ "fl-big": !!props.big }} aria-hidden="true">
      <Show when={props.store.thumb(props.f.path)} fallback={fallback()}>
        {(src) => <img src={src()} alt="" draggable={false} />}
      </Show>
    </span>
  );
}

/** What can be done with a file, and a line saying what just happened. */
function useActions(catalog: Catalog, store: FilesStore, hooks: FileHooks) {
  const t = (k: string, a?: Record<string, string | number>) => catalog.t(`files.${k}`, a);
  const [note, setNote] = createSignal<string | null>(null);
  const [reading, setReading] = createSignal<string | null>(null);
  let timer = 0;
  const say = (text: string) => {
    setNote(text);
    window.clearTimeout(timer);
    timer = window.setTimeout(() => setNote(null), 4500);
  };
  return {
    t,
    note,
    reading,
    async copyText(f: RecentFile) {
      setReading(f.path);
      const r = await store.text(f);
      setReading(null);
      if (r.ok) say(t("copied", { count: r.text.length }));
      else say(t(`error.${["noText", "noLanguage", "tooBig", "gone"].includes(r.error) ? r.error : "other"}`));
    },
    async open(f: RecentFile, reveal: boolean) {
      if (!(await store.open(f, reveal))) say(t("error.gone"));
      else hooks.close();
    },
  };
}

function Buttons(props: { catalog: Catalog; store: FilesStore; hooks: FileHooks; f: RecentFile; a: ReturnType<typeof useActions> }): JSX.Element {
  const t = props.a.t;
  return (
    <>
      <Show when={props.f.image && props.store.ocr()}>
        <button class="fl-btn" disabled={props.a.reading() === props.f.path} onClick={() => void props.a.copyText(props.f)}>
          {props.a.reading() === props.f.path ? t("reading") : t("copyText")}
        </button>
      </Show>
      <Show when={props.hooks.canAsk()}>
        <button class="fl-btn" onClick={() => props.hooks.ask(props.f)}>
          {t("ask")}
        </button>
      </Show>
      <Show
        when={!props.f.program}
        fallback={
          <button class="fl-btn" title={t("programHint")} onClick={() => void props.a.open(props.f, true)}>
            {t("reveal")}
          </button>
        }
      >
        <button class="fl-btn" onClick={() => void props.a.open(props.f, false)}>
          {t("open")}
        </button>
        <button class="fl-icon" aria-label={t("reveal")} title={t("reveal")} onClick={() => void props.a.open(props.f, true)}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z" />
          </svg>
        </button>
      </Show>
      <Show when={props.hooks.canSend()}>
        <button class="fl-icon" aria-label={t("sendPhone")} title={t("sendPhone")} onClick={() => props.hooks.send(props.f)}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M8 2.5h8A1.5 1.5 0 0 1 17.5 4v16a1.5 1.5 0 0 1-1.5 1.5H8A1.5 1.5 0 0 1 6.5 20V4A1.5 1.5 0 0 1 8 2.5Zm0 1.6V19.9h8V4.1Zm4 3.4 3 3-1.1 1.1-1.1-1.1V15h-1.6v-4.5l-1.1 1.1L9 10.5Z" />
          </svg>
        </button>
      </Show>
    </>
  );
}

function sourceLabel(t: (k: string) => string, f: RecentFile): string {
  return t(`source.${f.source}`);
}

function FilesPanel(props: { catalog: Catalog; store: FilesStore; hooks: FileHooks }): JSX.Element {
  const a = useActions(props.catalog, props.store, props.hooks);
  const t = a.t;
  return (
    <div class="fl">
      <div class="fl-head">
        <span class="fl-title">{t("title")}</span>
        <Show when={props.store.canDrag() && props.store.items().length > 0}>
          <span class="fl-hint">{t("dragHint")}</span>
        </Show>
        <span class="fl-tools">
          <Show when={props.hooks.canRecord?.()}>
            <button
              class="fl-snip fl-record"
              data-on={props.hooks.recording?.() ? "" : undefined}
              onClick={() => props.hooks.record?.()}
              title={props.hooks.recording?.() ? t("recordStopHint") : t("recordHint")}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <circle cx="12" cy="12" r="8" />
                <circle class="fl-record-dot" cx="12" cy="12" r="4" />
              </svg>
              {props.hooks.recording?.() ? t("recordStop") : t("record")}
            </button>
          </Show>
          <Show when={props.hooks.canSnip()}>
            <button class="fl-snip" onClick={() => props.hooks.snip()} title={t("snipHint")}>
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M6.5 3.5v13a1 1 0 0 0 1 1h13M3.5 6.5h13a1 1 0 0 1 1 1v13" />
              </svg>
              {t("snip")}
            </button>
          </Show>
        </span>
      </div>
      <Show when={a.note()}>
        <div class="fl-note" role="status">
          {a.note()}
        </div>
      </Show>
      <div class="fl-list scrolls" role="list">
        <Show when={props.store.items().length > 0} fallback={<div class="fl-empty">{t("empty")}</div>}>
          <For each={props.store.items()}>
            {(f, i) => (
              <div
                class="fl-row"
                style={{ "--i": i() }}
                role="listitem"
                draggable={props.store.canDrag()}
                onDragStart={(e) => {
                  // The system's own drag, as from Explorer (lands in any app).
                  e.preventDefault();
                  props.store.drag(f);
                }}
              >
                <Preview store={props.store} f={f} />
                <div class="fl-body">
                  <span class="fl-name" title={f.name}>
                    {f.name}
                  </span>
                  <span class="fl-meta">
                    {sourceLabel(t, f)} · {props.catalog.bytes(f.size)} · {props.catalog.ago(f.at, Date.now(), "short")}
                  </span>
                </div>
                <div class="fl-actions">
                  <Buttons catalog={props.catalog} store={props.store} hooks={props.hooks} f={f} a={a} />
                  <button class="fl-icon" aria-label={t("forget")} title={t("forget")} onClick={(e) => leave([e.currentTarget.closest(".fl-row")], () => props.store.forget(f))}>
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d="M7.4 6 6 7.4 10.6 12 6 16.6 7.4 18l4.6-4.6 4.6 4.6 1.4-1.4-4.6-4.6L18 7.4 16.6 6 12 10.6Z" />
                    </svg>
                  </button>
                </div>
              </div>
            )}
          </For>
        </Show>
      </div>
    </div>
  );
}

function Arrived(props: { catalog: Catalog; store: FilesStore; hooks: FileHooks & { seeAll: () => void } }): JSX.Element {
  const a = useActions(props.catalog, props.store, props.hooks);
  const t = a.t;
  return (
    <Show when={props.store.arrived()}>
      {(f) => (
        <div class="fl-one">
          <div
            class="fl-one-main"
            draggable={props.store.canDrag()}
            onDragStart={(e) => {
              e.preventDefault();
              props.store.drag(f());
            }}
          >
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
            <Show when={a.note()}>
              <span class="fl-one-note" role="status">
                {a.note()}
              </span>
            </Show>
            <span class="fl-grow" />
            <Buttons catalog={props.catalog} store={props.store} hooks={props.hooks} f={f()} a={a} />
            <Show when={props.store.items().length > 1}>
              <button class="fl-btn" onClick={() => props.hooks.seeAll()}>
                {t("seeAll")}
              </button>
            </Show>
          </div>
        </div>
      )}
    </Show>
  );
}
