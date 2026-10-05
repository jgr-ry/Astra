// Integrations in the panel: one small tile per connected service — balance and
// last payment, last deploy, next booking, last workflow run…

import { createMemo, createSignal, For, Show, type JSX } from "solid-js";
import { integrationsBridge, settingsBridge, type IntegrationCard, type ProviderId } from "../../shared/bridge";
import type { Args, Catalog } from "../../shared/i18n";
import type { IntegrationsStore } from "../../state/integrations";
import type { ViewSpec } from "../Panel";
import "./integrations.css";

const ORDER: ProviderId[] = ["stripe", "vercel", "github", "calcom", "n8n", "resend", "notion"];
const WIDTH = 480;
const TILE = 84;
/** Within the surface window, with room for the page dots. */
const MAX_HEIGHT = 440;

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
      return { width: WIDTH, height: Math.min(MAX_HEIGHT, 24 + rows * TILE + (rows - 1) * 8 + 30) };
    },
    render: () => <Integrations catalog={catalog} store={store} />,
  };
}

/** Amounts arrive in the currency's smallest unit (cents; yen have none). */
function money(catalog: Catalog, minor: number, currency: string): string {
  try {
    const code = currency.toUpperCase();
    const digits = new Intl.NumberFormat(catalog.tag, { style: "currency", currency: code }).resolvedOptions().maximumFractionDigits ?? 2;
    return catalog.number(minor / 10 ** digits, { style: "currency", currency: code });
  } catch {
    return `${catalog.number(minor / 100)} ${currency.toUpperCase()}`;
  }
}

