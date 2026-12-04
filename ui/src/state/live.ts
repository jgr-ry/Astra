// Live integrations on the island (`astra://live`, crates/astra-app/src/live.rs):
// what is going on (a workflow running, a deploy building) stays while it
// lasts; news (a run finished, a payment, a booking) shows for a few
// seconds, one after another, newest last.
//
// In a plain browser: `?ci` (running) or `?ci=success|failure`, `?deploy`
// (building) or `?deploy=ready|error`, `?stripe` (a payment) or
// `?stripe=failed|refund|dispute|subscribed|unsubscribed`, `?cal` (a new
// booking) or `?cal=cancelled|rescheduled`.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { IS_TAURI, liveBridge, on, type LiveItem, type LivePayload, type LiveTone } from "../shared/bridge";

/** How long one piece of news stays on the island. */
export const NEWS_MS = 6000;
/** At most this many waiting their turn (older ones are dropped). */
export const NEWS_QUEUE = 5;

export interface LiveStore {
  /** The item the island shows: the piece of news on show, else the newest thing going on. */
  shown: Accessor<LiveItem | null>;
  ongoing: Accessor<LiveItem[]>;
}

/** The queue after `incoming` news: oldest first, no duplicates, bounded. */
export function queueNews(queue: LiveItem[], incoming: LiveItem[]): LiveItem[] {
  const out = [...queue];
  for (const n of incoming) if (!out.some((q) => q.id === n.id)) out.push(n);
  return out.slice(-NEWS_QUEUE);
}

/** What the island shows: news first (it is short-lived), then what is going
 *  on — the most recent first. */
export function liveShown(news: LiveItem | null, ongoing: LiveItem[]): LiveItem | null {
  if (news) return news;
  return [...ongoing].sort((a, b) => b.atMs - a.atMs)[0] ?? null;
}

export function createLiveStore(onNews: (n: LiveItem) => void, enabled: Accessor<boolean>): LiveStore {
  const [ongoing, setOngoing] = createSignal<LiveItem[]>([]);
  const [current, setCurrent] = createSignal<LiveItem | null>(null);
  let queue: LiveItem[] = [];
  let timer = 0;
  const next = () => {
    window.clearTimeout(timer);
    const n = queue.shift() ?? null;
    setCurrent(n);
    if (!n) return;
    onNews(n);
    timer = window.setTimeout(next, NEWS_MS);
  };
  const apply = (p: LivePayload) => {
    setOngoing(p.ongoing);
    if (p.news.length === 0) return;
    queue = queueNews(queue, p.news);
    if (!current()) next();
  };
  const unlisten = on<LivePayload>("astra://live", apply);
  void liveBridge.snapshot().then((p) => p && apply({ ongoing: p.ongoing, news: [] }));
  onCleanup(() => {
    window.clearTimeout(timer);
    void unlisten.then((f) => f());
  });
  if (!IS_TAURI) {
    const q = new URLSearchParams(location.search);
    const demo = demoItems(q, Date.now());
    if (demo.ongoing.length) setOngoing(demo.ongoing);
    // Browser preview: the news stays on show (no timeout) to look at it.
    if (demo.news[0]) setCurrent(demo.news[0]);
  }
  return {
    shown: () => (enabled() ? liveShown(current(), ongoing()) : null),
    ongoing,
  };
}

function item(id: string, source: LiveItem["source"], kind: string, tone: LiveTone, title: string, detail: string | null, news: boolean, at: number): LiveItem {
  return { id, source, kind, tone, title, detail, atMs: at, news };
}

