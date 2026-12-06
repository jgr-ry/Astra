// Ask an AI from the drop (Claude, or another one set up in Settings): a
// question field and the conversation, the answer written in as it streams,
// with light formatting. The name above the field picks the AI; each answer
// says who wrote it, and which AI could not (out of credit…) when another one
// stepped in. The AI may ask to act on the computer: each action is a card
// the user allows (once or always) or not (ADR 0014).

import { leave } from "../../shared/leave";
import { createEffect, createMemo, createSignal, For, Index, on, onCleanup, onMount, Show, type Accessor, type JSX } from "solid-js";
import {
  bridge,
  chatBridge,
  settingsBridge,
  type ActionView,
  type AiConfig,
  type AiProviderId,
  type Attached,
  type AttachedKind,
  type Chip,
  type FoundFile,
  type PlatformInfo,
} from "../../shared/bridge";
import { keyboard } from "../../shared/keyboard";
import { AI_NAMES, aiLabel, isCapture, isLocal, keepLabel } from "../../shared/ai";
import type { Catalog } from "../../shared/i18n";
import { MAX_FILES, type ChatMessage, type ChatStore } from "../../state/chat";
import type { ViewSpec } from "../Panel";
import { Markdown } from "./Markdown";
import { MicButton } from "../../shared/MicButton";
import type { DictationStore } from "../../state/dictation";
import "./chat.css";

const WIDTH = 540;
const MIN_HEIGHT = 112;
const MAX_HEIGHT = 440;
/** Space above and below the scrolling conversation, besides the field and what hangs under it. */
const CHROME = 66;
/** The field alone (one line). */
const FIELD = 46;

/** Failures that belong to one AI (shown per AI, with its fix), not to the question. */
const AI_FAILURES = new Set(["billing", "rateLimited", "overloaded", "network", "offline", "noKey", "unauthorized", "model", "noModel", "fileUnsupported"]);
/** AIs whose API credit can be bought from a link (crates/astra-core/src/connect.rs). */
const BILLING = new Set<AiProviderId>(["anthropic", "openai", "openrouter"]);
/** Failures fixed in Settings › AI. */
const SETTINGS_FIX = new Set(["noKey", "unauthorized", "model", "noModel", "offline"]);
/** Results shown on a search's card before "more". */
const FOUND_SHOWN = 6;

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
  /** Whether (and how) the chat can look at the screen here. */
  capture: Accessor<PlatformInfo["capture"]>,
  dictation: DictationStore,
  /** The answer about a selection, pasted back over it (or only copied): Rust
   *  pastes the answer it holds, never text from here. */
  pasteBack: (id: number) => Promise<"pasted" | "copied" | "failed">,
): ViewSpec {
  const [height, setHeight] = createSignal(MIN_HEIGHT);
  return {
    id: "chat",
    get size() {
      return { width: WIDTH, height: height() };
    },
    // Typing (even the first question), files waiting, the Open dialog up, an
    // answer coming or one that just came: the mouse may be anywhere. Not the
    // mere existence of a conversation (it is kept for hours): a panel that
    // never closed by itself sat over the user's tabs (QA 161).
    get stay() {
      return (
        chat.busy() ||
        chat.recent() ||
        chat.typing() ||
        chat.picking() ||
        chat.attachments().length > 0 ||
        chat.draft().trim().length > 0 ||
        dictation.owner() === "chat"
      );
    },
    // The Open dialog is up: a click in it is not a click away from the drop.
    get pinned() {
      return chat.picking();
    },
    render: () => (
      <ChatPanel
        catalog={catalog}
        chat={chat}
        open={open}
        close={close}
        onHeight={setHeight}
        dragging={dragging}
        ai={ai}
        capture={capture}
        dictation={dictation}
        pasteBack={pasteBack}
      />
    ),
  };
}

const PATHS = {
  clip: "M20.5 11.2l-8.1 8.1a5.2 5.2 0 0 1-7.4-7.4l8.4-8.4a3.4 3.4 0 0 1 4.9 4.9l-8.4 8.4a1.7 1.7 0 0 1-2.4-2.4l7.7-7.7",
  copy: "M9 9h10v11H9zM5 15V4h10",
  retry: "M4.5 12a7.5 7.5 0 0 1 13-5.1M19.5 4.5V8H16M19.5 12a7.5 7.5 0 0 1-13 5.1M4.5 19.5V16H8",
  edit: "M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4",
  paste: "M9 4.5h6v3H9zM7.5 6H5.5v14.5h7M16.5 6h2v5M14.5 15.5h7M18.5 12.5l3 3-3 3",
  folder: "M3.5 6.5h6l2 2h9v10h-17z",
  check: "M5 12.5l4.5 4.5L19 7.5",
  cross: "M7 7l10 10M17 7 7 17",
  chevron: "M8 10l4 4 4-4",
};

