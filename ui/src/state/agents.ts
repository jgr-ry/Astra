// Agent sessions and the pending permission request, fed by Rust (`astra://agents`).
//
// In a plain browser (`npm run dev`), `?agent` fakes a working Claude Code
// session and `?approval` a permission request.

import { createMemo, createSignal, type Accessor } from "solid-js";
import { bridge, IS_TAURI, on, type AgentApproval, type AgentSession, type AgentsPayload } from "../shared/bridge";

export interface AgentsStore {
  sessions: Accessor<AgentSession[]>;
  approval: Accessor<AgentApproval | null>;
  /** The session the panel shows (the user's pick, else the one Rust ranks first). */
  focused: Accessor<AgentSession | null>;
  /** Anything worth a view. */
  active: Accessor<boolean>;
  setFocus(id: string): void;
  decide(decision: "allow" | "deny"): void;
  /** Answer it in the terminal instead. */
  decline(): void;
  /** The permission card is on screen. */
  ack(requestId: string): void;
  openTerminal(sessionId: string): void;
  /** VS Code is installed: a session's project can be opened in it. */
  editor: Accessor<boolean>;
  openEditor(sessionId: string): void;
  dispose(): void;
}

export function createAgentsStore(): AgentsStore {
  const [payload, setPayload] = createSignal<AgentsPayload>({ sessions: [], approval: null, focus: null });
  const [picked, setPicked] = createSignal<string | null>(null);
  const [editor, setEditor] = createSignal(!IS_TAURI);
  void bridge.agentEditorAvailable().then((v) => v !== null && setEditor(v));

  const unlisten = on<AgentsPayload>("astra://agents", setPayload);
  void bridge.agentsSnapshot().then((p) => p && setPayload(p));
  if (!IS_TAURI) demo(setPayload);

  const sessions = () => payload().sessions;
  const focused = createMemo(() => {
    const all = sessions();
    const want = payload().approval?.sessionId ?? picked() ?? payload().focus;
    return all.find((s) => s.id === want) ?? all.find((s) => s.id === payload().focus) ?? all[0] ?? null;
  });

  return {
    sessions,
    approval: () => payload().approval,
    focused,
    active: () => payload().approval !== null || sessions().some((s) => s.state !== "idle" || s.steps.length > 0),
    setFocus: setPicked,
    decide(decision) {
      const a = payload().approval;
      if (!a) return;
      // The card goes at once; Rust confirms with the next update.
      setPayload((p) => ({ ...p, approval: null }));
      void bridge.agentDecide(a.requestId, decision);
    },
    decline() {
      const a = payload().approval;
      if (!a) return;
      setPayload((p) => ({ ...p, approval: null }));
      void bridge.agentDecline(a.requestId);
    },
    ack: (requestId) => void bridge.agentAck(requestId),
    openTerminal: (sessionId) => void bridge.agentFocusTerminal(sessionId),
    editor,
    openEditor: (sessionId) => void bridge.agentOpenEditor(sessionId),
    dispose: () => void unlisten.then((f) => f()),
  };
}

function demo(set: (p: AgentsPayload) => void): void {
  const q = new URLSearchParams(location.search);
  if (!q.has("agent") && !q.has("approval")) return;
  const now = Date.now();
  const session: AgentSession = {
    id: "demo",
    agent: "claude",
    project: "astra",
    cwd: "C:\\Users\\dev\\astra",
    state: q.has("approval") ? "approval" : "working",
    steps: [
      { kind: "prompt", tool: null, detail: "Add a Now Playing view to the panel" },
      { kind: "tool", tool: "Read", detail: "Panel.tsx" },
      { kind: "tool", tool: "Edit", detail: "media.css" },
      { kind: "tool", tool: "Bash", detail: "npx vitest run" },
    ],
    stepCount: 4,
    startedAtMs: now - 95_000,
    updatedAtMs: now,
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
          target: "git push --force-with-lease origin main",
          receivedAtMs: now,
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
      set({ sessions: [{ ...session }], approval: null, focus: "demo" });
    }, 2200);
  }
}
