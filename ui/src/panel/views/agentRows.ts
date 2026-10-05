// The agent view's step rows: pure, so the rule is tested, not eyeballed.
//
// Rows keep their identity across updates (a new step slides in and the
// others move up instead of the list being redrawn), but a kept row still
// takes its step's new content: Rust adds a file's change to a step that is
// already on screen (the edit's PostToolUse), with the same index.

import { createSignal, type Accessor } from "solid-js";
import type { AgentStep } from "../../shared/bridge";

export interface StepRow {
  /** The step's index in the whole session (stable while it is shown). */
  key: number;
  step: Accessor<AgentStep>;
  update(step: AgentStep): void;
}

function same(a: AgentStep, b: AgentStep): boolean {
  if (a.kind !== b.kind || a.tool !== b.tool || a.detail !== b.detail) return false;
  if (a.change === b.change) return true;
  return JSON.stringify(a.change) === JSON.stringify(b.change);
}

function row(key: number, step: AgentStep): StepRow {
  const [get, set] = createSignal(step, { equals: same });
  return { key, step: get, update: (s) => set(() => s) };
}

/**
 * The last `visible` steps of a session as rows, reusing `cache`'s rows for
 * the same keys. Returns the rows and the cache for the next update.
 */
export function stepRows(
  cache: Map<number, StepRow>,
  session: { stepCount: number; steps: AgentStep[] },
  visible: number,
): { rows: StepRow[]; cache: Map<number, StepRow> } {
  const first = session.stepCount - session.steps.length;
  const shown = session.steps.slice(-visible);
  const offset = session.steps.length - shown.length;
  const next = new Map<number, StepRow>();
  const rows = shown.map((step, i) => {
    const key = first + offset + i;
    const kept = cache.get(key);
    if (kept) kept.update(step);
    const r = kept ?? row(key, step);
    next.set(key, r);
    return r;
  });
  return { rows, cache: next };
}