/** Each action's icon (24×24, drawn with a stroke). */
const ACTION_ICON: Record<ActionView["kind"], string> = {
  openApp: "M4.5 4.5h6v6h-6zM13.5 4.5h6v6h-6zM4.5 13.5h6v6h-6zM13.5 13.5h6v6h-6z",
  openSettings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
  openLink: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1",
  searchFiles: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13ZM20 20l-4.8-4.8",
  openFile: "M7 3.5h7l4.5 4.5v12.5H7zM14 3.5V8h4.5",
  readFile: "M2.5 12s3.8-6.5 9.5-6.5 9.5 6.5 9.5 6.5-3.8 6.5-9.5 6.5S2.5 12 2.5 12ZM12 9.2a2.8 2.8 0 1 0 0 5.6 2.8 2.8 0 0 0 0-5.6Z",
  media: "M9 17.5V6.5l10-2v11M9 17.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0ZM19 15.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0Z",
  volume: "M4.5 9.5h3.5l4.5-4v13l-4.5-4H4.5zM16 9a4.2 4.2 0 0 1 0 6M18.5 6.5a7.8 7.8 0 0 1 0 11",
  doNotDisturb: "M19.5 14.5A7.8 7.8 0 1 1 9.5 4.5a6.2 6.2 0 0 0 10 10Z",
  screenshot: "M3.5 5h17v11.5h-17zM8.5 20h7M12 16.5V20",
  clipboard: "M9 3.5h6v3H9zM7.5 5H5.5v15.5h13V5h-2",
  remind: "M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 2h-14zM10 20.5a2 2 0 0 0 4 0",
};

/** Each kind of file's icon. */
const FILE_ICON: Record<AttachedKind, string> = {
  image: "M4 5h16v14H4zM4 15l4.5-4.5 4 4 2.5-2.5L20 17M15.5 8.2a1.3 1.3 0 1 0 0 2.6 1.3 1.3 0 0 0 0-2.6Z",
  pdf: "M7 3.5h7l4.5 4.5v12.5H7zM14 3.5V8h4.5M9.5 13h5M9.5 16h5",
  text: "M7 3.5h7l4.5 4.5v12.5H7zM14 3.5V8h4.5M9.5 12h5M9.5 15h5M9.5 18h3",
  screen: ACTION_ICON.screenshot,
  folder: PATHS.folder,
  other: "M7 3.5h7l4.5 4.5v12.5H7zM14 3.5V8h4.5",
};

function Icon(props: { d: string; class?: string }): JSX.Element {
  return (
    <svg class={props.class} viewBox="0 0 24 24" aria-hidden="true">
      <path d={props.d} />
    </svg>
  );
}

