// Claude's multiple-choice questions (AskUserQuestion) answered from the drop:
// one question at a time, its options as buttons (several for a multi-select),
// or the user's own words; "Answer in the terminal" hands it back.

import { createEffect, createMemo, createSignal, For, on, onCleanup, Show, type JSX } from "solid-js";
import { keyboard } from "../../shared/keyboard";
import type { Catalog } from "../../shared/i18n";
import type { AgentsStore } from "../../state/agents";
import type { ViewSpec } from "../Panel";
import { agentName } from "./Agent";
import "./question.css";

export const QUESTION_SIZE = { width: 500, height: 344 };

export function questionView(catalog: Catalog, agents: AgentsStore, close: () => void): ViewSpec {
  return {
    id: "question",
    size: QUESTION_SIZE,
    pinned: true,
    render: () => <QuestionCard catalog={catalog} agents={agents} close={close} />,
  };
}

function QuestionCard(props: { catalog: Catalog; agents: AgentsStore; close: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(k, a);
  const q = () => props.agents.question();
  const [index, setIndex] = createSignal(0);
  const [picks, setPicks] = createSignal<number[][]>([]);
  const [other, setOther] = createSignal<(string | null)[]>([]);
  const [writing, setWriting] = createSignal(false);
  const kb = keyboard.owner("question");
  // Answered: this card takes no more input, even while it is still leaving.
  let settled = false;
  let input: HTMLInputElement | undefined;

  // A new question set starts over, and Rust hears that it is on screen.
  createEffect(
    on(
      () => q()?.requestId,
      (id) => {
        const n = q()?.questions.length ?? 0;
        setIndex(0);
        setPicks(Array.from({ length: n }, () => []));
        setOther(Array.from({ length: n }, () => null));
        setWriting(false);
        settled = false;
        kb.release();
        if (id) props.agents.ack(id);
      },
    ),
  );
  // The keyboard is held apart from `writing`: leaving the field (Enter, Escape,
  // Back) stops writing but the keyboard must still be given back.
  // The close that follows an answer is NOT cancelled when the card leaves:
  // answering empties the request at once, the panel switches to its next
  // view and this card is gone within 170 ms — before the 220 ms were up, so
  // the panel used to stay open on that next view until the pointer had been
  // away for seconds (QA 163).
  let closing = 0;
  onCleanup(() => kb.release());

  const item = createMemo(() => q()?.questions[index()] ?? null);
  const count = () => q()?.questions.length ?? 0;
  const last = () => index() >= count() - 1;
  const chosen = (i: number) => picks()[index()]?.includes(i) ?? false;
  const own = () => other()[index()] ?? "";
  const answered = (n: number) => (picks()[n]?.length ?? 0) > 0 || (other()[n] ?? "").trim().length > 0;

  const done = () => {
    settled = true;
    kb.release();
    // Closes after the answer shows, unless another request — a question or
    // an approval — is waiting by then (closing would hide it).
    const answered = q()?.requestId;
    window.clearTimeout(closing);
    closing = window.setTimeout(() => {
      const now = q();
      const other = props.agents.approval();
      if ((!now || now.requestId === answered) && !other) props.close();
    }, 220);
  };
  const send = () => {
    const shown = q();
    if (settled || !shown || ![...Array(count()).keys()].every(answered)) return;
    props.agents.answer(shown.requestId, picks(), other());
    done();
  };
  // Stop writing: back to the options, and the keyboard back to the app it came from.
  const stopWriting = () => {
    setWriting(false);
    kb.release();
  };
  const next = () => {
    if (!answered(index())) return;
    if (last()) send();
    else {
      stopWriting();
      setIndex(index() + 1);
    }
  };
  const pick = (i: number) => {
    const it = item();
    if (!it) return;
    setOther((o) => o.map((v, n) => (n === index() ? null : v)));
    setPicks((all) =>
      all.map((p, n) => {
        if (n !== index()) return p;
        if (!it.multiSelect) return [i];
        return p.includes(i) ? p.filter((x) => x !== i) : [...p, i].sort((a, b) => a - b);
      }),
    );
    // One choice is the answer: on to the next question (or send).
    if (!it.multiSelect) window.setTimeout(next, 160);
  };
  const write = () => {
    if (settled) return;
    setWriting(true);
    kb.claim();
    requestAnimationFrame(() => input?.focus());
  };
  const inTerminal = () => {
    const shown = q();
    if (settled || !shown) return;
    props.agents.declineQuestion(shown.requestId);
    if (shown.sessionId) props.agents.openTerminal(shown.sessionId);
    done();
  };

  return (
    <div class="qa" aria-live="assertive">
      <div class="qa-head">
        <span class="ag-dot" data-state="question" />
        <span class="ag-project">{q()?.project || agentName(props.catalog, q()?.agent ?? "claude")}</span>
        <span class="ag-agent">{t("agent.question.asks", { agent: agentName(props.catalog, q()?.agent ?? "claude") })}</span>
        <span class="ag-grow" />
        <Show when={count() > 1}>
          <span class="qa-count">{t("agent.question.of", { n: index() + 1, total: count() })}</span>
        </Show>
      </div>
      <Show when={item()}>
        {(it) => (
          <>
            <div class="qa-question">
              <Show when={it().header}>
                <span class="qa-chip">{it().header}</span>
              </Show>
              <span>{it().question}</span>
            </div>
            <div class="qa-options" role={it().multiSelect ? "group" : "radiogroup"} aria-label={it().question}>
              <For each={it().options}>
                {(o, i) => (
                  <button
                    class="qa-option"
                    role={it().multiSelect ? "checkbox" : "radio"}
                    aria-checked={chosen(i())}
                    data-on={chosen(i()) ? "" : undefined}
                    onClick={() => pick(i())}
                  >
                    <span class="qa-mark" data-multi={it().multiSelect ? "" : undefined} />
                    <span class="qa-text">
                      <span class="qa-label">{o.label}</span>
                      <Show when={o.description}>
                        <span class="qa-desc">{o.description}</span>
                      </Show>
                    </span>
                  </button>
                )}
              </For>
              <Show
                when={writing()}
                fallback={
                  <button class="qa-option qa-own" data-on={own().trim().length > 0 ? "" : undefined} onClick={write}>
                    <span class="qa-mark qa-pen" />
                    {/* What was typed stays the answer after Escape: it is shown, not hidden. */}
                    <span class="qa-label">{own().trim() ? own().trim() : t("agent.question.other")}</span>
                  </button>
                }
              >
                <input
                  ref={input}
                  class="qa-input"
                  maxLength={500}
                  placeholder={t("agent.question.otherPlaceholder")}
                  aria-label={t("agent.question.other")}
                  value={own()}
                  onInput={(e) => {
                    const v = e.currentTarget.value;
                    setOther((o) => o.map((x, n) => (n === index() ? v : x)));
                    setPicks((all) => all.map((p, n) => (n === index() ? [] : p)));
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") next();
                    else if (e.key === "Escape") stopWriting();
                  }}
                />
              </Show>
            </div>
          </>
        )}
      </Show>
      <div class="qa-actions">
        <button class="pill" onClick={inTerminal}>
          {t("agent.question.inTerminal")}
        </button>
        <span class="ag-grow" />
        <Show when={index() > 0}>
          <button
            class="pill"
            onClick={() => {
              stopWriting();
              setIndex(index() - 1);
            }}
          >
            {t("agent.question.back")}
          </button>
        </Show>
        <Show when={item()?.multiSelect || writing() || !last() || answered(index())}>
          <button class="pill primary" disabled={!answered(index())} onClick={next}>
            {last() ? t("agent.question.send") : t("agent.question.next")}
          </button>
        </Show>
      </div>
    </div>
  );
}
