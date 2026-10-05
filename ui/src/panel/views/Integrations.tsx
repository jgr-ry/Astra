// Integrations in the panel: one small tile per connected service — balance and
// last payment, last deploy, next booking, last workflow run…

import { createMemo, For, Show, type JSX } from "solid-js";
import { integrationsBridge, type IntegrationCard, type ProviderId } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { IntegrationsStore } from "../../state/integrations";
import type { ViewSpec } from "../Panel";
import "./integrations.css";

const ORDER: ProviderId[] = ["stripe", "vercel", "github", "calcom", "n8n", "resend", "notion"];
const WIDTH = 480;
const TILE = 84;

const LOOK: Record<ProviderId, { color: string; icon: string }> = {
  stripe: { color: "#7a73ff", icon: "M3.5 7.5h17v10h-17ZM3.5 10.5h17M7 15h3" },
  vercel: { color: "#d4d4d8", icon: "M12 3.5c2.6 1.6 4 4.4 4 7.6v3l2 2.4H6l2-2.4v-3c0-3.2 1.4-6 4-7.6ZM10 19h4" },
  github: { color: "#a1a1aa", icon: "M7 4.5v9M7 13.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5ZM17 5.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5ZM17 10.5c0 3-4 3-8.5 4" },
  calcom: { color: "#a1a1aa", icon: "M4.5 6.5h15v13h-15ZM4.5 10.5h15M8.5 4v4M15.5 4v4" },
  n8n: { color: "#ff6d8a", icon: "M5 12h4M15 12h4M9 12a3 3 0 1 0 6 0 3 3 0 0 0-6 0ZM3 12a2 2 0 1 0 4 0 2 2 0 0 0-4 0ZM17 12a2 2 0 1 0 4 0 2 2 0 0 0-4 0Z" },
  resend: { color: "#e4e4e7", icon: "M4 6.5h16v11H4ZM4 7l8 6 8-6" },
  notion: { color: "#e4e4e7", icon: "M6 4h9l3 3v13H6ZM9 10h6M9 13.5h6M9 17h4" },
};

const NAMES: Record<ProviderId, string> = {
  stripe: "Stripe",
  vercel: "Vercel",
  github: "GitHub",
  calcom: "Cal.com",
  n8n: "n8n",
  resend: "Resend",
  notion: "Notion",
};

export function integrationsView(catalog: Catalog, store: IntegrationsStore): ViewSpec {
  const count = createMemo(() => Object.keys(store.cards()).length);
  return {
    id: "integrations",
    get size() {
      const rows = Math.max(1, Math.ceil(count() / 2));
      return { width: WIDTH, height: 24 + rows * TILE + (rows - 1) * 8 + 30 };
    },
    render: () => <Integrations catalog={catalog} store={store} />,
  };
}

function money(catalog: Catalog, cents: number, currency: string): string {
  try {
    return new Intl.NumberFormat(catalog.tag, { style: "currency", currency: currency.toUpperCase() }).format(cents / 100);
  } catch {
    return `${(cents / 100).toFixed(2)} ${currency.toUpperCase()}`;
  }
}