function ChatPanel(props: {
  catalog: Catalog;
  chat: ChatStore;
  open: Accessor<boolean>;
  close: () => void;
  onHeight: (h: number) => void;
  dragging: Accessor<boolean>;
  ai: AiChoice;
  capture: Accessor<PlatformInfo["capture"]>;
  dictation: DictationStore;
  pasteBack: (id: number) => Promise<"pasted" | "copied" | "failed">;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(k, a);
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
  let head: HTMLDivElement | undefined;
  let inner: HTMLDivElement | undefined;
  /** Under the field: the dictation's first-time choice and its notes. */
  let micSlot: HTMLDivElement | undefined;
  // The draft lives in the store: the view can be swapped out (a permission
  // request takes the panel) and back without losing what was typed.
  const draft = props.chat.draft;
  const setDraft = props.chat.setDraft;
  const kb = keyboard.owner("chat");

  // Typing needs the keyboard: the drop takes it only while the user is in the field.
  const takeKeyboard = () => {
    if (!kb.held()) kb.claim();
    props.chat.setTyping(true);
    requestAnimationFrame(() => input?.focus());
  };
  const giveKeyboard = () => {
    kb.release();
    props.chat.setTyping(false);
  };

  createEffect(
    on(props.open, (o) => {
      if (o) return;
      giveKeyboard();
      // The panel went (the chat stays the page on show): a dictation half
      // heard is dropped, as when the view goes.
      if (props.dictation.owner() === "chat") props.dictation.discard();
    }),
  );
  onCleanup(giveKeyboard);
  // Opened from the keyboard (the palette's "New conversation"), or editing
  // the last question: ready to type.
  createEffect(() => {
    if (props.chat.focusRequested()) {
      props.chat.focusHandled();
      // Without an AI there is no field: nothing to type into.
      if (props.chat.keyPresent() !== false) {
        takeKeyboard();
        requestAnimationFrame(() => {
          if (!input) return;
          grow(input);
          input.setSelectionRange(input.value.length, input.value.length);
        });
      }
    }
  });

  // The panel follows the conversation's height; the newest text stays in view.
  // The thread only exists once a key is set, so it is observed when it appears.
  // Measured on the next frame: resizing the panel from inside the observer's
  // own callback would trigger it again in the same frame ("ResizeObserver
  // loop completed with undelivered notifications").
  let frame = 0;
  // Whether the reader was at the end before the content grew: only then is
  // the newest text brought into view, so reading back up while a reply
  // streams in is not fought every few words.
  let atEnd = true;
  const ro = new ResizeObserver(() => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (!inner?.isConnected) return;
      const content = inner.scrollHeight;
      // The field with its files, notes and the AI list grows the panel too.
      const top = head?.isConnected ? head.offsetHeight : FIELD;
      props.onHeight(Math.round(Math.min(MAX_HEIGHT, Math.max(MIN_HEIGHT, content + CHROME + top))));
      if (scroller && atEnd) scroller.scrollTop = scroller.scrollHeight;
    });
  });
  onCleanup(() => {
    ro.disconnect();
    cancelAnimationFrame(frame);
  });
  onMount(() => props.chat.refreshKey());

  const grow = (el: HTMLTextAreaElement) => {
    el.style.height = "";
    el.style.height = `${Math.min(66, el.scrollHeight)}px`;
  };

  const send = () => {
    const q = draft();
    // While an answer is coming the question stays in the field (Enter
    // would otherwise clear it and the store would drop it).
    if (!q.trim() || props.chat.busy()) return;
    setDraft("");
    input.style.height = "";
    // A new question: the conversation follows its answer from the end.
    atEnd = true;
    void props.chat.send(q);
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      send();
    } else if (e.key === "Escape") {
      e.preventDefault();
      if (props.chat.busy()) props.chat.cancel();
      else if (props.chat.editing()) props.chat.stopEdit();
      else {
        giveKeyboard();
        props.close();
      }
    } else if (e.key === "ArrowUp" && !draft() && !props.chat.busy() && props.chat.messages().length > 0) {
      // ↑ in an empty field edits the last question, as in most chats.
      e.preventDefault();
      props.chat.startEdit();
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
    "too-many": "tooMany",
    capture: "capture",
    gone: "selectionGone",
  };
  const errorText = (e?: string) => t(`chat.error.${(e && ERRORS[e]) || "generic"}`);
  // Why each AI could not answer, in its own words when it has them ("Claude:
  // no API credit — Pro and Max don't include the API"), with the fix at hand.
  const why = (provider: AiProviderId, code: string) => {
    const own = `chat.why.${provider}.${code}`;
    return props.catalog.has(own) ? t(own) : props.catalog.has(`chat.why.${code}`) ? t(`chat.why.${code}`) : errorText(code);
  };
  const failures = (m: ChatMessage) => {
    const all = [...(m.switched ?? [])];
    if (m.provider && m.error && AI_FAILURES.has(m.error)) all.push({ from: m.provider, reason: m.error });
    return all;
  };
  const placeholder = () => {
    if (props.chat.editing()) return t("chat.placeholder");
    const files = props.chat.attachments();
    if (files.length === 0) return t("chat.placeholder");
    if (files.every((f) => f.kind === "screen" || isCapture(f.name))) return t("chat.placeholderScreen");
    return t(files.length > 1 ? "chat.placeholderFiles" : "chat.placeholderFile");
  };
  const full = () => props.chat.picking() || props.chat.attachments().length >= MAX_FILES;
  const keep = () => props.ai.config()?.keepChatMinutes ?? 30;
  const lastIndex = () => props.chat.messages().length - 1;
  const lastUser = () => {
    const ms = props.chat.messages();
    for (let i = ms.length - 1; i >= 0; i--) if (ms[i].role === "user") return i;
    return -1;
  };

  const copy = async (text: string) => (await chatBridge.copy(text)) === true;
  const openLink = (href: string) => void chatBridge.openLink(href);
  const mdLabels = () => ({ copy: t("chat.copy"), copied: t("chat.copied"), code: t("chat.code") });

  return (
    <div class="chat" data-dragging={props.dragging() ? "" : undefined}>
      <DropZone catalog={props.catalog} files={props.chat.dragging} shown={props.dragging} />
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
        <div
          class="chat-head"
          ref={(el) => {
            head = el;
            ro.observe(el);
          }}
        >
          <Show when={props.chat.editing()}>
            <div class="chat-editing">
              <Icon d={PATHS.edit} />
              <span>{t("chat.editing")}</span>
              <button onClick={() => props.chat.stopEdit()}>{t("chat.cancelEdit")}</button>
            </div>
          </Show>
          <div class="chat-ask" data-editing={props.chat.editing() ? "" : undefined}>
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
              class="chat-input scrolls"
              placeholder={placeholder()}
              value={draft()}
              onPointerDown={takeKeyboard}
              onInput={(e) => {
                setDraft(e.currentTarget.value);
                grow(e.currentTarget);
              }}
              onKeyDown={onKey}
            />
            <Show when={!props.chat.editing()}>
              <button
                class="chat-tool"
                aria-label={t("chat.attach")}
                title={t("chat.attach")}
                disabled={full()}
                onClick={() => void props.chat.pickFiles()}
              >
                <Icon d={PATHS.clip} />
              </button>
              <Show when={props.capture()}>
                <button
                  class="chat-tool"
                  aria-label={t("chat.capture")}
                  title={t("chat.captureHint")}
                  disabled={full()}
                  onClick={() => void props.chat.capture(props.capture() === "hide")}
                >
                  <Icon d={ACTION_ICON.screenshot} />
                </button>
              </Show>
              <MicButton
                store={props.dictation}
                owner="chat"
                catalog={props.catalog}
                slot={() => micSlot}
                onText={(text) => {
                  // After what is already there; never sent by itself.
                  const before = draft().trimEnd();
                  setDraft(before ? `${before} ${text}` : text);
                  takeKeyboard();
                  requestAnimationFrame(() => {
                    grow(input);
                    input.setSelectionRange(input.value.length, input.value.length);
                  });
                }}
              />
            </Show>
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
          <div class="chat-mic" ref={micSlot} />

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
                      {ready(p().id)
                        ? aiLabel(p().id, p().id === "anthropic" ? props.ai.config()?.model : p().model, props.ai.models())
                        : t("chat.aiNoKey")}
                    </span>
                  </button>
                )}
              </Index>
              <button class="chat-ai-option chat-ai-settings" onClick={() => void settingsBridge.open("ai")}>
                {t("chat.aiSettings")}
              </button>
            </div>
          </Show>

          <Show when={props.chat.attachments().length > 0}>
            <div class="chat-files">
              <For each={props.chat.attachments()}>
                {(f) => <FileChip catalog={props.catalog} file={f} remove={() => props.chat.detach(f.path)} />}
              </For>
            </div>
          </Show>
          <Show when={props.chat.fieldError()}>
            {(e) => (
              <span class="chat-field-error" role="alert">
                {props.chat.fieldFile() ? `${props.chat.fieldFile()}: ${errorText(e())}` : errorText(e())}
              </span>
            )}
          </Show>
        </div>

        <div
          class="chat-scroll scrolls"
          ref={scroller}
          aria-live="polite"
          onScroll={(e) => {
            const el = e.currentTarget;
            atEnd = el.scrollHeight - el.scrollTop - el.clientHeight < 32;
          }}
        >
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
              {(m, i) => (
                <Show
                  when={m().role === "assistant"}
                  fallback={
                    <UserMessage
                      catalog={props.catalog}
                      message={m}
                      editable={i === lastUser() && !props.chat.busy() && !props.chat.editing()}
                      edit={() => props.chat.startEdit()}
                    />
                  }
                >
                  <div class="chat-msg" data-role="assistant" data-status={m().status}>
                    <Show when={m().status === "searching" && !m().text}>
                      <span class="chat-searching">{t("chat.searching")}</span>
                    </Show>
                    <Show when={m().status === "streaming" && !m().text && !(m().actions?.length)}>
                      <span class="chat-dots" role="status" aria-label={t("chat.thinking")}>
                        <i />
                        <i />
                        <i />
                      </span>
                    </Show>
                    <Answer
                      catalog={props.catalog}
                      message={m}
                      copy={copy}
                      openLink={openLink}
                      labels={mdLabels()}
                      chat={props.chat}
                    />
                    <Show when={m().status === "error" && failures(m()).length > 0}>
                      <ul class="chat-fails" role="alert">
                        <For each={failures(m())}>
                          {(f) => (
                            <li>
                              <span>
                                <strong>{AI_NAMES[f.from]}</strong>: {why(f.from, f.reason)}
                              </span>
                              <Show
                                when={f.reason === "billing" && BILLING.has(f.from)}
                                fallback={
                                  <Show when={SETTINGS_FIX.has(f.reason)}>
                                    <button class="chat-fix" onClick={() => void settingsBridge.open("ai")}>
                                      {t("chat.aiSettings")}
                                    </button>
                                  </Show>
                                }
                              >
                                <button class="chat-fix" onClick={() => void bridge.aiBillingOpen(f.from)}>
                                  {t("chat.addCredit")}
                                </button>
                              </Show>
                            </li>
                          )}
                        </For>
                      </ul>
                    </Show>
                    <Show when={m().provider && m().status !== "error" && (m().switched?.length || m().provider !== active())}>
                      <span class="chat-by">
                        {/* "Answered by" only when it did: a last AI that failed too is "tried". */}
                        {m().switched?.length
                          ? t("chat.switched", {
                              from: props.catalog.list(m().switched!.map((s) => `${AI_NAMES[s.from]} (${t(`chat.reason.${s.reason}`)})`)),
                              to: aiLabel(m().provider!, m().model, props.ai.models()),
                              count: m().switched!.length,
                            })
                          : t("chat.answeredBy", { name: aiLabel(m().provider!, m().model, props.ai.models()) })}
                      </span>
                    </Show>
                    <Show when={m().noActions}>
                      <span class="chat-by">{t("chat.noActions")}</span>
                    </Show>
                    <Show when={m().cut}>
                      <span class="chat-by">{t("chat.cut")}</span>
                    </Show>
                    <Show when={m().status === "error" && failures(m()).length === 0}>
                      <span class="chat-error" role="alert">
                        {errorText(m().error)}
                      </span>
                    </Show>
                    <Show when={(m().status === "done" || m().status === "error") && !props.chat.busy()}>
                      <Toolbar
                        catalog={props.catalog}
                        message={m}
                        last={i === lastIndex()}
                        copy={copy}
                        others={choices().filter((p) => ready(p.id) && p.id !== m().provider).map((p) => p.id)}
                        retry={(p) => void props.chat.retry(p)}
                        paste={
                          // The last answer about a selection: back over it, then the panel goes.
                          m().pasteBack !== undefined && i === lastIndex() && m().status === "done"
                            ? async () => {
                                const r = await props.pasteBack(m().pasteBack!);
                                if (r === "pasted") props.close();
                                return r;
                              }
                            : undefined
                        }
                      />
                    </Show>
                  </div>
                </Show>
              )}
            </Index>
          </div>
        </div>

        <Show when={props.chat.messages().length > 0 && !props.chat.busy()}>
          <button
            class="chat-new"
            title={keep() > 0 ? t("chat.keepHint", { time: keepLabel(t, keep()) }) : t("chat.keepForever")}
            onClick={() => props.chat.reset()}
          >
            {t("chat.new")}
          </button>
        </Show>
      </Show>
    </div>
  );
}