/** Made-up items for the browser preview (see the header). */
export function demoItems(q: URLSearchParams, at: number): LivePayload {
  const ongoing: LiveItem[] = [];
  const news: LiveItem[] = [];
  const ci = q.get("ci");
  if (ci !== null) {
    if (ci === "" || ci === "running") ongoing.push(item("ci:1", "ci", "running", "running", "Astra · CI", "main", false, at));
    else news.push(item("ci:1", "ci", ci === "failure" ? "failure" : "success", ci === "failure" ? "fail" : "ok", "Astra · CI", "main", true, at));
  }
  const deploy = q.get("deploy");
  if (deploy !== null) {
    if (deploy === "" || deploy === "building") ongoing.push(item("deploy:1", "deploy", "building", "running", "cal-miguelon", "main", false, at - 1));
    else if (deploy === "error") news.push(item("deploy:1", "deploy", "error", "fail", "cal-miguelon", "main", true, at));
    else news.push(item("deploy:1", "deploy", "ready", "ok", "cal-miguelon", "cal-miguelon.vercel.app", true, at));
  }
  const stripe = q.get("stripe");
  if (stripe !== null) {
    const k = stripe || "paid";
    const sample: Record<string, [LiveTone, string, string | null]> = {
      paid: ["ok", "+29,00 €", "Juan Pérez"],
      failed: ["fail", "120,00 €", "Luis Gómez"],
      refund: ["warn", "−15,00 €", "ana@example.com"],
      dispute: ["fail", "49,00 €", null],
      subscribed: ["ok", "9,00 €", "Plan Pro"],
      unsubscribed: ["warn", "9,00 €", "Plan Pro"],
    };
    const [tone, title, detail] = sample[k] ?? sample.paid;
    news.push(item("money:1", "money", sample[k] ? k : "paid", tone, title, detail, true, at));
  }
  const cal = q.get("cal");
  if (cal !== null) {
    const k = cal === "cancelled" || cal === "rescheduled" ? cal : "booked";
    news.push(item("booking:1", "booking", k, k === "booked" ? "ok" : "warn", "Marta", "vie 10:30", true, at));
  }
  return { ongoing, news };
}

/** How the island words an item: the label beside the glyph and, for money
 *  and bookings, the value at the right end (the amount, the time). `t` reads
 *  `bubble.live.<source>.<kind>` with {name} and {who}. */
export function liveWords(n: LiveItem, t: (key: string, args?: Record<string, string>) => string): { label: string; value: string | null } {
  const key = `bubble.live.${n.source}.${n.kind}`;
  switch (n.source) {
    case "ci":
      // "Astra · CI": the repository without its owner, and the workflow.
      return { label: n.title.replace(/^[^/\s]+\//, ""), value: null };
    case "deploy":
      if (n.kind === "ready") return { label: n.detail ?? n.title, value: null };
      return { label: t(key, { name: n.title }), value: null };
    case "money":
      return { label: n.kind === "paid" && n.detail ? n.detail : n.detail ? `${t(key)} · ${n.detail}` : t(key), value: n.title };
    case "booking":
      return { label: t(key, { who: n.title || "—" }), value: n.detail };
  }
}

/** Whether a follow entry belongs to `repo` ("owner/repo" or "owner/repo:Workflow"). */
const belongs = (f: string, repo: string) => f === repo || f.startsWith(`${repo}:`);

/** The repository is followed (all of it or some of its workflows). */
export function repoFollowed(follow: string[], repo: string): boolean {
  return follow.some((f) => belongs(f, repo));
}

/** The follow list with `repo` on (every workflow) or off. */
export function followRepo(follow: string[], repo: string, on: boolean): string[] {
  const rest = follow.filter((f) => !belongs(f, repo));
  return on ? [...rest, repo] : rest;
}

/** The workflow is followed: its own entry, or its whole repository. */
export function workflowFollowed(follow: string[], repo: string, workflow: string): boolean {
  return follow.includes(repo) || follow.includes(`${repo}:${workflow}`);
}

/** The follow list with one of `repo`'s workflows on or off (`all`: the
 *  repository's workflows). All of them on is the repository itself; none,
 *  the repository unfollowed. */
export function followWorkflow(follow: string[], repo: string, workflow: string, on: boolean, all: string[]): string[] {
  const chosen = all.filter((w) => (w === workflow ? on : workflowFollowed(follow, repo, w)));
  const rest = follow.filter((f) => !belongs(f, repo));
  if (chosen.length === 0) return rest;
  if (chosen.length === all.length) return [...rest, repo];
  return [...rest, ...chosen.map((w) => `${repo}:${w}`)];
}
