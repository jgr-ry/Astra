import { describe, expect, it } from "vitest";
import type { AgentSession, RecentFile, WinNotification } from "../shared/bridge";
import { isEmpty, summarize, type AwaySources } from "./away";

const note = (id: number, app: string, at: number): WinNotification => ({ id, appId: app, app, title: "t", body: "b", createdAtMs: at });
const file = (name: string, source: RecentFile["source"], at: number): RecentFile => ({ path: `/x/${name}`, name, size: 1, source, at, image: false, program: false });
const session = (id: string, state: AgentSession["state"], at: number): AgentSession => ({
  id,
  agent: "claude",
  project: "astra",
  cwd: "/astra",
  state,
  steps: [],
  stepCount: 0,
  startedAtMs: 0,
  updatedAtMs: at,
  edits: { files: 0, added: 0, removed: 0 },
});

const src = (over: Partial<AwaySources> = {}): AwaySources => ({
  notifications: () => [],
  sessions: () => [],
  files: () => [],
  notices: () => [],
  chatReplyAt: () => null,
  ...over,
});

describe("while you were away", () => {
  it("counts only what arrived between leaving and coming back", () => {
    const s = summarize(
      src({
        notifications: () => [note(1, "WhatsApp", 50), note(2, "WhatsApp", 150), note(3, "Discord", 160), note(4, "Teams", 170), note(5, "Slack", 180), note(6, "Mail", 400)],
        files: () => [file("a.png", "screenshot", 120), file("b.zip", "download", 130), file("c.zip", "download", 90)],
        sessions: () => [session("s1", "finished", 140), session("s2", "working", 150), session("s3", "question", 20)],
        notices: () => [{ id: "reminder-1", title: "R", text: "Llamar a Ana", at: 110 }, { id: "x", title: "Old", text: "before", at: 10 }],
        chatReplyAt: () => 199,
      }),
      100,
      200,
    );
    expect(s.notifications).toEqual({ count: 4, apps: ["WhatsApp", "Discord", "Teams"], appIds: ["WhatsApp", "Discord", "Teams"] });
    expect(s.files).toEqual({ screenshot: 1, download: 1, phone: 0 });
    expect(s.agents.map((a) => a.id)).toEqual(["s1"]);
    expect(s.notices.map((n) => n.id)).toEqual(["reminder-1"]);
    expect(s.chat).toBe(true);
    expect(isEmpty(s)).toBe(false);
  });

  it("is empty when nothing came (no card then, unless it is the morning)", () => {
    const s = summarize(src({ notifications: () => [note(1, "Mail", 10)], chatReplyAt: () => 5 }), 100, 200);
    expect(isEmpty(s)).toBe(true);
  });

  it("AirPods left by the PC are worth a card on their own", () => {
    const s = summarize(src(), 100, 200);
    expect(isEmpty({ ...s, airpods: null })).toBe(true);
    expect(isEmpty({ ...s, airpods: "AirPods Pro 2" })).toBe(false);
  });
});

describe("opened from «Hola de nuevo»", () => {
  it("builds the page from what the drop holds, even with «Mientras no estabas» off", async () => {
    const { vi } = await import("vitest");
    vi.stubGlobal("location", { search: "" });
    const { createRoot } = await import("solid-js");
    const { createAwayStore } = await import("./away");
    createRoot((dispose) => {
      const store = createAwayStore({
        sources: src({ notifications: () => [note(1, "WhatsApp", 1_500)] }),
        wanted: () => ({ away: false, morning: false }),
        onCard: () => {},
      });
      expect(store.open(5_000, 9_000)).toBe(false);
      expect(store.card()).toBeNull();
      expect(store.open(1_000, 2_000)).toBe(true);
      expect(store.card()?.summary?.notifications.count).toBe(1);
      expect(store.card()?.greeted).toBe(true);
      store.dispose();
      dispose();
    });
    vi.unstubAllGlobals();
  });
});
