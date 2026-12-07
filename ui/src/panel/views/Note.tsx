// The quick note (ADR 0021): one scrap of text always a click away — type,
// and it is kept; copy it, clear it, or (with «Notas para el iPhone» on,
// Settings › iPhone › Atajos) send it to wait for the iPhone's Notes. The field takes the keyboard only
// while the user is in it, and the panel stays open while they type.

import { createEffect, createSignal, on, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import type { Catalog } from "../../shared/i18n";
import { keyboard } from "../../shared/keyboard";
import { MAX_CHARS, type NoteStore } from "../../state/note";
import type { ViewSpec } from "../Panel";
import "./note.css";

const WIDTH = 420;
const HEIGHT = 248;

/** `toIphone`: queues the note for the iPhone, when that is on (else null). */
export type ToIphone = () => (() => Promise<boolean>) | null;

export function noteView(
  catalog: Catalog,
  note: NoteStore,
  open: Accessor<boolean>,
  focusRequested: Accessor<boolean>,
  focusHandled: () => void,
  toIphone: ToIphone = () => null,
): ViewSpec {
  const [typing, setTyping] = createSignal(false);
  return {
    id: "note",
    size: { width: WIDTH, height: HEIGHT },
    get stay() {
      return typing();
    },
    render: () => <QuickNote catalog={catalog} note={note} open={open} typing={setTyping} focusRequested={focusRequested} focusHandled={focusHandled} toIphone={toIphone} />,
  };
}

function QuickNote(props: {
  catalog: Catalog;
  note: NoteStore;
  open: Accessor<boolean>;
  typing: (on: boolean) => void;
  focusRequested: Accessor<boolean>;
  focusHandled: () => void;
  toIphone: ToIphone;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.catalog.t(`note.${k}`, a);
  let area!: HTMLTextAreaElement;
  const kb = keyboard.owner("note");
  const take = () => {
    if (!kb.held()) kb.claim();
    props.typing(true);
  };
  const give = () => {
    kb.release();
    props.typing(false);
    void props.note.flush();
  };
  createEffect(on(props.open, (o) => !o && give()));
  onCleanup(give);
  // Opened to write (the shortcut, the palette): ready to type.
  createEffect(() => {
    if (!props.focusRequested()) return;
    props.focusHandled();
    take();
    requestAnimationFrame(() => {
      area?.focus();
      area?.setSelectionRange(area.value.length, area.value.length);
    });
  });
  const [copied, setCopied] = createSignal(false);
  const copy = () => {
    if (!props.note.text()) return;
    void props.note.copy().then((ok) => {
      if (!ok) return;
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    });
  };
  const [sent, setSent] = createSignal<"sent" | "failed" | null>(null);
  const send = () => {
    const go = props.toIphone();
    if (!go || !props.note.text()) return;
    void go().then((ok) => {
      setSent(ok ? "sent" : "failed");
      window.setTimeout(() => setSent(null), 1600);
    });
  };
  const when = () => {
    const at = props.note.updatedAt();
    if (!at) return t("empty");
    const d = new Date(at);
    const sameDay = d.toDateString() === new Date().toDateString();
    return t("saved", { when: props.catalog.date(d, sameDay ? { hour: "numeric", minute: "2-digit" } : { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" }) });
  };
  return (
    <div class="qn">
      <textarea
        ref={area}
        class="qn-area scrolls"
        value={props.note.text()}
        placeholder={t("placeholder")}
        aria-label={t("title")}
        spellcheck={false}
        // The store keeps this much: past it, what was typed showed but was never kept.
        maxLength={MAX_CHARS}
        onInput={(e) => props.note.edit(e.currentTarget.value)}
        onFocus={take}
        onBlur={give}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.preventDefault();
            area.blur();
          }
        }}
      />
      <div class="qn-foot">
        <Show when={props.note.failed()} fallback={<span class="qn-when">{when()}</span>}>
          <span class="qn-when" data-failed="" role="alert">
            {t("failed")}
          </span>
        </Show>
        <Show when={props.note.text()}>
          <Show when={props.toIphone()}>
            <button class="qn-btn qn-iphone" data-sent={sent() ?? undefined} title={t("toIphoneHint")} onClick={send}>
              {sent() === "sent" ? t("toIphoneSent") : sent() === "failed" ? t("toIphoneFailed") : t("toIphone")}
            </button>
          </Show>
          <button class="qn-btn" onClick={copy}>
            {copied() ? t("copied") : t("copy")}
          </button>
          <button class="qn-btn" onClick={() => props.note.clear()}>
            {t("clear")}
          </button>
        </Show>
      </div>
    </div>
  );
}