function ago(catalog: Catalog, ms: number): string {
  const rtf = new Intl.RelativeTimeFormat(catalog.tag, { numeric: "auto", style: "short" });
  const s = Math.round((ms - Date.now()) / 1000);
  const abs = Math.abs(s);
  if (abs < 60) return rtf.format(Math.round(s), "second");
  if (abs < 3600) return rtf.format(Math.round(s / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(s / 3600), "hour");
  return rtf.format(Math.round(s / 86400), "day");
}

type Line = { main: string; sub?: string; state?: "ok" | "bad" | "neutral"; url?: string };

function describe(catalog: Catalog, id: ProviderId, card: IntegrationCard): Line {
  const t = (k: string, a?: Record<string, string>) => catalog.t(`integrations.${k}`, a);
  const d = (card.data ?? {}) as Record<string, any>;
  switch (id) {
    case "stripe": {
      const last = d.payments?.[0];
      return {
        main: money(catalog, d.balance ?? 0, d.currency ?? "eur"),
        sub: last ? `${last.description ?? t("payment")} · ${money(catalog, last.amount, last.currency)}` : t("noPayments"),
        state: last && last.status !== "succeeded" ? "bad" : "neutral",
        url: "https://dashboard.stripe.com/payments",
      };
    }
    case "vercel": {
      const last = d.deployments?.[0];
      if (!last) return { main: t("noDeploys"), url: "https://vercel.com/dashboard" };
      return {
        main: last.project,
        sub: `${last.state === "READY" ? t("deployed") : last.state === "ERROR" ? t("deployFailed") : t("deployCanceled")}${last.branch ? ` · ${last.branch}` : ""} · ${ago(catalog, last.createdAtMs)}`,
        state: last.state === "READY" ? "ok" : last.state === "ERROR" ? "bad" : "neutral",
        url: last.url ? `https://${last.url}` : "https://vercel.com/dashboard",
      };
    }
    case "github":
      return {
        main: t("repos", { n: String(d.repos ?? 0) }),
        sub: `★ ${d.stars ?? 0}${d.login ? ` · ${d.login}` : ""}`,
        url: d.login ? `https://github.com/${d.login}` : "https://github.com",
      };
    case "calcom": {
      const next = d.bookings?.[0];
      if (!next) return { main: t("noBookings"), url: "https://app.cal.com/bookings/upcoming" };
      const when = new Intl.DateTimeFormat(catalog.tag, { weekday: "short", hour: "2-digit", minute: "2-digit" }).format(new Date(next.start));
      return { main: next.title || t("meeting"), sub: `${when}${next.attendee ? ` · ${next.attendee}` : ""}`, url: "https://app.cal.com/bookings/upcoming" };
    }
    case "n8n":
      if (!d.workflow) return { main: t("noRuns") };
      return {
        main: d.workflow,
        sub: d.detail ?? (d.status === "success" ? t("runOk") : t("runFailed")),
        state: d.status === "success" ? "ok" : "bad",
      };
    case "resend": {
      const last = d.emails?.[0];
      if (!last) return { main: t("noEmails"), url: "https://resend.com/emails" };
      return { main: last.subject || t("email"), sub: `${last.to?.[0] ?? ""}${last.lastEvent ? ` · ${last.lastEvent}` : ""}`, url: "https://resend.com/emails" };
    }
    case "notion": {
      const page = d.pages?.[0];
      if (!page) return { main: t("noPages"), url: "https://www.notion.so" };
      return { main: `${page.emoji ? `${page.emoji} ` : ""}${page.title || t("untitled")}`, sub: ago(catalog, Date.parse(page.lastEditedAt)), url: page.url };
    }
  }
}

function Integrations(props: { catalog: Catalog; store: IntegrationsStore }): JSX.Element {
  const t = (k: string) => props.catalog.t(`integrations.${k}`);
  const tiles = createMemo(() => ORDER.filter((id) => props.store.cards()[id]).map((id) => ({ id, card: props.store.cards()[id]! })));
  return (
    <div class="ints">
      <For each={tiles()}>
        {(tile) => {
          const line = () => describe(props.catalog, tile.id, tile.card);
          const fresh = () => props.store.happening()?.provider === tile.id;
          return (
            <button
              class="int"
              data-state={tile.card.error ? "bad" : line().state ?? "neutral"}
              data-fresh={fresh() ? "" : undefined}
              disabled={!line().url}
              onClick={() => {
                const url = line().url;
                if (url) void integrationsBridge.openUrl(url);
              }}
            >
              <div class="int-head">
                <span class="int-icon" style={{ color: LOOK[tile.id].color }}>
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path d={LOOK[tile.id].icon} />
                  </svg>
                </span>
                <span class="int-name">{NAMES[tile.id]}</span>
                <span class="int-dot" />
              </div>
              <Show when={!tile.card.error} fallback={<div class="int-error">{t(`error.${tile.card.error}`)}</div>}>
                <div class="int-main">{line().main}</div>
                <div class="int-sub">{line().sub ?? ""}</div>
              </Show>
            </button>
          );
        }}
      </For>
    </div>
  );
}