/** A booking's time: the weekday and time this week, the date beyond. */
function when(catalog: Catalog, iso: string): string {
  const d = new Date(iso);
  const soon = d.getTime() - Date.now() < 6 * 86_400_000;
  return soon
    ? catalog.date(d, { weekday: "short", hour: "numeric", minute: "2-digit" })
    : catalog.date(d, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" });
}

type Line = { main: string; sub?: string; state?: "ok" | "bad" | "neutral"; open?: () => void };

function describe(catalog: Catalog, id: ProviderId, card: IntegrationCard): Line {
  const t = (k: string, a?: Args) => catalog.t(`integrations.${k}`, a);
  const d = (card.data ?? {}) as Record<string, any>;
  const url = (u: string) => () => void integrationsBridge.openUrl(u);
  const sep = (...parts: (string | undefined | null | false)[]) => parts.filter(Boolean).join(" · ");
  switch (id) {
    case "stripe": {
      const last = d.payments?.[0];
      return {
        main: money(catalog, d.balance ?? 0, d.currency ?? "eur"),
        sub: last ? sep(last.description || t("payment"), money(catalog, last.amount, last.currency)) : t("noPayments"),
        state: last && last.status !== "succeeded" ? "bad" : "neutral",
        open: url("https://dashboard.stripe.com/payments"),
      };
    }
    case "vercel": {
      const last = d.deployments?.[0];
      if (!last) return { main: t("noDeploys"), open: url("https://vercel.com/dashboard") };
      const state = last.state === "READY" ? t("deployed") : last.state === "ERROR" ? t("deployFailed") : t("deployCanceled");
      return {
        main: last.project,
        sub: sep(state, last.branch, catalog.ago(last.createdAtMs, Date.now(), "short")),
        state: last.state === "READY" ? "ok" : last.state === "ERROR" ? "bad" : "neutral",
        open: url(last.url ? `https://${last.url}` : "https://vercel.com/dashboard"),
      };
    }
    case "github": {
      const prs: { title: string; url: string; ci: "pending" | "success" | "failure" | null }[] = d.prs ?? [];
      const reviews: { title: string; url: string }[] = d.reviews ?? [];
      const failing = prs.find((p) => p.ci === "failure");
      const running = prs.filter((p) => p.ci === "pending").length;
      const passing = prs.filter((p) => p.ci === "success").length;
      // What needs the user first: a review, then a red CI; else how CI is going.
      if (reviews.length > 0)
        return {
          main: t("reviews", { count: reviews.length }),
          sub: reviews[0].title,
          state: "neutral",
          open: url("https://github.com/pulls/review-requested"),
        };
      if (prs.length > 0)
        return {
          main: failing ? failing.title : t("prs", { count: prs.length }),
          sub: failing
            ? t("ciFailed")
            : sep(running > 0 && t("ciRunning", { count: running }), passing > 0 && t("ciPassed", { count: passing })) || d.login,
          state: failing ? "bad" : running > 0 ? "neutral" : passing > 0 ? "ok" : "neutral",
          open: url(failing?.url || "https://github.com/pulls"),
        };
      return {
        main: t("repos", { count: Number(d.repos ?? 0) }),
        sub: sep(t("stars", { count: Number(d.stars ?? 0) }), d.login),
        open: url(d.login ? `https://github.com/${d.login}` : "https://github.com"),
      };
    }
    case "calcom": {
      // The next one, whatever order the service sent them in.
      const next = [...(d.bookings ?? [])]
        .filter((b: any) => Date.parse(b.start) >= Date.now() - 3600_000)
        .sort((a: any, b: any) => Date.parse(a.start) - Date.parse(b.start))[0];
      if (!next) return { main: t("noBookings"), open: url("https://app.cal.com/bookings/upcoming") };
      return { main: next.title || t("meeting"), sub: sep(when(catalog, next.start), next.attendee), open: url("https://app.cal.com/bookings/upcoming") };
    }
    case "n8n":
      if (!d.workflow) return { main: t("noRuns"), open: () => void integrationsBridge.openN8n() };
      return {
        main: d.workflow,
        sub: d.detail ?? (d.status === "success" ? t("runOk") : t("runFailed")),
        state: d.status === "success" ? "ok" : "bad",
        open: () => void integrationsBridge.openN8n(),
      };
    case "resend": {
      const last = d.emails?.[0];
      if (!last) return { main: t("noEmails"), open: url("https://resend.com/emails") };
      const key = `emailEvent.${last.lastEvent}`;
      const event = last.lastEvent ? (catalog.has(`integrations.${key}`) ? t(key) : last.lastEvent) : null;
      return { main: last.subject || t("email"), sub: sep(last.to?.[0], event), open: url("https://resend.com/emails") };
    }
    case "notion": {
      const page = d.pages?.[0];
      if (!page) return { main: t("noPages"), open: url("https://www.notion.so") };
      return {
        main: `${page.emoji ? `${page.emoji} ` : ""}${page.title || t("untitled")}`,
        sub: catalog.ago(Date.parse(page.lastEditedAt), Date.now(), "short"),
        open: page.url ? url(page.url) : undefined,
      };
    }
  }
}

function Integrations(props: { catalog: Catalog; store: IntegrationsStore }): JSX.Element {
  const t = (k: string) => props.catalog.t(`integrations.${k}`);
  // Keyed by provider: a new poll updates a tile in place, it never rebuilds it.
  const ids = createMemo(() => ORDER.filter((id) => props.store.cards()[id]), undefined, {
    equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]),
  });
  const [spinning, setSpinning] = createSignal(false);
  return (
    <div class="ints">
      <button
        class="int-refresh icon-button"
        data-spin={spinning() ? "" : undefined}
        aria-label={t("refresh")}
        title={t("refresh")}
        onClick={() => {
          setSpinning(true);
          window.setTimeout(() => setSpinning(false), 900);
          void integrationsBridge.refresh();
        }}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M19 12a7 7 0 1 1-2.05-4.95M19 4.5V8h-3.5" />
        </svg>
      </button>
      <For each={ids()}>
        {(id) => {
          const card = () => props.store.cards()[id]!;
          const line = () => describe(props.catalog, id, card());
          const fresh = () => props.store.happening()?.provider === id;
          const noKey = () => card().error === "no-key";
          return (
            <button
              class="int"
              data-state={card().error ? "bad" : (line().state ?? "neutral")}
              data-fresh={fresh() ? "" : undefined}
              disabled={!noKey() && !line().open}
              onClick={() => (noKey() ? void settingsBridge.open("integrations") : line().open?.())}
            >
              <div class="int-head">
                <span class="int-icon" style={{ color: LOOK[id].color }}>
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path d={LOOK[id].icon} />
                  </svg>
                </span>
                <span class="int-name">{NAMES[id]}</span>
                <span class="int-dot" />
              </div>
              <Show when={!card().error} fallback={<div class="int-error">{t(`error.${card().error}`)}</div>}>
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
