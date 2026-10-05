// Claude Code in the panel: what the session is doing (a live list of its last
// steps) and, when it asks, the permission card with Deny / Allow.

import { createEffect, createMemo, createSignal, For, on, onCleanup, Show, type JSX } from "solid-js";
import { chatBridge, type AgentSession, type AgentState, type AgentStep } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { AgentsStore } from "../../state/agents";
import type { ViewSpec } from "../Panel";
import "./agent.css";

export const AGENT_SIZE = { width: 440, height: 150 };
export const APPROVAL_SIZE = { width: 470, height: 192 };
/** Steps on show; older ones fade out above. */
const VISIBLE_STEPS = 3;
const ROW = 22;

export function agentView(catalog: Catalog, agents: AgentsStore): ViewSpec {
  return { id: "agent", size: AGENT_SIZE, render: () => <AgentOverview catalog={catalog} agents={agents} /> };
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

function agentName(catalog: Catalog, s: AgentSession | null): string {
  return !s || s.agent === "claude" ? catalog.t("agent.claudeCode") : s.agent;
}

function StateDot(props: { state: AgentState | undefined }): JSX.Element {
  return <span class="ag-dot" data-state={props.state ?? "idle"} />;
}

interface Row {
  key: number;
  step: AgentStep;
}

function AgentOverview(props: { catalog: Catalog; agents: AgentsStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.catalog.t(k, a);
  const s = () => props.agents.focused();

  // Rows keep their identity across updates, so a new step slides in and the
  // others move up instead of the whole list being redrawn.
  let cache = new Map<number, Row>();
  let cachedFor = "";
  const rows = createMemo<Row[]>(() => {
    const session = s();
    if (!session) return [];
    if (session.id !== cachedFor) {
      cache = new Map();
      cachedFor = session.id;
    }
    const first = session.stepCount - session.steps.length;
    const shown = session.steps.slice(-VISIBLE_STEPS);
    const offset = session.steps.length - shown.length;
    const next = new Map<number, Row>();
    const list = shown.map((step, i) => {
      const key = first + offset + i;
      const row = cache.get(key) ?? { key, step };
      next.set(key, row);
      return row;
    });
    cache = next;
    return list;
  });

  const others = () => props.agents.sessions().filter((x) => x.id !== s()?.id).slice(0, 3);

  return (
    <div class="ag" data-state={s()?.state ?? "idle"}>
      <div class="ag-head">
        <StateDot state={s()?.state} />
        <span class="ag-project">{s()?.project || agentName(props.catalog, s())}</span>
        <span class="ag-agent">{agentName(props.catalog, s())}</span>
        <span class="ag-grow" />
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
      </div>

      <div class="ag-steps" style={{ height: `${VISIBLE_STEPS * ROW}px` }}>
        <For each={rows()}>
          {(row) => {
            const age = () => rows().length - 1 - rows().indexOf(row);
            const text = stepText(props.catalog, row.step);
            return (
              <div class="ag-step" data-age={age()} style={{ "--y": `${(VISIBLE_STEPS - 1 - age()) * ROW}px` }}>
                <Show when={text.label}>
                  <span class="ag-step-label">{text.label}</span>
                </Show>
                <span class="ag-step-detail" data-kind={row.step.kind}>
                  {text.detail}
                </span>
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
                <span>{o.project || agentName(props.catalog, o)}</span>
              </button>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}

function ApprovalCard(props: { catalog: Catalog; agents: AgentsStore; close: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.catalog.t(k, a);
  const a = () => props.agents.approval();
  const [keys, setKeys] = createSignal(false);
  let card!: HTMLDivElement;

  // Tell Rust the card is on screen: only then does Claude Code wait for us.
  createEffect(
    on(
      () => a()?.requestId,
      (id) => {
        if (id) props.agents.ack(id);
      },
    ),
  );
  onCleanup(() => keys() && void chatBridge.setFocusable(false));

  const done = () => {
    if (keys()) void chatBridge.setFocusable(false);
    window.setTimeout(props.close, 220);
  };
  const decide = (d: "allow" | "deny") => {
    // Never allow what is not shown in full.
    if (d === "allow" && a()?.truncated) return;
    props.agents.decide(d);
    done();
  };
  const inTerminal = () => {
    const s = a()?.sessionId;
    props.agents.decline();
    if (s) props.agents.openTerminal(s);
    done();
  };

  // The keyboard only after a click on the card: a "y" typed in another app
  // while the pointer passes over must never answer anything.
  const takeKeys = (e: PointerEvent) => {
    if ((e.target as Element).closest("button")) return;
    setKeys(true);
    void chatBridge.setFocusable(true);
    requestAnimationFrame(() => card.focus());
  };
  const onKey = (e: KeyboardEvent) => {
    if (!keys()) return;
    const k = e.key.toLowerCase();
    if (k === "y" && !a()?.truncated) decide("allow");
    else if (k === "n") decide("deny");
    else if (k === "escape") inTerminal();
    else return;
    e.preventDefault();
  };

  return (
    <div class="ap" ref={card} tabIndex={-1} onPointerDown={takeKeys} onKeyDown={onKey} aria-live="assertive">
      <div class="ap-head">
        <StateDot state="approval" />
        <span class="ag-project">{a()?.project || t("agent.claudeCode")}</span>
        <span class="ag-agent">{t("agent.approval.needs")}</span>
        <span class="ag-grow" />
        <span class="ap-tool">{toolLabel(props.catalog, a()?.tool ?? null)}</span>
      </div>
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
