import { describe, expect, it } from "vitest";
import type { DevBuild, DevServer } from "../shared/bridge";
import { availableViews } from "../panel/router";
import { buildActivity, buildFraction, buildLabel, elapsed, runningBuild, serverActivity } from "./dev";
import { HUD_MS, hudWidth, sampleHud } from "./hud";

const build = (over: Partial<DevBuild> = {}): DevBuild => ({
  id: "b1", pid: 10, tool: "cargo", action: "build", command: "cargo build", project: "astra", startedMs: 1_000, state: "running",
  endedMs: null, code: null, detailed: false, progress: null, errors: 0, warnings: 0, diagnostics: [], ...over,
});
const server = (over: Partial<DevServer> = {}): DevServer => ({
  pid: 20, port: 5173, ports: [5173], name: "vite", runtime: "node", project: "tienda", title: null, onNetwork: false, sinceMs: 0, ...over,
});

describe("para programar", () => {
  it("reads like a stopwatch and names a build as Rust does", () => {
    expect(elapsed(42_400)).toBe("0:42");
    expect(elapsed(3_723_000)).toBe("1:02:03");
    expect(buildLabel(build())).toBe("cargo (astra)");
    expect(buildLabel(build({ project: null, command: "npm run build" }))).toBe("npm run build");
  });

  it("the island shows the newest build going on, with how far when its tool says", () => {
    const old = build({ id: "a", startedMs: 1_000 });
    const fresh = build({ id: "b", startedMs: 5_000, progress: [47, 120] });
    const done = build({ id: "c", startedMs: 9_000, state: "ok" });
    expect(runningBuild([old, fresh, done])?.id).toBe("b");
    expect(runningBuild([done])).toBeNull();
    expect(buildFraction(fresh)).toBeCloseTo(47 / 120);
    expect(buildActivity(fresh, 47_000)).toEqual({ what: "build", action: "build", label: "cargo (astra)", text: "0:42", done: 47 / 120 });
    expect(buildActivity(null, 0)).toBeNull();
  });

  it("the servers: the first one's project and port, and how many more", () => {
    expect(serverActivity([])).toBeNull();
    expect(serverActivity([server()])?.text).toBe(":5173");
    expect(serverActivity([server(), server({ pid: 21, port: 8000, project: null, name: "uvicorn" })])).toMatchObject({ label: "tienda", text: ":5173 +1" });
  });

  it("«Programación» is a page while something is on it, before the user's", () => {
    expect(availableViews({ approval: false, agent: false, media: true, dev: true })[0]).toBe("dev");
    expect(availableViews({ approval: false, agent: false, media: true })).not.toContain("dev");
  });

  it("each alert has a sample, a time on show and room for its words", () => {
    for (const k of ["dev-server", "dev-down", "build-ok", "build-failed", "build-ended"]) {
      const h = sampleHud(k)!;
      expect(h, k).not.toBeNull();
      expect(HUD_MS[h.kind]).toBeGreaterThanOrEqual(3500);
      expect(hudWidth(h)).toBe("lyric");
    }
  });
});