function UserMessage(props: { catalog: Catalog; message: Accessor<ChatMessage>; editable: boolean; edit: () => void }): JSX.Element {
  const t = (k: string) => props.catalog.t(k);
  // Older conversations kept only the names.
  const chips = (): Chip[] =>
    props.message().attached ?? (props.message().files ?? []).map((name) => ({ name, kind: isCapture(name) ? "screen" : "other" }));
  return (
    <div class="chat-msg" data-role="user">
      <Show when={props.message().quote}>
        {(q) => (
          <blockquote class="chat-quote" title={t("chat.selected")}>
            {q()}
          </blockquote>
        )}
      </Show>
      <Show when={chips().length}>
        <div class="chat-msg-files">
          <For each={chips()}>
            {(c) => (
              <span class="chat-msg-file" data-kind={c.kind} title={c.kind === "screen" ? t("chat.screen") : c.name}>
                <Show when={c.preview} fallback={<Icon d={FILE_ICON[c.kind] ?? FILE_ICON.other} />}>
                  {(src) => <img src={src()} alt="" draggable={false} />}
                </Show>
                <Show when={!c.preview}>
                  <span>{c.kind === "screen" ? t("chat.screen") : c.name}</span>
                </Show>
              </span>
            )}
          </For>
        </div>
      </Show>
      <span class="chat-msg-text">{props.message().text}</span>
      <Show when={props.editable}>
        <button class="chat-edit" aria-label={t("chat.edit")} title={t("chat.edit")} onClick={() => props.edit()}>
          <Icon d={PATHS.edit} />
        </button>
      </Show>
    </div>
  );
}

