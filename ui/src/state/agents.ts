// Agent sessions and the pending permission request, fed by Rust (`astra://agents`).
//
// In a plain browser (`npm run dev`), `?agent` fakes a working Claude Code
// session and `?approval` a permission request.

import { createMemo, createSignal, type Accessor } from "solid-js";
import { bridge, IS_TAURI, on, type AgentApproval, type AgentQuestion, type AgentSession, type AgentsPayload } from "../shared/bridge";

export interface AgentsStore {
  sessions: Accessor<AgentSession[]>;
  approval: Accessor<AgentApproval | null>;
  /** Claude's multiple-choice questions waiting for answers. */
  question: Accessor<AgentQuestion | null>;
  /** The session the panel shows (the user's pick, else the one Rust ranks first). */
  focused: Accessor<AgentSession | null>;
  /** Anything worth a view. */
  active: Accessor<boolean>;
  setFocus(id: string): void;
  /**
   * Decides the request the user saw (`requestId`); a different one — it
   * arrived while the answered card was leaving — is left alone.
   */
  decide(requestId: string, decision: "allow" | "deny" | "always"): void;
  /** Answer it in the terminal instead. */
  decline(requestId: string): void;
  /** The permission (or question) card is on screen. */
  ack(requestId: string): void;
  /** Answers: per question, the chosen option numbers or the user's own words. */
  answer(requestId: string, picks: number[][], other: (string | null)[]): void;
  /** Answer the question in the terminal instead. */
  declineQuestion(requestId: string): void;
  openTerminal(sessionId: string): void;
  /** The system lets ASTRA bring a session's terminal to the front. */
  terminal: Accessor<boolean>;
  /** VS Code is installed: a session's project can be opened in it. */
  editor: Accessor<boolean>;
  openEditor(sessionId: string): void;
  dispose(): void;
}

/**
 * The session the panel shows: the one asking (a permission, then a question),
 * else the user's pick, else the one Rust ranks first, else the first. A pick
 * that is gone falls back the same way.
 */
export function focusedSession(p: AgentsPayload, picked: string | null): AgentSession | null {
  const all = p.sessions;
  const want = p.approval?.sessionId ?? p.question?.sessionId ?? picked ?? p.focus;
  return all.find((s) => s.id === want) ?? all.find((s) => s.id === p.focus) ?? all[0] ?? null;
}

export function createAgentsStore(terminal: Accessor<boolean> = () => true): AgentsStore {
  const [payload, setPayload] = createSignal<AgentsPayload>({ sessions: [], approval: null, question: null, focus: null });
  const [picked, setPicked] = createSignal<string | null>(null);
  const [editor, setEditor] = createSignal(!IS_TAURI);
  void bridge.agentEditorAvailable().then((v) => v !== null && setEditor(v));

  const unlisten = on<AgentsPayload>("astra://agents", setPayload);
  void bridge.agentsSnapshot().then((p) => p && setPayload(p));
  if (!IS_TAURI) demo(setPayload);

  const sessions = () => payload().sessions;
  const focused = createMemo(() => focusedSession(payload(), picked()));

  return {
    sessions,
    approval: () => payload().approval,
    question: () => payload().question,
    focused,
    active: () =>
      payload().approval !== null || payload().question !== null || sessions().some((s) => s.state !== "idle" || s.steps.length > 0),
    setFocus: setPicked,
    decide(requestId, decision) {
      const a = payload().approval;
      if (a?.requestId !== requestId) return;
      // The card goes at once; Rust confirms with the next update.
      setPayload((p) => ({ ...p, approval: null }));
      void bridge.agentDecide(a.requestId, decision);
    },
    decline(requestId) {
      const a = payload().approval;
      if (a?.requestId !== requestId) return;
      setPayload((p) => ({ ...p, approval: null }));
      void bridge.agentDecline(a.requestId);
    },
    ack: (requestId) => void bridge.agentAck(requestId),
    answer(requestId, picks, other) {
      const q = payload().question;
      if (q?.requestId !== requestId) return;
      setPayload((p) => ({ ...p, question: null }));
      void bridge.agentAnswer(q.requestId, picks, other);
    },
    declineQuestion(requestId) {
      const q = payload().question;
      if (q?.requestId !== requestId) return;
      setPayload((p) => ({ ...p, question: null }));
      void bridge.agentDecline(q.requestId);
    },
    openTerminal: (sessionId) => void bridge.agentFocusTerminal(sessionId),
    terminal,
    editor,
    openEditor: (sessionId) => void bridge.agentOpenEditor(sessionId),
    dispose: () => void unlisten.then((f) => f()),
  };
}

