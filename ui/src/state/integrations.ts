// Integration cards fed by Rust (`astra://integrations`). In a plain browser,
// `?integrations` fakes a few so the view can be iterated on.

import { createSignal, type Accessor } from "solid-js";
import { IS_TAURI, integrationsBridge, on, type Happening, type IntegrationsPayload, type ProviderId } from "../shared/bridge";

export interface IntegrationsStore {
  cards: Accessor<IntegrationsPayload["cards"]>;
  /** The last thing that happened, while it is fresh. */
  happening: Accessor<{ provider: ProviderId; what: Happening; at: number } | null>;
  any: Accessor<boolean>;
  dispose(): void;
}

export function createIntegrationsStore(onHappening: (p: ProviderId, what: Happening) => void): IntegrationsStore {
  const [cards, setCards] = createSignal<IntegrationsPayload["cards"]>({});
  const [happening, setHappening] = createSignal<{ provider: ProviderId; what: Happening; at: number } | null>(null);
  let clear = 0;

  const apply = (p: IntegrationsPayload) => {
    setCards(p.cards);
    if (p.happening) {
      const [provider, what] = p.happening;
      setHappening({ provider, what, at: Date.now() });
      window.clearTimeout(clear);
      clear = window.setTimeout(() => setHappening(null), 60_000);
      onHappening(provider, what);
    }
  };

  const unlisten = on<IntegrationsPayload>("astra://integrations", apply);
  void integrationsBridge.snapshot().then((p) => p && apply(p));
  if (!IS_TAURI && new URLSearchParams(location.search).has("integrations")) {
    const now = Date.now();
    apply({
      cards: {
        stripe: { data: { balance: 184250, currency: "eur", payments: [{ id: "ch_1", amount: 4900, currency: "eur", description: "Plan Pro · Ana", createdAtMs: now - 3600_000, status: "succeeded" }] }, error: null, updatedAtMs: now },
        github: { data: demoGithub(now), error: null, updatedAtMs: now },
        vercel: { data: { deployments: [{ id: "d1", project: "astra-web", url: "astra-web.vercel.app", state: "READY", createdAtMs: now - 600_000, branch: "main", commitMessage: "feat: hero" }] }, error: null, updatedAtMs: now },
        calcom: { data: { bookings: [{ id: "1", title: "Demo con Luis", start: new Date(now + 5400_000).toISOString(), status: "accepted", attendee: "Luis" }] }, error: null, updatedAtMs: now },
        n8n: { data: { id: "7", workflow: "Leads → CRM", status: "error", detail: "HTTP Request: timeout" }, error: null, updatedAtMs: now },
        notion: { data: null, error: "unauthorized", updatedAtMs: now },
      },
      happening: null,
    });
  }

  return {
    cards,
    happening,
    any: () => Object.keys(cards()).length > 0,
    dispose: () => void unlisten.then((f) => f()),
  };
}

/** A made-up GitHub card for the browser preview. */
function demoGithub(now: number): Record<string, unknown> {
  const weeks = Array.from({ length: 26 }, (_, w) =>
    Array.from({ length: 7 }, (_, d) => {
      const level = (w * 7 + d) % 9 < 4 ? 0 : ((w + d) % 4) + 1;
      return { date: new Date(now - ((25 - w) * 7 + (6 - d)) * 86_400_000).toISOString().slice(0, 10), count: level * 2, level };
    }),
  );
  const pr = (n: number, title: string, ci: string | null, review: string | null, draft = false) => ({
    id: `jgr-ry/Astra#${n}`, repo: "jgr-ry/Astra", number: n, title, url: `https://github.com/jgr-ry/Astra/pull/${n}`, draft, ci, review,
  });
  return {
    login: "jgr-ry",
    prs: [pr(31, "Gota que cae y zona de clic", "pending", "required"), pr(29, "Chat: modelos gratis", "success", "approved", true)],
    reviews: [{ ...pr(12, "Relay: Windows Terminal", null, "required"), repo: "ana/relay", id: "ana/relay#12", author: "ana" }],
    repos: [
      { repo: "jgr-ry/Astra", url: "https://github.com/jgr-ry/Astra", branch: "main", ci: "success" },
      { repo: "jgr-ry/site", url: "https://github.com/jgr-ry/site", branch: "main", ci: "failure" },
    ],
    activity: { total: 412, weeks },
  };
}

