// Ask an AI from the drop (Claude, or another one set up in Settings): a
// question field and the conversation, the answer written in as it streams.
// The name above the field picks the AI; each answer says who wrote it, and
// which AI could not (out of credit…) when another one stepped in.

import { createEffect, createSignal, Index, on, onCleanup, onMount, Show, type Accessor, type JSX } from "solid-js";
import { settingsBridge, type AiConfig, type AiProviderId } from "../../shared/bridge";
import { keyboard } from "../../shared/keyboard";
import { AI_NAMES, aiLabel, isLocal } from "../../shared/ai";
import type { Catalog } from "../../shared/i18n";
import type { ChatStore } from "../../state/chat";
import type { ViewSpec } from "../Panel";
import "./chat.css";

const WIDTH = 540;
const MIN_HEIGHT = 112;
const MAX_HEIGHT = 400;
/** Space above and below the scrolling conversation. */
const CHROME = 112;

/** What the chat needs to know about the AIs (from the settings snapshot). */
export interface AiChoice {
  config: Accessor<AiConfig | null>;
  keys: Accessor<Record<string, boolean>>;
  models: Accessor<{ tag: string; name: string }[]>;
}

export function chatView(
  catalog: Catalog,
  chat: ChatStore,
  open: Accessor<boolean>,
  close: () => void,
  dragging: Accessor<boolean>,
  ai: AiChoice,
): ViewSpec {
  const [height, setHeight] = createSignal(MIN_HEIGHT);
  return {
    id: "chat",
    get size() {
      return { width: WIDTH, height: height() };
    },
    // Typing (even the first question) or waiting for an answer: the mouse
    // may be anywhere.
    get stay() {
      return chat.busy() || chat.messages().length > 0 || chat.draft().trim().length > 0;
    },
    render: () => <ChatPanel catalog={catalog} chat={chat} open={open} close={close} onHeight={setHeight} dragging={dragging} ai={ai} />,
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
  ai: AiChoice;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.catalog.t(k, a);
  const [choosing, setChoosing] = createSignal(false);
  const active = () => props.ai.config()?.active ?? "anthropic";
  // The AIs the user switched on, in their order; a cloud one without a key is
  // shown but cannot be picked.
  const choices = () => (props.ai.config()?.providers ?? []).filter((p) => p.enabled || p.id === active());
  const ready = (id: AiProviderId) => isLocal(id) || props.ai.keys()[id] === true;
  const pick = (id: AiProviderId) => {
    const c = props.ai.config();
    setChoosing(false);
    if (c && id !== c.active) void settingsBridge.set("ai", { ...c, active: id });
  };
  let input!: HTMLTextAreaElement;
  let scroller: HTMLDivElement | undefined;
  let inner: HTMLDivElement | undefined;
  // The draft lives in the store: the view can be swapped out (a permission
  // request takes the panel) and back without losing what was typed.
  const draft = props.chat.draft;
  const setDraft = props.chat.setDraft;
  const kb = keyboard.owner("chat");

  // Typing needs the keyboard: the drop takes it only while the user is in the field.
  const takeKeyboard = () => {
    if (!kb.held()) kb.claim();
    requestAnimationFrame(() => input?.focus());
  };

  createEffect(
    on(props.open, (o) => {
      if (!o) kb.release();
    }),
  );
  onCleanup(() => kb.release());
  // Opened from the keyboard (the palette's "New conversation"): ready to type.
  createEffect(() => {
    if (props.chat.focusRequested()) {
      props.chat.focusHandled();
      // Without an AI there is no field: nothing to type into.
      if (props.chat.keyPresent() !== false) takeKeyboard();
    }
  });

  // The panel follows the conversation's height; the newest text stays in view.
  // The thread only exists once a key is set, so it is observed when it appears.
  // Measured on the next frame: resizing the panel from inside the observer's
  // own callback would trigger it again in the same frame ("ResizeObserver
  // loop completed with undelivered notifications").
  let frame = 0;
  const ro = new ResizeObserver(() => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (!inner?.isConnected) return;
      const content = inner.scrollHeight;
      props.onHeight(Math.round(Math.min(MAX_HEIGHT, Math.max(MIN_HEIGHT, content + CHROME))));
      if (scroller) scroller.scrollTop = scroller.scrollHeight;
    });
  });
  onCleanup(() => {
    ro.disconnect();
    cancelAnimationFrame(frame);
  });
  onMount(() => props.chat.refreshKey());

  const send = () => {
    const q = draft();
    // While an answer is coming the question stays in the field (Enter
    // would otherwise clear it and the store would drop it).
    if (!q.trim() || props.chat.busy()) return;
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
        kb.release();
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
    noKey: "noKey",
    noModel: "noModel",
    model: "model",
    offline: "offline",
    fileUnsupported: "fileUnsupported",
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
          <button
            class="chat-ai"
            aria-haspopup="listbox"
            aria-expanded={choosing()}
            aria-label={t("chat.chooseAi", { name: AI_NAMES[active()] })}
            title={t("chat.chooseAi", { name: AI_NAMES[active()] })}
            onClick={() => setChoosing(!choosing())}
          >
            <svg class="chat-spark" viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 3l1.9 5.3L19 10l-5.1 1.7L12 17l-1.9-5.3L5 10l5.1-1.7Z" />
            </svg>
            <span>{AI_NAMES[active()]}</span>
          </button>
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

        <Show when={choosing()}>
          <div class="chat-ais" role="listbox" aria-label={t("chat.ais")}>
            <Index each={choices()}>
              {(p) => (
                <button
                  class="chat-ai-option"
                  role="option"
                  aria-selected={p().id === active()}
                  data-on={p().id === active() ? "" : undefined}
                  disabled={!ready(p().id)}
                  onClick={() => pick(p().id)}
                >
                  <span>{AI_NAMES[p().id]}</span>
                  <span class="chat-ai-model">
                    {ready(p().id) ? aiLabel(p().id, p().id === "anthropic" ? props.ai.config()?.model : p().model, props.ai.models()) : t("chat.aiNoKey")}
                  </span>
                </button>
              )}
            </Index>
            <button class="chat-ai-option chat-ai-settings" onClick={() => void settingsBridge.open("ai")}>
              {t("chat.aiSettings")}
            </button>
          </div>
        </Show>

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
                  <Show when={m().role === "assistant" && m().provider && (m().switched?.length || m().provider !== active())}>
                    <span class="chat-by">
                      {/* "Answered by" only when it did: a last AI that failed too is "tried". */}
                      {m().switched?.length
                        ? t(m().status === "error" ? "chat.switchedFailed" : "chat.switched", {
                            from: m().switched!.map((s) => `${AI_NAMES[s.from]} (${t(`chat.reason.${s.reason}`)})`).join(", "),
                            to: aiLabel(m().provider!, m().model, props.ai.models()),
                          })
                        : t(m().status === "error" ? "chat.tried" : "chat.answeredBy", {
                            name: aiLabel(m().provider!, m().model, props.ai.models()),
                          })}
                    </span>
                  </Show>
                  <Show when={m().cut}>
                    <span class="chat-by">{t("chat.cut")}</span>
                  </Show>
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
