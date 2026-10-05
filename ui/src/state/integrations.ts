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
        github: { data: { login: "jgr-ry", repos: 12, stars: 87 }, error: null, updatedAtMs: now },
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
