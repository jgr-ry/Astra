// «Mientras no estabas» and «Buenos días» (ADR 0022): when Rust says the user
// is back after ten minutes or more (`astra://back`), what arrived meanwhile,
// from what the drop already holds — nothing new is read, nothing goes out.
// In the morning (once a day) the card also has the day ahead.
//
// In a plain browser (`npm run dev`), `?back` and `?morning` fake one.

import { createSignal, type Accessor } from "solid-js";
import { awayBridge, IS_TAURI, on, type AgentSession, type AgentState, type BackEvent, type RecentFile, type WinNotification } from "../shared/bridge";

/** What the drop held when the user came back. */
export interface AwaySources {
  notifications: () => WinNotification[];
  sessions: () => AgentSession[];
  files: () => RecentFile[];
  /** Notes waiting in the drop (reminders, events about to begin, automations), with when each came. */
  notices: () => { id: string; title: string; text: string; at: number }[];
  /** When the AI last answered while the chat was not on show. */
  chatReplyAt: () => number | null;
}

export interface AwaySummary {
  /** How many, and the first three apps' names with their ids (`appIds[i]`
   *  is `apps[i]`'s, for its logo). */
  notifications: { count: number; apps: string[]; appIds: string[] };
  agents: { id: string; agent: string; project: string; state: AgentState }[];
  notices: { id: string; title: string; text: string }[];
  files: { screenshot: number; download: number; phone: number };
  chat: boolean;
  /** «Olvidaste los AirPods»: the model heard next to the PC meanwhile (Rust says it). */
  airpods?: string | null;
}

/** What an agent can have done meanwhile that is worth saying. */
const AGENT_NEWS: AgentState[] = ["finished", "question", "approval", "error", "rateLimited"];

/** What arrived between `since` and `until` (Unix ms), from what the drop holds. */
export function summarize(src: AwaySources, since: number, until: number): AwaySummary {
  const within = (t: number) => t >= since && t <= until;
  const notes = src.notifications().filter((n) => within(n.createdAtMs));
  const apps: string[] = [];
  const appIds: string[] = [];
  for (const n of notes) {
    if (apps.includes(n.app)) continue;
    apps.push(n.app);
    appIds.push(n.appId);
  }
  const files = { screenshot: 0, download: 0, phone: 0 };
  // A recording is the user's own doing, not something that arrived.
  for (const f of src.files()) {
    // The iPhone's photos count with what came from the phone.
    const kind = f.source === "iphone" ? "phone" : f.source;
    if (kind !== "recording" && within(f.at)) files[kind]++;
  }
  const reply = src.chatReplyAt();
  return {
    notifications: { count: notes.length, apps: apps.slice(0, 3), appIds: appIds.slice(0, 3) },
    agents: src
      .sessions()
      .filter((s) => within(s.updatedAtMs) && AGENT_NEWS.includes(s.state))
      .map((s) => ({ id: s.id, agent: s.agent, project: s.project, state: s.state })),
    notices: src
      .notices()
      .filter((n) => within(n.at))
      .map(({ id, title, text }) => ({ id, title, text })),
    files,
    chat: reply !== null && within(reply),
  };
}

export function isEmpty(s: AwaySummary): boolean {
  return (
    s.notifications.count === 0 &&
    s.agents.length === 0 &&
    s.notices.length === 0 &&
    s.files.screenshot + s.files.download + s.files.phone === 0 &&
    !s.chat &&
    !s.airpods
  );
}

export interface BackCard {
  since: number;
  until: number;
  morning: boolean;
  /** What arrived meanwhile (null: nothing, or «Mientras no estabas» is off). */
  summary: AwaySummary | null;
  /** «Hola de nuevo» greets in the island just now: the drop does not come
   *  out for this card (the greeting's tap opens it). */
  greeted?: boolean;
}

export interface AwayStore {
  card: Accessor<BackCard | null>;
  /** «Hola de nuevo» tapped: the page with what arrived between `since` and
   *  `until`, even with «Mientras no estabas» off. False when nothing did. */
  open(since: number, until: number): boolean;
  dismiss(): void;
  dispose(): void;
}

export function createAwayStore(opts: {
  sources: AwaySources;
  wanted: () => { away: boolean; morning: boolean };
  /** A card to show (the page decides when it is worth coming out for). */
  onCard: (card: BackCard) => void;
}): AwayStore {
  const [card, setCard] = createSignal<BackCard | null>(null);
  const take = (e: BackEvent) => {
    const w = opts.wanted();
    const morning = e.morning && w.morning;
    const s = w.away && e.until > e.since ? { ...summarize(opts.sources, e.since, e.until), airpods: e.airpodsLeft ?? null } : null;
    const summary = s && !isEmpty(s) ? s : null;
    if (!morning && !summary) return;
    const card = { since: e.since, until: e.until, morning, summary, greeted: e.greeted ?? false };
    setCard(card);
    opts.onCard(card);
  };
  const unlisten = on<BackEvent>("astra://back", take);
  // The first start of the day: good morning.
  void awayBridge.boot().then((e) => e && take(e));
  if (!IS_TAURI) {
    const q = new URLSearchParams(location.search);
    if (q.has("back") || q.has("morning")) {
      const now = Date.now();
      const card: BackCard = {
        since: now - 42 * 60_000,
        until: now,
        morning: q.has("morning"),
        summary: {
          notifications: { count: 3, apps: ["WhatsApp", "Discord"], appIds: ["WhatsApp", "Discord"] },
          agents: [{ id: "s1", agent: "claude", project: "astra", state: "finished" }],
          notices: [{ id: "reminder-1", title: "Recordatorio", text: "Llamar a Ana" }],
          files: { screenshot: 1, download: 2, phone: 0 },
          chat: false,
          airpods: q.has("airpodsLeft") ? "AirPods Pro 2" : null,
        },
      };
      setCard(card);
      opts.onCard(card);
    }
  }
  return {
    card,
    open(since, until) {
      const s = summarize(opts.sources, since, until);
      if (isEmpty(s)) return false;
      setCard({ since, until, morning: false, summary: s, greeted: true });
      return true;
    },
    dismiss: () => setCard(null),
    dispose: () => void unlisten.then((f) => f()),
  };
}
