// Ask Claude from the drop: a question field and the conversation, the answer
// written in as it streams. The panel grows with the text, up to a limit.

import { createEffect, createSignal, Index, on, onCleanup, onMount, Show, type Accessor, type JSX } from "solid-js";
import { chatBridge, settingsBridge } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { ChatStore } from "../../state/chat";
import type { ViewSpec } from "../Panel";
import "./chat.css";

const WIDTH = 540;
const MIN_HEIGHT = 112;
const MAX_HEIGHT = 400;
/** Space above and below the scrolling conversation. */
const CHROME = 112;

export function chatView(catalog: Catalog, chat: ChatStore, open: Accessor<boolean>, close: () => void, dragging: Accessor<boolean>): ViewSpec {
  const [height, setHeight] = createSignal(MIN_HEIGHT);
  return {
    id: "chat",
    get size() {
      return { width: WIDTH, height: height() };
    },
    // Typing or waiting for an answer: the mouse may be anywhere.
    get stay() {
      return chat.busy() || chat.messages().length > 0;
    },
    render: () => <ChatPanel catalog={catalog} chat={chat} open={open} close={close} onHeight={setHeight} dragging={dragging} />,
  };
}

function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

function ChatPanel(props: {
  catalog: Catalog;
  chat: ChatStore;
  open: Accessor<boolean>;
  close: () => void;
  onHeight: (h: number) => void;
  dragging: Accessor<boolean>;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.catalog.t(k, a);
  let input!: HTMLTextAreaElement;
  let scroller: HTMLDivElement | undefined;
  let inner: HTMLDivElement | undefined;
  const [draft, setDraft] = createSignal("");
  let focusable = false;

  const setFocusable = (on: boolean) => {
    if (focusable === on) return;
    focusable = on;
    void chatBridge.setFocusable(on);
  };

  // Typing needs the keyboard: the drop takes it only while the user is in the field.
  const takeKeyboard = () => {
    setFocusable(true);
    requestAnimationFrame(() => input?.focus());
  };

  createEffect(
    on(props.open, (o) => {
      if (!o) setFocusable(false);
    }),
  );
  onCleanup(() => setFocusable(false));

  // The panel follows the conversation's height; the newest text stays in view.
  // The thread only exists once a key is set, so it is observed when it appears.
  const ro = new ResizeObserver(() => {
    if (!inner?.isConnected) return;
    const content = inner.scrollHeight;
    props.onHeight(Math.round(Math.min(MAX_HEIGHT, Math.max(MIN_HEIGHT, content + CHROME))));
    if (scroller) scroller.scrollTop = scroller.scrollHeight;
  });
  onCleanup(() => ro.disconnect());
  onMount(() => props.chat.refreshKey());

  const send = () => {
    const q = draft();
    if (!q.trim()) return;
    setDraft("");
    input.style.height = "";
    void props.chat.send(q);
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      send();
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (props.chat.busy()) props.chat.cancel();
      else {
        setFocusable(false);
        props.close();
      }
    }
  };

  // Rust answers with short codes; anything unknown reads as a generic failure.
  const ERRORS: Record<string, string> = {
    "no-key": "noKey",
    refusal: "refusal",
    "too-large": "tooLarge",
    unsupported: "unsupported",
    unreadable: "unreadable",
    "not-dropped": "notDropped",
    network: "network",
    unauthorized: "badKey",
    rateLimited: "rateLimited",
    overloaded: "overloaded",
    billing: "billing",
    tooLong: "tooLong",
    empty: "empty",
    disabled: "disabled",
  };
  const errorText = (e?: string) => t(`chat.error.${(e && ERRORS[e]) || "generic"}`);

  return (
    <div class="chat" data-dragging={props.dragging() ? "" : undefined}>
      <div class="chat-dropzone" aria-hidden={!props.dragging()}>
        {t("chat.dropHere")}
      </div>
      <Show
        when={props.chat.keyPresent() !== false}
        fallback={
          <div class="chat-nokey">
            <p>{t("chat.noKey")}</p>
            <button class="pill primary" onClick={() => void settingsBridge.open("ai")}>
              {t("chat.openSettings")}
            </button>
          </div>
        }
      >
        <div class="chat-ask">
          <svg class="chat-spark" viewBox="0 0 24 24" aria-hidden="true">
            <path d="M12 3l1.9 5.3L19 10l-5.1 1.7L12 17l-1.9-5.3L5 10l5.1-1.7Z" />
          </svg>
          <textarea
            ref={input}
            rows={1}
            class="chat-input"
            placeholder={props.chat.attachment() ? t("chat.placeholderFile") : t("chat.placeholder")}
            value={draft()}
            onPointerDown={takeKeyboard}
            onFocus={takeKeyboard}
            onInput={(e) => {
              setDraft(e.currentTarget.value);
              e.currentTarget.style.height = "";
              e.currentTarget.style.height = `${Math.min(66, e.currentTarget.scrollHeight)}px`;
            }}
            onKeyDown={onKey}
          />
          <Show
            when={props.chat.busy()}
            fallback={
              <button class="chat-send" aria-label={t("chat.send")} disabled={!draft().trim()} onClick={send}>
                <svg viewBox="0 0 24 24">
                  <path d="M12 19V5M6 11l6-6 6 6" />
                </svg>
              </button>
            }
          >
            <button class="chat-send chat-stop" aria-label={t("chat.stop")} onClick={() => props.chat.cancel()}>
              <svg viewBox="0 0 24 24">
                <rect x="7" y="7" width="10" height="10" rx="2" />
              </svg>
            </button>
          </Show>
        </div>

        <Show when={props.chat.attachment()}>
          {(path) => (
            <div class="chat-file">
              <span>{fileName(path())}</span>
              <button aria-label={t("chat.removeFile")} onClick={() => props.chat.attach(null)}>
                ×
              </button>
            </div>
          )}
        </Show>

        <div class="chat-scroll scrolls" ref={scroller} aria-live="polite">
          <div
            class="chat-thread"
            ref={(el) => {
              inner = el;
              ro.observe(el);
            }}
          >
            {/* Index, not For: a streamed reply updates one row in place
                instead of rebuilding it on every word (no flicker, the
                selection survives). */}
            <Index each={props.chat.messages()}>
              {(m) => (
                <div class="chat-msg" data-role={m().role} data-status={m().status}>
                  <Show when={m().status === "searching" && !m().text}>
                    <span class="chat-searching">{t("chat.searching")}</span>
                  </Show>
                  <Show when={m().status === "streaming" && !m().text}>
                    <span class="chat-dots" role="status" aria-label={t("chat.thinking")}>
                      <i />
                      <i />
                      <i />
                    </span>
                  </Show>
                  {m().text}
                  <Show when={m().status === "error"}>
                    <span class="chat-error" role="alert">
                      {errorText(m().error)}
                    </span>
                  </Show>
                </div>
              )}
            </Index>
          </div>
        </div>

        <Show when={props.chat.messages().length > 0 && !props.chat.busy()}>
          <button class="chat-new" onClick={() => props.chat.reset()}>
            {t("chat.new")}
          </button>
        </Show>
      </Show>
    </div>
  );
}