/** The answer's text with its actions where they happened. */
function Answer(props: {
  catalog: Catalog;
  message: Accessor<ChatMessage>;
  copy: (text: string) => Promise<boolean>;
  openLink: (href: string) => void;
  labels: { copy: string; copied: string; code: string };
  chat: ChatStore;
}): JSX.Element {
  type Part = { text: string } | { action: string };
  const parts = createMemo<Part[]>(() => {
    const m = props.message();
    const actions = [...(m.actions ?? [])].sort((a, b) => a.at - b.at);
    const out: Part[] = [];
    let pos = 0;
    for (const a of actions) {
      const at = Math.min(Math.max(a.at, pos), m.text.length);
      if (at > pos) out.push({ text: m.text.slice(pos, at) });
      out.push({ action: a.id });
      pos = at;
    }
    if (pos < m.text.length) out.push({ text: m.text.slice(pos) });
    return out;
  });
  const view = (id: string) => props.message().actions?.find((a) => a.id === id);
  return (
    <Index each={parts()}>
      {(p) => (
        <Show
          when={"action" in p() ? (p() as { action: string }).action : null}
          fallback={<Markdown text={(p() as { text: string }).text} copy={props.copy} open={props.openLink} labels={props.labels} />}
        >
          {(id) => (
            <Show when={view(id())}>
              {(v) => <ActionCard catalog={props.catalog} view={v} chat={props.chat} />}
            </Show>
          )}
        </Show>
      )}
    </Index>
  );
}

