// Typed bridge to the Rust side. In a plain browser (`npm run dev`) every call is
// a no-op, so the bodies can be iterated on without building the app.
//
// Types mirror crates/astra-app/src/{commands,surface,media,agents}.rs. They are written by
// hand for M1; generating them from Rust (ts-rs) is tracked in docs/dev/M1.md.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** The surface window: the full width of a monitor, hanging from its top edge. */
export interface Placement {
  /** The monitor in window-logical pixels. */
  bounds: Rect;
  scale: number;
  windowWidth: number;
  windowHeight: number;
}

export interface ResolvedLanguage {
  tag: string;
  source: "manual" | "system" | "fallback";
  detected: string | null;
}

export interface BootInfo {
  version: string;
  language: ResolvedLanguage;
  theme: "dark" | "light";
  reducedMotion: boolean;
  /** Developer Mode: outline the window and show the body's state. */
  outline: boolean;
  placement: Placement | null;
}

export interface CursorEvent {
  x: number;
  y: number;
  far: boolean;
}

/** A press on the drop (tap) or a request to open by itself (reveal), at `x`. */
export interface AtX {
  x: number;
}

/** The system's current media session (crates/astra-core/src/media.rs). */
export interface MediaInfo {
  appId: string;
  app: string;
  title: string;
  artist: string;
  album: string;
  playing: boolean;
  canToggle: boolean;
  canNext: boolean;
  canPrevious: boolean;
  positionMs: number | null;
  durationMs: number | null;
  /** When the player reported `positionMs` (Unix ms). */
  updatedAtMs: number | null;
  /** Changes when the cover art does; 0 = none. */
  artworkId: number;
}

export interface MediaPayload {
  info: MediaInfo | null;
  /** `data:` URL, only when the art changed (or in a snapshot). */
  artwork: string | null;
}

export type MediaAction = "toggle" | "next" | "previous";

/** Agent sessions (crates/astra-core/src/agents.rs). */
export type AgentState = "idle" | "thinking" | "working" | "approval" | "question" | "finished" | "error" | "rateLimited";
export type StepKind = "prompt" | "tool" | "failure" | "subagentStart" | "subagentStop" | "note";

export interface AgentStep {
  kind: StepKind;
  tool: string | null;
  detail: string;
}

export interface AgentSession {
  id: string;
  agent: string;
  project: string;
  cwd: string;
  state: AgentState;
  steps: AgentStep[];
  stepCount: number;
  startedAtMs: number;
  updatedAtMs: number;
}

export interface AgentApproval {
  requestId: string;
  sessionId: string;
  project: string;
  tool: string;
  /** What exactly would be allowed: the command, the file, the URL… */
  target: string;
  receivedAtMs: number;
}

export interface AgentsPayload {
  sessions: AgentSession[];
  approval: AgentApproval | null;
  focus: string | null;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T | null> {
  if (!IS_TAURI) return null;
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    console.error(`[astra] ${cmd} failed`, err);
    return null;
  }
}

export const bridge = {
  boot: () => call<BootInfo>("surface_boot"),
  setShape: (x: number, y: number, width: number, height: number) =>
    call<void>("surface_set_shape", { x, y, width, height }),
  setExpanded: (expanded: boolean) => call<void>("bubble_set_expanded", { expanded }),
  log: (level: "error" | "warn" | "info" | "debug", message: string) => call<void>("ui_log", { level, message }),
  mediaSnapshot: () => call<MediaPayload>("media_snapshot"),
  mediaCommand: (action: MediaAction) => call<void>("media_command", { action }),
  agentsSnapshot: () => call<AgentsPayload>("agents_snapshot"),
  agentAck: (requestId: string) => call<void>("agent_ack", { requestId }),
  agentDecide: (requestId: string, decision: "allow" | "deny") => call<void>("agent_decide", { requestId, decision }),
  agentFocusTerminal: (sessionId: string) => call<boolean>("agent_focus_terminal", { sessionId }),
};

export type EventName =
  | "astra://placement"
  | "astra://cursor"
  | "astra://tap"
  | "astra://outside-press"
  | "astra://reveal"
  | "astra://media"
  | "astra://agents";

export async function on<T>(name: EventName, handler: (payload: T) => void): Promise<() => void> {
  if (!IS_TAURI) return () => {};
  return listen<T>(name, (e) => handler(e.payload));
}
