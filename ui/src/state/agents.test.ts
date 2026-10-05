import { describe, expect, it, vi } from "vitest";
import type { AgentApproval, AgentQuestion, AgentSession, AgentsPayload } from "../shared/bridge";

// The store against a stand-in for Rust: the decisions it sends, and its events.
const h = vi.hoisted(() => ({ calls: [] as string[], listener: null as ((p: unknown) => void) | null }));
vi.mock("../shared/bridge", () => ({
  IS_TAURI: true,
  on: async (_name: string, handler: (p: unknown) => void) => {
    h.listener = handler;
    return () => {};
  },
  bridge: {
    agentsSnapshot: async () => null,
    agentEditorAvailable: async () => null,
    agentAck: async () => {},
    agentDecide: async (id: string, d: string) => void h.calls.push(`decide ${id} ${d}`),
    agentDecline: async (id: string) => void h.calls.push(`decline ${id}`),
    agentAnswer: async (id: string) => void h.calls.push(`answer ${id}`),
    agentFocusTerminal: async () => true,
    agentOpenEditor: async () => true,
  },
}));

import { createAgentsStore, focusedSession } from "./agents";

const session = (id: string): AgentSession => ({
  id,
  agent: "claude",
  project: id,
  cwd: "",
  state: "working",
  steps: [],
  stepCount: 0,
  startedAtMs: 0,
  updatedAtMs: 0,
  edits: { files: 0, added: 0, removed: 0 },
});
const approval = (sessionId: string): AgentApproval => ({
  requestId: "r",
  sessionId,
  agent: "claude",
  project: "",
  tool: "Bash",
  target: "ls",
  truncated: false,
  receivedAtMs: 0,
});
const question = (sessionId: string): AgentQuestion => ({ requestId: "q", sessionId, agent: "claude", project: "", questions: [] }) as unknown as AgentQuestion;
const payload = (p: Partial<AgentsPayload>): AgentsPayload => ({ sessions: [session("a"), session("b"), session("c")], approval: null, question: null, focus: null, ...p });

describe("which agent session the panel shows", () => {
  it("the one asking first, then the user's pick, then Rust's, then the first", () => {
    expect(focusedSession(payload({ approval: approval("c"), question: question("b") }), "a")?.id).toBe("c");
    expect(focusedSession(payload({ question: question("b") }), "a")?.id).toBe("b");
    expect(focusedSession(payload({ focus: "c" }), "a")?.id).toBe("a");
    expect(focusedSession(payload({ focus: "c" }), null)?.id).toBe("c");
    expect(focusedSession(payload({}), null)?.id).toBe("a");
  });

  it("a pick that is gone falls back to Rust's choice; no sessions, none", () => {
    expect(focusedSession(payload({ focus: "b" }), "gone")?.id).toBe("b");
    expect(focusedSession(payload({ sessions: [] }), "a")).toBeNull();
  });
});

describe("answering a request", () => {
  it("only the request the user saw is answered; one that arrived meanwhile is left alone", () => {
    const store = createAgentsStore();
    h.listener?.(payload({ approval: { ...approval("a"), requestId: "B" } }));
    // The card that showed request A is leaving; a "y" reaches it after B arrived.
    store.decide("A", "allow");
    store.decline("A");
    expect(h.calls).toEqual([]);
    expect(store.approval()?.requestId).toBe("B");
    store.decide("B", "deny");
    expect(h.calls).toEqual(["decide B deny"]);
    expect(store.approval()).toBeNull();
    // The same for questions.
    h.listener?.(payload({ question: { ...question("a"), requestId: "Q2" } }));
    store.answer("Q1", [[0]], [null]);
    store.declineQuestion("Q1");
    expect(store.question()?.requestId).toBe("Q2");
    store.answer("Q2", [[0]], [null]);
    expect(h.calls).toEqual(["decide B deny", "answer Q2"]);
  });
});