/** The card's title: what the action does, in the user's words (the
 *  island's «Oye ASTRA» says the same when it asks). */
export function actionTitle(t: (k: string, a?: Record<string, string | number>) => string, v: ActionView): string {
  switch (v.kind) {
    case "openFile":
      return t(v.variant === "reveal" ? "chat.act.reveal" : "chat.act.openFile", { label: v.label });
    case "media":
      return t("chat.act.media", { label: t(`chat.mediaAction.${v.label}`) });
    case "volume": {
      if (v.label === "mute" || v.label === "unmute") return t(`chat.act.volume.${v.label}`);
      if (/^[+-]/.test(v.label)) {
        const n = Number(v.label);
        if (n === 0) return t("chat.act.volume.check");
        return t(n > 0 ? "chat.act.volume.up" : "chat.act.volume.down", { n: Math.abs(n) });
      }
      return t("chat.act.volume.set", { n: v.label });
    }
    case "doNotDisturb":
      return t(v.label === "on" ? "chat.act.dndOn" : "chat.act.dndOff");
    case "openLink":
      return t("chat.act.openLink", { label: linkLabel(v.label) });
    default:
      return t(`chat.act.${v.kind}`, { label: v.label });
  }
}

/** A link named by its site or app ("open.spotify.com", "Spotify"). */
function linkLabel(url: string): string {
  const m = /^https?:\/\/([^/?#]+)/i.exec(url);
  if (m) return m[1].replace(/^www\./, "");
  const scheme = url.split(":")[0].toLowerCase();
  const APPS: Record<string, string> = {
    spotify: "Spotify",
    steam: "Steam",
    discord: "Discord",
    "ms-windows-store": "Microsoft Store",
    mailto: "e-mail",
    msteams: "Teams",
    whatsapp: "WhatsApp",
    slack: "Slack",
    tg: "Telegram",
    zoommtg: "Zoom",
  };
  return APPS[scheme] ?? scheme;
}

function ActionCard(props: { catalog: Catalog; view: Accessor<ActionView>; chat: ChatStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(k, a);
  const v = props.view;
  const [more, setMore] = createSignal(false);
  const sub = () => {
    const x = v();
    if (x.status === "failed") {
      const code = x.error ?? "system";
      const reason = props.catalog.has(`chat.actError.${code}`) ? t(`chat.actError.${code}`, { detail: x.detail ?? "" }) : t("chat.actError.system");
      return reason;
    }
    if (x.status === "ask") {
      if (x.provider && props.catalog.has(`chat.actShare.${x.kind}`)) return t(`chat.actShare.${x.kind}`, { ai: AI_NAMES[x.provider] });
      return x.kind === "openLink" || x.kind === "openFile" || x.kind === "readFile" || x.kind === "openSettings" ? (x.detail ?? x.label) : t("chat.actState.ask");
    }
    if (x.kind === "searchFiles" && x.status === "done") {
      const n = x.found?.length ?? 0;
      return n ? t("chat.found.count", { count: n }) : t("chat.found.none");
    }
    if (x.kind === "volume" && x.status === "done" && x.detail) {
      return x.detail === "muted" ? t("chat.act.volume.muted") : t("chat.act.volume.now", { n: x.detail });
    }
    if (x.kind === "media" && x.detail && x.status === "done") return x.detail;
    return t(`chat.actState.${x.status}`);
  };
  const found = () => v().found ?? [];
  const shown = () => (more() ? found() : found().slice(0, FOUND_SHOWN));
  return (
    <div class="act" data-status={v().status} data-kind={v().kind}>
      <div class="act-row">
        <span class="act-icon">
          <Show when={v().icon} fallback={<Icon d={ACTION_ICON[v().kind]} />}>
            {(src) => <img src={src()} alt="" draggable={false} />}
          </Show>
        </span>
        <span class="act-text">
          <span class="act-title">{actionTitle(t, v())}</span>
          <span class="act-sub" title={v().detail ?? ""}>
            {sub()}
          </span>
        </span>
        <span class="act-state" aria-hidden="true">
          <Show when={v().status === "running"}>
            <i class="act-spin" />
          </Show>
          <Show when={v().status === "done"}>
            <Icon d={PATHS.check} />
          </Show>
          <Show when={v().status === "failed" || v().status === "denied"}>
            <Icon d={PATHS.cross} />
          </Show>
        </span>
      </div>
      <Show when={v().status === "ask"}>
        <div class="act-ask">
          <button class="act-btn primary" onClick={() => props.chat.answer(v().id, "once")}>
            {t("chat.allow")}
          </button>
          <button class="act-btn" title={t("chat.alwaysHint")} onClick={() => props.chat.answer(v().id, "always")}>
            {t("chat.always")}
          </button>
          <button class="act-btn quiet" onClick={() => props.chat.answer(v().id, "no")}>
            {t("chat.deny")}
          </button>
        </div>
      </Show>
      <Show when={found().length > 0}>
        <ul class="act-found">
          <For each={shown()}>{(f) => <FoundRow catalog={props.catalog} file={f} chat={props.chat} />}</For>
        </ul>
        <Show when={found().length > FOUND_SHOWN && !more()}>
          <button class="act-more" onClick={() => setMore(true)}>
            {t("chat.found.more", { count: found().length - FOUND_SHOWN })}
          </button>
        </Show>
      </Show>
    </div>
  );
}

function FoundRow(props: { catalog: Catalog; file: FoundFile; chat: ChatStore }): JSX.Element {
  const t = (k: string) => props.catalog.t(k);
  const f = props.file;
  // The folder it is in, the last two levels ("Documents › Invoices").
  const folder = () => {
    const parts = f.path.split(/[\\/]/).filter(Boolean);
    return parts.slice(-3, -1).join(" › ");
  };
  const meta = () =>
    [f.dir ? null : props.catalog.bytes(f.size), f.modified ? props.catalog.ago(f.modified * 1000, Date.now(), "short") : null]
      .filter(Boolean)
      .join(" · ");
  const kind: AttachedKind = f.dir ? "folder" : f.kind === "image" ? "image" : f.kind === "document" ? "text" : "other";
  return (
    <li class="act-file">
      <button class="act-file-main" title={f.path} onClick={() => void chatBridge.openFound(f.path, false)}>
        <Icon d={FILE_ICON[kind]} />
        <span class="act-file-text">
          <span class="act-file-name">{f.name}</span>
          <span class="act-file-meta">{[folder(), meta()].filter(Boolean).join(" · ")}</span>
        </span>
      </button>
      <button class="act-file-tool" title={t("chat.found.reveal")} aria-label={t("chat.found.reveal")} onClick={() => void chatBridge.openFound(f.path, true)}>
        <Icon d={PATHS.folder} />
      </button>
      <Show when={!f.dir}>
        <button class="act-file-tool" title={t("chat.found.attach")} aria-label={t("chat.found.attach")} onClick={() => void props.chat.attachFound(f.path)}>
          <Icon d={PATHS.clip} />
        </button>
      </Show>
    </li>
  );
}

function Toolbar(props: {
  catalog: Catalog;
  message: Accessor<ChatMessage>;
  last: boolean;
  copy: (text: string) => Promise<boolean>;
  others: AiProviderId[];
  retry: (provider?: AiProviderId) => void;
  /** Pastes the answer back over the text it is about (an answer about a selection). */
  paste?: () => Promise<"pasted" | "copied" | "failed">;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(k, a);
  const [copied, setCopied] = createSignal(false);
  const [menu, setMenu] = createSignal(false);
  /** What pasting it back did: on the clipboard only, or it failed. */
  const [pasted, setPasted] = createSignal<"copied" | "failed" | null>(null);
  /** Pasting now: a second click never pastes it twice. */
  const [pasting, setPasting] = createSignal(false);
  const paste = async () => {
    if (pasting()) return;
    setPasting(true);
    const r = await props.paste?.();
    setPasting(false);
    if (r === "copied" || r === "failed") setPasted(r);
  };
  let timer = 0;
  onCleanup(() => window.clearTimeout(timer));
  const copy = async () => {
    if (await props.copy(props.message().text)) {
      setCopied(true);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setCopied(false), 1500);
    }
  };
  return (
    <div class="chat-tools" data-last={props.last ? "" : undefined}>
      <Show when={props.paste && props.message().text.trim()}>
        <button
          class="chat-mini"
          data-primary=""
          data-done={pasted() === "copied" ? "" : undefined}
          disabled={pasting()}
          onClick={() => void paste()}
          title={pasted() === "copied" ? t("chat.replaceCopiedHint") : t("chat.replaceHint")}
        >
          <Icon d={pasted() === "copied" ? PATHS.check : PATHS.paste} />
          <span>{pasted() === "copied" ? t("chat.replaceCopied") : pasted() === "failed" ? t("chat.replaceFailed") : t("chat.replace")}</span>
        </button>
      </Show>
      <Show when={props.message().text.trim()}>
        <button class="chat-mini" data-done={copied() ? "" : undefined} onClick={() => void copy()} title={t("chat.copy")}>
          <Icon d={copied() ? PATHS.check : PATHS.copy} />
          <span>{copied() ? t("chat.copied") : t("chat.copy")}</span>
        </button>
      </Show>
      <Show when={props.last}>
        <button class="chat-mini" onClick={() => props.retry()} title={t("chat.retry")}>
          <Icon d={PATHS.retry} />
          <span>{t("chat.retry")}</span>
        </button>
        <Show when={props.others.length > 0}>
          <button class="chat-mini" aria-expanded={menu()} onClick={() => setMenu(!menu())} title={t("chat.retryOther")}>
            <span>{t("chat.retryOther")}</span>
            <Icon d={PATHS.chevron} />
          </button>
          <Show when={menu()}>
            <div class="chat-retry-menu">
              <For each={props.others}>
                {(p) => (
                  <button
                    class="chat-mini"
                    onClick={() => {
                      setMenu(false);
                      props.retry(p);
                    }}
                  >
                    {t("chat.retryWith", { name: AI_NAMES[p] })}
                  </button>
                )}
              </For>
            </div>
          </Show>
        </Show>
      </Show>
    </div>
  );
}

function FileChip(props: { catalog: Catalog; file: Attached; remove: () => void }): JSX.Element {
  const t = (k: string) => props.catalog.t(k);
  const kind = (): AttachedKind => props.file.kind ?? (isCapture(props.file.name) ? "screen" : "other");
  const name = () => (kind() === "screen" ? t("chat.screen") : props.file.name);
  return (
    <div class="chat-file" data-kind={kind()} data-shot={props.file.preview ? "" : undefined} title={name()}>
      <Show when={props.file.preview} fallback={<Icon class="chat-file-icon" d={FILE_ICON[kind()] ?? FILE_ICON.other} />}>
        {(src) => <img src={src()} alt="" draggable={false} />}
      </Show>
      <span class="chat-file-text">
        <span class="chat-file-name">{name()}</span>
        <Show when={props.file.size}>
          <span class="chat-file-size">{props.catalog.bytes(props.file.size!)}</span>
        </Show>
      </span>
      <button aria-label={t("chat.removeFile")} onClick={(e) => leave([e.currentTarget.closest(".chat-file")], () => props.remove())}>
        ×
      </button>
    </div>
  );
}

/** Files being dragged over the drop: what they are, and whether they can go. */
function DropZone(props: { catalog: Catalog; files: Accessor<Attached[]>; shown: Accessor<boolean> }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(k, a);
  const good = () => props.files().filter((f) => !f.problem);
  const bad = () => props.files().filter((f) => f.problem);
  const tiles = () => props.files().slice(0, 4);
  return (
    <div class="chat-dropzone" aria-hidden={!props.shown()}>
      <div class="drop-tiles">
        <For each={tiles()}>
          {(f, i) => (
            <span class="drop-tile" data-bad={f.problem ? "" : undefined} style={{ "--i": i() }}>
              <Show when={f.preview} fallback={<Icon d={FILE_ICON[f.kind ?? "other"] ?? FILE_ICON.other} />}>
                {(src) => <img src={src()} alt="" draggable={false} />}
              </Show>
            </span>
          )}
        </For>
        <Show when={props.files().length === 0}>
          <span class="drop-tile">
            <Icon d={FILE_ICON.other} />
          </span>
        </Show>
      </div>
      <div class="drop-title">
        {props.files().length === 0 ? t("chat.dropHere") : t("chat.drop.title", { count: good().length || props.files().length })}
      </div>
      <Show when={props.files().length > 0}>
        <div class="drop-names">{props.catalog.list(props.files().slice(0, 3).map((f) => f.name)) + (props.files().length > 3 ? ` +${props.files().length - 3}` : "")}</div>
      </Show>
      <Show when={bad().length > 0}>
        <div class="drop-bad">
          {t("chat.drop.bad", {
            names: props.catalog.list(bad().map((f) => f.name)),
            why: t(`chat.drop.why.${bad()[0].problem === "too-large" ? "tooLarge" : "unsupported"}`),
            count: bad().length,
          })}
        </div>
      </Show>
    </div>
  );
}
