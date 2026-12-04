// A new capture with what can be done with it (Settings › Top › "After a
// screenshot": Show actions). After Win+Shift+S or Print Screen the drop
// opens on its thumbnail for a few seconds — the pointer over it keeps it
// open — with Copy (it usually is on the clipboard already: a check says
// so), Edit (Snipping Tool's editor), Send to phone, Ask the AI and, while
// it is only on the clipboard, Save. A screen recording that was just saved
// shows the same way: Open, Show in folder, Send to phone.

import { createSignal, For, Show, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import type { RecordingStore } from "../../state/recording";
import { shotActions, shotSize, type ShotAction as ActionId, type ShotStore } from "../../state/shots";
import { countUp } from "../notch";
import type { ViewSpec } from "../Panel";
import "./shot.css";

export interface ShotHooks {
  /** The chat is on: "Ask the AI" attaches the picture there. */
  canAsk: () => boolean;
  ask: (path: string) => void;
  /** The phone is on: "Send to phone" picks a device. */
  canSend: () => boolean;
  send: (path: string) => void;
  close: () => void;
}

export function shotView(catalog: Catalog, store: ShotStore, recording: RecordingStore, hooks: ShotHooks): ViewSpec {
  return {
    id: "shot",
    size: { width: 420, height: 196 },
    render: () => <ShotPanel catalog={catalog} store={store} recording={recording} hooks={hooks} />,
  };
}

const ICONS: Record<ActionId, string> = {
  copy: "M9 4.5h8.5A2 2 0 0 1 19.5 6.5V15M6.5 8h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2Z",
  edit: "M14.5 5.5l4 4M4.5 19.5l1-4.5L15.8 4.7a1.6 1.6 0 0 1 2.3 0l1.2 1.2a1.6 1.6 0 0 1 0 2.3L9 18.5Z",
  send: "M8.5 3.5h7a1.5 1.5 0 0 1 1.5 1.5v14a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 7 19V5a1.5 1.5 0 0 1 1.5-1.5ZM12 14.5V8.5M9.5 11 12 8.5l2.5 2.5",
  ask: "M12 3.5l1.6 4.4 4.4 1.6-4.4 1.6L12 15.5l-1.6-4.4L6 9.5l4.4-1.6ZM18 15l.8 2.2L21 18l-2.2.8L18 21l-.8-2.2L15 18l2.2-.8Z",
  save: "M12 4v10.5M7.5 10.5 12 15l4.5-4.5M5 19.5h14",
  open: "M14 4.5h5.5V10M19.5 4.5 11 13M17 14v4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 5 18V9a1.5 1.5 0 0 1 1.5-1.5h4",
  reveal: "M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z",
};

function ShotPanel(props: { catalog: Catalog; store: ShotStore; recording: RecordingStore; hooks: ShotHooks }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`shot.${k}`, a);
  const [note, setNote] = createSignal<string | null>(null);
  const [done, setDone] = createSignal<ActionId | null>(null);
  const [busy, setBusy] = createSignal<ActionId | null>(null);
  let timer = 0;
  const say = (text: string, ok: ActionId | null = null) => {
    setNote(text);
    setDone(ok);
    window.clearTimeout(timer);
    timer = window.setTimeout(() => {
      setNote(null);
      setDone(null);
    }, 3200);
  };
  const run = async (id: ActionId) => {
    if (busy()) return;
    setBusy(id);
    try {
      switch (id) {
        case "copy": {
          const r = await props.store.copy();
          if (r) say(t(r === "already" ? "copiedAlready" : "copied"), "copy");
          else say(t("error.copy"));
          break;
        }
        case "edit":
          if (await props.store.edit()) props.hooks.close();
          else say(t("error.edit"));
          break;
        case "save": {
          const where = await props.store.save();
          if (where) say(t("saved"), "save");
          else say(t("error.save"));
          break;
        }
        case "send":
        case "ask": {
          const path = await props.store.file();
          if (!path) say(t("error.gone"));
          else if (id === "send") props.hooks.send(path);
          else props.hooks.ask(path);
          break;
        }
        case "open":
        case "reveal":
          if (await props.store.open(id === "reveal")) props.hooks.close();
          else say(t("error.gone"));
          break;
      }
    } finally {
      setBusy(null);
    }
  };
  // A recording being finished, before its thumbnail arrives.
  const saving = () => props.recording.status().state === "saving" && props.store.current()?.kind !== "video";
  return (
    <Show
      when={!saving() && props.store.current()}
      fallback={
        <div class="sh sh-saving" role="status">
          <span class="sh-thumb sh-thumb-wait" aria-hidden="true">
            <span class="sh-spinner" />
          </span>
          <div class="sh-text">
            <span class="sh-kind">{t("recording")}</span>
            <span class="sh-name">{t("savingVideo")}</span>
          </div>
        </div>
      }
    >
      {(s) => (
        <div class="sh" data-kind={s().kind}>
          <div class="sh-top">
            <span
              class="sh-thumb"
              draggable={s().drag}
              title={s().drag ? t("dragHint") : undefined}
              onDragStart={(e) => {
                // The system's own drag, as from Explorer (lands in any app).
                e.preventDefault();
                props.store.drag();
              }}
            >
              <Show when={s().thumb} fallback={<span class="sh-thumb-none" />}>
                {(src) => <img src={src()} alt="" draggable={false} />}
              </Show>
              <Show when={s().kind === "video"}>
                <span class="sh-play" aria-hidden="true">
                  <svg viewBox="0 0 24 24">
                    <path d="M9 7.2v9.6a.8.8 0 0 0 1.2.7l7.6-4.8a.8.8 0 0 0 0-1.4l-7.6-4.8A.8.8 0 0 0 9 7.2Z" />
                  </svg>
                </span>
                <Show when={s().durationMs !== null}>
                  <span class="sh-duration">{countUp(s().durationMs ?? 0)}</span>
                </Show>
              </Show>
            </span>
            <div class="sh-text">
              <span class="sh-kind">{t(s().kind === "video" ? "recordingSaved" : s().path ? "titleSaved" : "title")}</span>
              <span class="sh-name" title={s().name || undefined}>
                {s().name || t("onClipboard")}
              </span>
              <span class="sh-meta">
                {[
                  shotSize(s()),
                  s().kind === "video" ? t(s().audio ? "withSound" : "noSound") : s().clipboard && s().name ? t("alsoClipboard") : "",
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
              <Show when={note()}>
                <span class="sh-note" role="status">
                  {note()}
                </span>
              </Show>
            </div>
          </div>
          <div class="sh-actions" role="group" aria-label={t("actions")}>
            <For each={shotActions(s(), { ask: props.hooks.canAsk(), send: props.hooks.canSend() })}>
              {(id, i) => (
                <button
                  class="sh-act"
                  style={{ "--i": i() }}
                  data-done={done() === id ? "" : undefined}
                  disabled={busy() !== null && busy() !== id}
                  aria-busy={busy() === id}
                  onClick={() => void run(id)}
                >
                  <span class="sh-icon" aria-hidden="true">
                    <Show
                      when={done() === id}
                      fallback={
                        <svg viewBox="0 0 24 24">
                          <path d={ICONS[id]} />
                        </svg>
                      }
                    >
                      <svg viewBox="0 0 24 24">
                        <path d="M6.5 12.5l3.5 3.5 7.5-8" />
                      </svg>
                    </Show>
                  </span>
                  <span class="sh-label">{t(`action.${id}`)}</span>
                </button>
              )}
            </For>
          </div>
        </div>
      )}
    </Show>
  );
}
