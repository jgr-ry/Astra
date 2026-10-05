// Claude Code in the panel: what the session is doing (a live list of its last
// steps) and, when it asks, the permission card with Deny / Allow.

import { createEffect, createMemo, For, on, Show, type JSX } from "solid-js";
import type { AgentSession, AgentState, AgentStep } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { AgentsStore } from "../../state/agents";
import type { ViewSpec } from "../Panel";
import "./agent.css";

export const AGENT_SIZE = { width: 440, height: 150 };
export const APPROVAL_SIZE = { width: 470, height: 168 };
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

  // Tell Rust the card is on screen: only then does Claude Code wait for us.
  createEffect(
    on(
      () => a()?.requestId,
      (id) => {
        if (id) props.agents.ack(id);
      },
    ),
  );

  const decide = (d: "allow" | "deny") => {
    props.agents.decide(d);
    window.setTimeout(props.close, 220);
  };

  return (
    <div class="ap">
      <div class="ap-head">
        <StateDot state="approval" />
        <span class="ag-project">{a()?.project || t("agent.claudeCode")}</span>
        <span class="ag-agent">{t("agent.approval.needs")}</span>
        <span class="ag-grow" />
        <span class="ap-tool">{a()?.tool}</span>
      </div>
      <div class="ap-target" title={a()?.target}>
        {a()?.target || a()?.tool || "…"}
      </div>
      <div class="ap-actions">
        <button class="pill" onClick={() => decide("deny")}>
          {t("agent.approval.deny")}
        </button>
        <button class="pill primary" onClick={() => decide("allow")}>
          {t("agent.approval.allow")}
        </button>
      </div>
    </div>
  );
}
