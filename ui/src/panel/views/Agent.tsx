// Coding agents in the panel (Claude Code, Codex, Cursor…): what the session is
// doing (a live list of its last steps, with +N −M for each file it edits and
// the diff a tap away) and, when it asks, the permission card with Deny / Allow.

import { createEffect, createMemo, createSignal, For, on, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import { type AgentState, type AgentStep, type FileChange } from "../../shared/bridge";
import { keyboard } from "../../shared/keyboard";
import { stepRows, type StepRow } from "./agentRows";
import type { Catalog } from "../../shared/i18n";
import type { AgentsStore } from "../../state/agents";
import type { ViewSpec } from "../Panel";
import "./agent.css";

export const AGENT_SIZE = { width: 440, height: 150 };
/** Reading a diff: the panel grows to fit it. */
export const DIFF_SIZE = { width: 540, height: 330 };
export const APPROVAL_SIZE = { width: 470, height: 192 };
/** Steps on show; older ones fade out above. */
const VISIBLE_STEPS = 3;
const ROW = 22;

export function agentView(catalog: Catalog, agents: AgentsStore, open: Accessor<boolean>): ViewSpec {
  const [diff, setDiff] = createSignal<FileChange | null>(null);
  return {
    id: "agent",
    // Read inside effects: the panel morphs when a diff opens or closes.
    get size() {
      return diff() ? DIFF_SIZE : AGENT_SIZE;
    },
    get stay() {
      return diff() !== null;
    },
    render: () => <AgentOverview catalog={catalog} agents={agents} diff={diff} setDiff={setDiff} open={open} />,
  };
}

export function approvalView(catalog: Catalog, agents: AgentsStore, close: () => void): ViewSpec {
  return {
    id: "approval",
    size: APPROVAL_SIZE,
    pinned: true,
    render: () => <ApprovalCard catalog={catalog} agents={agents} close={close} />,
  };
}

/** The tool's verb in the user's language ("Bash" → "Ejecuta"); unknown tools keep their name. */
export function toolLabel(catalog: Catalog, tool: string | null): string {
  if (!tool) return "";
  const key = `agent.tool.${tool}`;
  const label = catalog.t(key);
  return label === key ? tool : label;
}

export function stepText(catalog: Catalog, step: AgentStep): { label: string; detail: string } {
  switch (step.kind) {
    case "prompt":
      return { label: catalog.t("agent.step.prompt"), detail: step.detail };
    case "failure":
      return { label: catalog.t("agent.step.failed", { tool: toolLabel(catalog, step.tool) }), detail: step.detail };
    case "subagentStart":
      return { label: catalog.t("agent.step.subagentStart"), detail: "" };
    case "subagentStop":
      return { label: catalog.t("agent.step.subagentStop"), detail: "" };
    case "note":
      return { label: "", detail: step.detail };
    default:
      return { label: toolLabel(catalog, step.tool), detail: step.detail };
  }
}

/** "Claude Code", "Codex", "Cursor", or the tag another agent sent. */
export function agentName(catalog: Catalog, agent: string | undefined): string {
  const id = agent ?? "claude";
  const key = `agent.name.${id}`;
  return catalog.has(key) ? catalog.t(key) : id;
}

/** "+3 −1" in the user's number format. */
function Counts(props: { catalog: Catalog; added: number; removed: number }): JSX.Element {
  return (
    <span class="ag-counts">
      <span class="ag-add">+{props.catalog.number(props.added)}</span>
      <span class="ag-del">−{props.catalog.number(props.removed)}</span>
    </span>
  );
}

/** The full diff of one change, over the steps; Back returns. */
function DiffSheet(props: { catalog: Catalog; change: FileChange; back: () => void }): JSX.Element {
  const t = (k: string) => props.catalog.t(k);
  return (
    <div class="ag-diff" role="dialog" aria-label={props.change.file}>
      <div class="ag-diff-head">
        <button class="icon-button" aria-label={t("agent.diff.back")} title={t("agent.diff.back")} onClick={() => props.back()}>
          <svg viewBox="0 0 24 24">
            <path d="M15 6l-6 6 6 6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
        <span class="ag-diff-file" title={props.change.path}>
          {props.change.file}
        </span>
        <Show when={props.change.deleted}>
          <span class="ag-agent">{t("agent.diff.deleted")}</span>
        </Show>
        <Show when={props.change.written}>
          <span class="ag-agent">{t("agent.diff.written")}</span>
        </Show>
        <span class="ag-grow" />
        <Counts catalog={props.catalog} added={props.change.added} removed={props.change.removed} />
      </div>
      <pre class="ag-diff-lines scrolls" tabIndex={0}>
        <For each={props.change.lines}>
          {(l) => (
            <span class="ag-line" data-kind={l.kind}>
              {l.kind === "gap" ? "⋯" : `${l.kind === "add" ? "+" : l.kind === "del" ? "−" : " "} ${l.text}`}
              {"\n"}
            </span>
          )}
        </For>
        <Show when={props.change.truncated}>
          <span class="ag-line" data-kind="gap">
            {t("agent.diff.truncated")}
          </span>
        </Show>
      </pre>
    </div>
  );
}

function StateDot(props: { state: AgentState | undefined }): JSX.Element {
  return <span class="ag-dot" data-state={props.state ?? "idle"} />;
}


function AgentOverview(props: {
  catalog: Catalog;
  agents: AgentsStore;
  diff: () => FileChange | null;
  setDiff: (c: FileChange | null) => void;
  open: Accessor<boolean>;
}): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(k, a);
  const s = () => props.agents.focused();

  // Rows keep their identity across updates, so a new step slides in and the
  // others move up instead of the whole list being redrawn (see agentRows).
  let cache = new Map<number, StepRow>();
  let cachedFor = "";
  const rows = createMemo<StepRow[]>(() => {
    const session = s();
    if (!session) return [];
    if (session.id !== cachedFor) {
      cache = new Map();
      cachedFor = session.id;
    }
    const next = stepRows(cache, session, VISIBLE_STEPS);
    cache = next.cache;
    return next.rows;
  });

  const others = () => props.agents.sessions().filter((x) => x.id !== s()?.id).slice(0, 3);
  const diff = () => props.diff();
  const setDiff = (c: FileChange | null) => props.setDiff(c);
  // Another session, another diff: the sheet closes; so does leaving the view
  // and so does the panel closing (a diff left open would make the next
  // opening one that stays, QA 162).
  createEffect(on(() => s()?.id, () => setDiff(null), { defer: true }));
  createEffect(
    on(props.open, (o) => {
      if (!o) setDiff(null);
    }),
  );
  onCleanup(() => setDiff(null));

  return (
    <div class="ag" data-state={s()?.state ?? "idle"}>
      <div class="ag-head">
        <StateDot state={s()?.state} />
        <span class="ag-project">{s()?.project || agentName(props.catalog, s()?.agent)}</span>
        <span class="ag-agent">{agentName(props.catalog, s()?.agent)}</span>
        <span class="ag-grow" />
        <Show when={(s()?.edits.files ?? 0) > 0}>
          <span class="ag-edits" title={t("agent.diff.turn")}>
            {t("agent.diff.files", { count: s()!.edits.files })}
            <Counts catalog={props.catalog} added={s()!.edits.added} removed={s()!.edits.removed} />
          </span>
        </Show>
        <span class="ag-state">{t(`agent.state.${s()?.state ?? "idle"}`)}</span>
        <Show when={props.agents.editor() && s()?.cwd}>
          <button
            class="icon-button ag-open"
            aria-label={t("agent.openEditor")}
            title={t("agent.openEditor")}
            onClick={() => {
              const id = s()?.id;
              if (id) props.agents.openEditor(id);
            }}
          >
            <svg viewBox="0 0 24 24">
              <path d="M9 7 4 12l5 5M15 7l5 5-5 5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
        </Show>
        <Show when={props.agents.terminal()}>
          <button
            class="icon-button ag-open"
            aria-label={t("agent.openTerminal")}
            title={t("agent.openTerminal")}
            onClick={() => {
              const id = s()?.id;
              if (id) props.agents.openTerminal(id);
            }}
          >
            <svg viewBox="0 0 24 24">
              <path d="M8 6.5h9.5V16M17.2 6.8 6.5 17.5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          </button>
        </Show>
      </div>

      <div class="ag-steps" style={{ height: `${VISIBLE_STEPS * ROW}px` }}>
        <For each={rows()}>
          {(row) => {
            const age = () => rows().length - 1 - rows().indexOf(row);
            const text = () => stepText(props.catalog, row.step());
            return (
              <div class="ag-step" data-age={age()} style={{ "--y": `${(VISIBLE_STEPS - 1 - age()) * ROW}px` }}>
                <Show when={text().label}>
                  <span class="ag-step-label">{text().label}</span>
                </Show>
                <span class="ag-step-detail" data-kind={row.step().kind}>
                  {text().detail}
                </span>
                <Show when={row.step().change}>
                  {(c) => (
                    <button
                      class="ag-change"
                      aria-label={t("agent.diff.open", { file: c().file })}
                      title={t("agent.diff.open", { file: c().file })}
                      onClick={() => setDiff(c())}
                    >
                      <Counts catalog={props.catalog} added={c().added} removed={c().removed} />
                    </button>
                  )}
                </Show>
              </div>
            );
          }}
        </For>
      </div>

      <Show when={others().length > 0}>
        <div class="ag-others">
          <For each={others()}>
            {(o) => (
              <button class="ag-chip" onClick={() => props.agents.setFocus(o.id)}>
                <StateDot state={o.state} />
                <span>{o.project || agentName(props.catalog, o.agent)}</span>
              </button>
            )}
          </For>
        </div>
      </Show>

      <Show when={diff()}>{(c) => <DiffSheet catalog={props.catalog} change={c()} back={() => setDiff(null)} />}</Show>
    </div>
  );
}

