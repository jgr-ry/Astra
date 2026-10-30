// The microphone next to a text field (the chat, the palette): a click and
// the user speaks; the words land in the field, to be checked and sent like
// typed text (never sent by themselves). The first time, a choice of model to
// download (it runs on the PC; the voice never leaves it).

import { createSignal, onCleanup, Show, type JSX } from "solid-js";
import { Portal } from "solid-js/web";
import type { Catalog } from "./i18n";
import type { DictationStore } from "../state/dictation";
import "./mic.css";

const MIC =
  "M12 3.5a3 3 0 0 0-3 3V12a3 3 0 0 0 6 0V6.5a3 3 0 0 0-3-3ZM6.5 11.2a.9.9 0 0 1 .9.9 4.6 4.6 0 0 0 9.2 0 .9.9 0 0 1 1.8 0 6.4 6.4 0 0 1-5.5 6.33V20.5h2.3a.9.9 0 0 1 0 1.8H8.8a.9.9 0 0 1 0-1.8h2.3v-2.07a6.4 6.4 0 0 1-5.5-6.33.9.9 0 0 1 .9-.9Z";

export function MicButton(props: {
  store: DictationStore;
  owner: "chat" | "palette";
  catalog: Catalog;
  /** The words, for the field. */
  onText: (text: string) => void;
  /** Where the first-time choice and the notes go: an element of the view,
   *  in its flow, so the panel grows to show them (a card floating off the
   *  button would be cut by the panel's edge). */
  slot: () => HTMLElement | undefined;
  class?: string;
}): JSX.Element {
  const t = (k: string, v?: Record<string, string | number>) => props.catalog.t(`dictation.${k}`, v);
  const s = () => props.store.status();
  const mine = () => props.store.owner() === props.owner;
  const listening = () => mine() && s().phase === "listening";
  const writing = () => mine() && s().phase === "transcribing";
  const [choosing, setChoosing] = createSignal(false);
  const [note, setNote] = createSignal<string | null>(null);
  let noteTimer = 0;
  const say = (code: string) => {
    window.clearTimeout(noteTimer);
    setNote(t(`error.${code}`));
    noteTimer = window.setTimeout(() => setNote(null), 4000);
  };
  /** The view is still there: words that come after it went are dropped. */
  let alive = true;
  // The panel closing (or the view going) drops a dictation half heard.
  onCleanup(() => {
    alive = false;
    window.clearTimeout(noteTimer);
    if (mine()) props.store.discard();
  });

  const percent = () => {
    const d = s().download;
    return d && d.total > 0 ? Math.min(100, Math.floor((d.done / d.total) * 100)) : 0;
  };
  const click = async () => {
    setNote(null);
    if (s().download) return;
    if (listening()) return props.store.stop();
    if (writing() || props.store.owner()) return;
    if (!s().model) return setChoosing(!choosing());
    const r = await props.store.start(props.owner);
    if (!alive) return;
    if ("text" in r) props.onText(r.text);
    else if (r.error !== "discarded") say(r.error);
  };
  const get = async (model: "fast" | "better") => {
    setChoosing(false);
    const error = await props.store.download(model);
    if (alive && error && error !== "cancelled") say(error);
  };
  const label = () =>
    s().download ? t("downloading", { percent: percent() }) : listening() ? t("stop") : writing() ? t("transcribing") : t("mic");

  return (
    <Show when={s().available}>
      <span class={`mic-wrap ${props.class ?? ""}`}>
        <button
          class="mic"
          data-state={s().download ? "download" : listening() ? "listening" : writing() ? "writing" : undefined}
          style={{ "--level": listening() ? props.store.level().toFixed(2) : "0", "--done": `${percent()}%` }}
          aria-label={label()}
          title={label()}
          aria-pressed={listening()}
          aria-expanded={!s().model && !s().download ? choosing() : undefined}
          onClick={() => void click()}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d={MIC} />
          </svg>
        </button>
        <Show when={choosing() && !s().model}>
          <Portal mount={props.slot()}>
          <div class="mic-choose" role="dialog" aria-label={t("chooser.title")}>
            <b>{t("chooser.title")}</b>
            <p>{t("chooser.text")}</p>
            <button class="mic-model" onClick={() => void get("better")}>
              <span>{t("chooser.better")}</span>
              <small>{t("chooser.betterHint")}</small>
            </button>
            <button class="mic-model" onClick={() => void get("fast")}>
              <span>{t("chooser.fast")}</span>
              <small>{t("chooser.fastHint")}</small>
            </button>
            <button class="mic-later" onClick={() => setChoosing(false)}>
              {t("chooser.later")}
            </button>
          </div>
          </Portal>
        </Show>
        <Show when={note()}>
          {(n) => (
            <Portal mount={props.slot()}>
              <p class="mic-note" role="status">
                {n()}
              </p>
            </Portal>
          )}
        </Show>
      </span>
    </Show>
  );
}
