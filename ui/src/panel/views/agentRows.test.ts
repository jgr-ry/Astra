import { describe, expect, it } from "vitest";
import type { AgentStep, FileChange } from "../../shared/bridge";
import { stepRows } from "./agentRows";

const step = (detail: string, change?: FileChange): AgentStep => ({ kind: "tool", tool: "Edit", detail, change });
const change: FileChange = { path: "/p/a.ts", file: "a.ts", added: 2, removed: 1, lines: [], truncated: false, written: false };

describe("agent step rows", () => {
  it("a step on screen that gets its change shows it, and keeps its row", () => {
    let r = stepRows(new Map(), { stepCount: 2, steps: [step("read"), step("edit a.ts")] }, 3);
    const before = r.rows[1];
    expect(before.step().change).toBeUndefined();
    // PostToolUse: the same step (same index), now with its change.
    r = stepRows(r.cache, { stepCount: 2, steps: [step("read"), step("edit a.ts", change)] }, 3);
    expect(r.rows[1]).toBe(before);
    expect(r.rows[1].step().change?.added).toBe(2);
  });

  it("only the last steps are shown, keyed by their place in the session", () => {
    const steps = ["a", "b", "c", "d"].map((d) => step(d));
    // The session keeps 4 of its 10 steps; 3 are shown.
    const r = stepRows(new Map(), { stepCount: 10, steps }, 3);
    expect(r.rows.map((x) => x.key)).toEqual([7, 8, 9]);
    expect(r.rows.map((x) => x.step().detail)).toEqual(["b", "c", "d"]);
    // A new step: two rows stay (same objects), the oldest leaves.
    const next = stepRows(r.cache, { stepCount: 11, steps: [...steps.slice(1), step("e")] }, 3);
    expect(next.rows[0]).toBe(r.rows[1]);
    expect(next.rows[1]).toBe(r.rows[2]);
    expect(next.cache.has(7)).toBe(false);
  });
});