function ApprovalCard(props: { catalog: Catalog; agents: AgentsStore; close: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(k, a);
  const a = () => props.agents.approval();
  const [keys, setKeys] = createSignal(false);
  const kb = keyboard.owner("approval");
  // Answered: this card takes no more input, even while it is still leaving
  // (an auto-repeated "y" must not answer the next request).
  let settled = false;
  let card!: HTMLDivElement;

  // Tell Rust the card is on screen: only then does Claude Code wait for us.
  // A new request on the same card needs its own click before keys count.
  createEffect(
    on(
      () => a()?.requestId,
      (id) => {
        settled = false;
        setKeys(false);
        kb.release();
        if (id) props.agents.ack(id);
      },
    ),
  );
  // The close that follows an answer is NOT cancelled when the card leaves:
  // answering empties the request at once, the panel switches to its next
  // view and this card is gone within 170 ms — before the 220 ms were up, so
  // the panel used to stay open on that next view until the pointer had been
  // away for seconds (QA 163).
  let closing = 0;
  onCleanup(() => kb.release());

  const done = () => {
    settled = true;
    kb.release();
    // Closes after the answer shows, unless another request — an approval or
    // a question — is waiting by then (closing would hide it).
    const answered = a()?.requestId;
    window.clearTimeout(closing);
    closing = window.setTimeout(() => {
      const now = a();
      const other = props.agents.question();
      if ((!now || now.requestId === answered) && !other) props.close();
    }, 220);
  };
  const decide = (d: "allow" | "deny" | "always") => {
    const shown = a();
    // Never allow what is not shown in full; "always" only where offered.
    if (settled || !shown || (d !== "deny" && shown.truncated) || (d === "always" && !shown.always)) return;
    props.agents.decide(shown.requestId, d);
    done();
  };
  const inTerminal = () => {
    const shown = a();
    if (settled || !shown) return;
    props.agents.decline(shown.requestId);
    if (shown.sessionId) props.agents.openTerminal(shown.sessionId);
    done();
  };

  // The keyboard only after a click on the card: a "y" typed in another app
  // while the pointer passes over must never answer anything.
  const takeKeys = (e: PointerEvent) => {
    if (settled || (e.target as Element).closest("button")) return;
    setKeys(true);
    kb.claim();
    requestAnimationFrame(() => card.focus());
  };
  const onKey = (e: KeyboardEvent) => {
    if (!keys() || settled) return;
    const k = e.key.toLowerCase();
    if (k === "y" && !a()?.truncated) decide("allow");
    else if (k === "a" && a()?.always) decide("always");
    else if (k === "n") decide("deny");
    else if (k === "escape") inTerminal();
    else return;
    e.preventDefault();
  };

  return (
    <div class="ap" ref={card} tabIndex={-1} onPointerDown={takeKeys} onKeyDown={onKey} aria-live="assertive">
      <div class="ap-head">
        <StateDot state="approval" />
        <span class="ag-project">{a()?.project || agentName(props.catalog, a()?.agent)}</span>
        <span class="ag-agent">{t("agent.approval.needsFrom", { agent: agentName(props.catalog, a()?.agent) })}</span>
        <span class="ag-grow" />
        <span class="ap-tool">{toolLabel(props.catalog, a()?.tool ?? null)}</span>
      </div>
      <Show when={a()?.purpose}>{(why) => <div class="ap-purpose">{why()}</div>}</Show>
      <div class="ap-target scrolls" tabIndex={0} aria-label={t("agent.approval.target")}>
        {a()?.target || toolLabel(props.catalog, a()?.tool ?? null) || "…"}
      </div>
      <Show when={a()?.truncated}>
        <div class="ap-note">{t("agent.approval.truncated")}</div>
      </Show>
      <div class="ap-actions">
        <Show
          when={!a()?.truncated}
          fallback={
            <button class="pill primary" onClick={inTerminal}>
              {t("agent.approval.inTerminal")}
            </button>
          }
        >
          <button class="pill" onClick={() => decide("deny")} aria-keyshortcuts={keys() ? "N" : undefined}>
            {t("agent.approval.deny")}
            <Show when={keys()}>
              <kbd>N</kbd>
            </Show>
          </button>
          <Show when={a()?.always}>
            <button class="pill" onClick={() => decide("always")} title={t("agent.approval.alwaysHint")} aria-keyshortcuts={keys() ? "A" : undefined}>
              {t("agent.approval.always")}
              <Show when={keys()}>
                <kbd>A</kbd>
              </Show>
            </button>
          </Show>
          <button class="pill primary" onClick={() => decide("allow")} aria-keyshortcuts={keys() ? "Y" : undefined}>
            {t("agent.approval.allow")}
            <Show when={keys()}>
              <kbd>Y</kbd>
            </Show>
          </button>
        </Show>
      </div>
    </div>
  );
}
