import { describe, expect, it } from "vitest";
import { demoItems, followRepo, followWorkflow, liveShown, liveWords, queueNews, repoFollowed, workflowFollowed, NEWS_QUEUE } from "./live";
import type { LiveItem } from "../shared/bridge";

const it_ = (id: string, over: Partial<LiveItem> = {}): LiveItem => ({ id, source: "ci", kind: "running", tone: "running", title: "jgr-ry/Astra · CI", detail: "main", atMs: 0, news: false, ...over });

describe("live integrations on the island", () => {
  it("news comes first, then the newest thing going on", () => {
    const a = it_("ci:1", { atMs: 1 });
    const b = it_("deploy:1", { source: "deploy", atMs: 5 });
    expect(liveShown(null, [a, b])?.id).toBe("deploy:1");
    const n = it_("money:1", { source: "money", news: true });
    expect(liveShown(n, [a, b])?.id).toBe("money:1");
    expect(liveShown(null, [])).toBeNull();
  });

  it("queues news once each, bounded", () => {
    let q = queueNews([], [it_("a"), it_("b")]);
    q = queueNews(q, [it_("b"), it_("c")]);
    expect(q.map((x) => x.id)).toEqual(["a", "b", "c"]);
    q = queueNews(q, Array.from({ length: 9 }, (_, i) => it_(`n${i}`)));
    expect(q.length).toBe(NEWS_QUEUE);
    expect(q[q.length - 1].id).toBe("n8");
  });

  it("words each source", () => {
    const t = (k: string, a?: Record<string, string>) => `${k}${a ? JSON.stringify(a) : ""}`;
    expect(liveWords(it_("ci:1"), t)).toEqual({ label: "Astra · CI", value: null });
    expect(liveWords(it_("d", { source: "deploy", kind: "building", title: "web" }), t).label).toBe('bubble.live.deploy.building{"name":"web"}');
    expect(liveWords(it_("d", { source: "deploy", kind: "ready", title: "web", detail: "web.vercel.app" }), t).label).toBe("web.vercel.app");
    expect(liveWords(it_("m", { source: "money", kind: "paid", title: "+29,00 €", detail: "Juan Pérez" }), t)).toEqual({ label: "Juan Pérez", value: "+29,00 €" });
    expect(liveWords(it_("m", { source: "money", kind: "dispute", title: "49,00 €", detail: null }), t)).toEqual({ label: "bubble.live.money.dispute", value: "49,00 €" });
    expect(liveWords(it_("m", { source: "money", kind: "failed", title: "1 €", detail: "Luis" }), t).label).toBe("bubble.live.money.failed · Luis");
    expect(liveWords(it_("b", { source: "booking", kind: "booked", title: "Marta", detail: "vie 10:30" }), t)).toEqual({ label: 'bubble.live.booking.booked{"who":"Marta"}', value: "vie 10:30" });
  });

  it("follows repositories and some of their workflows", () => {
    let f = followRepo([], "a/b", true);
    expect(f).toEqual(["a/b"]);
    expect(workflowFollowed(f, "a/b", "CI")).toBe(true);
    f = followWorkflow(f, "a/b", "Release", false, ["CI", "Release"]);
    expect(f).toEqual(["a/b:CI"]);
    expect(repoFollowed(f, "a/b")).toBe(true);
    f = followWorkflow(f, "a/b", "Release", true, ["CI", "Release"]);
    expect(f).toEqual(["a/b"]);
    f = followWorkflow(["x/y", "a/b:CI"], "a/b", "CI", false, ["CI", "Release"]);
    expect(f).toEqual(["x/y"]);
    expect(followRepo(["a/b:CI", "x/y"], "a/b", false)).toEqual(["x/y"]);
  });

  it("the browser preview has a sample of each", () => {
    const d = demoItems(new URLSearchParams("ci&deploy=ready&stripe=refund&cal=cancelled"), 1);
    expect(d.ongoing.map((x) => x.kind)).toEqual(["running"]);
    expect(d.news.map((x) => x.kind)).toEqual(["ready", "refund", "cancelled"]);
  });
});