function demo(set: (p: AgentsPayload) => void): void {
  const q = new URLSearchParams(location.search);
  if (!q.has("agent") && !q.has("approval") && !q.has("question")) return;
  const now = Date.now();
  const session: AgentSession = {
    id: "demo",
    agent: "claude",
    project: "astra",
    cwd: "C:\\Users\\dev\\astra",
    state: q.has("approval") ? "approval" : q.has("question") ? "question" : "working",
    steps: [
      { kind: "prompt", tool: null, detail: "Add a Now Playing view to the panel" },
      { kind: "tool", tool: "Read", detail: "Panel.tsx" },
      {
        kind: "tool",
        tool: "Edit",
        detail: "media.css",
        change: {
          path: "C:\\Users\\dev\\astra\\ui\\src\\media.css",
          file: "media.css",
          added: 3,
          removed: 1,
          written: false,
          truncated: false,
          lines: [
            { kind: "context", text: ".np-title {" },
            { kind: "del", text: "  font-size: 14px;" },
            { kind: "add", text: "  font-size: 15px;" },
            { kind: "add", text: "  letter-spacing: -0.01em;" },
            { kind: "add", text: "  font-weight: 600;" },
            { kind: "context", text: "}" },
          ],
        },
      },
      { kind: "tool", tool: "Bash", detail: "npx vitest run" },
    ],
    stepCount: 4,
    startedAtMs: now - 95_000,
    updatedAtMs: now,
    edits: { files: 1, added: 3, removed: 1 },
  };
  set({
    sessions: [session],
    approval: q.has("approval")
      ? {
          requestId: "demo-1",
          sessionId: "demo",
          project: "astra",
          tool: "Bash",
          truncated: false,
          always: true,
          purpose: "Subir los cambios",
          target: "git push --force-with-lease origin main",
          receivedAtMs: now,
          agent: "claude",
        }
      : null,
    question: q.has("question")
      ? {
          requestId: "demo-q",
          sessionId: "demo",
          agent: "claude",
          project: "astra",
          receivedAtMs: now,
          questions: [
            {
              question: "Which database should the sync service use?",
              header: "Database",
              multiSelect: false,
              options: [
                { label: "PostgreSQL", description: "Relational, already in the stack" },
                { label: "SQLite", description: "One file, nothing to run" },
              ],
            },
            {
              question: "Which extras should I add?",
              header: "Extras",
              multiSelect: true,
              options: [
                { label: "Auth", description: "Sign-in with the existing provider" },
                { label: "Search", description: "Full-text search" },
                { label: "Cache", description: "" },
              ],
            },
          ],
        }
      : null,
    focus: "demo",
  });
  if (q.has("agent")) {
    const tools: [string, string][] = [
      ["Grep", "positionAt"],
      ["Edit", "mediaTime.ts"],
      ["Bash", "cargo test -p astra-core"],
      ["Read", "surface.rs"],
      ["WebSearch", "SMTC timeline properties"],
    ];
    let i = 0;
    window.setInterval(() => {
      const [tool, detail] = tools[i++ % tools.length];
      session.steps = [...session.steps, { kind: "tool" as const, tool, detail }].slice(-24);
      session.stepCount += 1;
      session.updatedAtMs = Date.now();
      set({ sessions: [{ ...session }], approval: null, question: null, focus: "demo" });
    }, 2200);
  }
}
