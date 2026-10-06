// What each integration's tile says: pure (no JSX), so it is tested.

import { integrationsBridge, type IntegrationCard, type ProviderId } from "../../shared/bridge";
import type { Args, Catalog } from "../../shared/i18n";

/** Amounts arrive in the currency's smallest unit (cents; yen have none). */
export function money(catalog: Catalog, minor: number, currency: string): string {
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

export type Line = { main: string; sub?: string; state?: "ok" | "bad" | "neutral"; open?: () => void };

/** The GitHub card (crates/astra-core/src/integrations.rs `GithubSummary`). */
export type Ci = "pending" | "success" | "failure" | null;
export interface GithubPr {
  id: string;
  repo: string;
  number: number;
  title: string;
  url: string;
  draft: boolean;
  ci: Ci;
  review: "approved" | "changesRequested" | "required" | null;
  author?: string | null;
}
export interface GithubData {
  login: string;
  prs: GithubPr[];
  reviews: GithubPr[];
  repos: { repo: string; url: string; branch: string; ci: Ci }[];
  activity?: { total: number; weeks: { date: string; count: number; level: number }[][] } | null;
}

export function describe(catalog: Catalog, id: ProviderId, card: IntegrationCard): Line {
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
      const g = card.data as GithubData | null;
      const prs = g?.prs ?? [];
      const reviews = g?.reviews ?? [];
      const failing = prs.find((p) => p.ci === "failure");
      const redMain = (g?.repos ?? []).find((r) => r.ci === "failure");
      const running = prs.filter((p) => p.ci === "pending").length;
      const passing = prs.filter((p) => p.ci === "success").length;
      // What needs the user first: a review, then a red CI (theirs, then a
      // default branch); else how their pull requests are doing.
      if (reviews.length > 0) return { main: t("reviews", { count: reviews.length }), sub: reviews[0].title, state: "neutral" };
      if (failing) return { main: failing.title, sub: t("ciFailed"), state: "bad" };
      if (redMain) return { main: redMain.repo.split("/")[1] ?? redMain.repo, sub: t("mainFailed", { branch: redMain.branch }), state: "bad" };
      if (prs.length > 0)
        return {
          main: t("prs", { count: prs.length }),
          sub: sep(running > 0 && t("ciRunning", { count: running }), passing > 0 && t("ciPassed", { count: passing })) || g?.login,
          state: running > 0 ? "neutral" : passing > 0 ? "ok" : "neutral",
        };
      return {
        main: t("noPrs"),
        sub: sep(g?.activity && t("contributions", { count: g.activity.total }), g?.login),
        state: (g?.repos ?? []).some((r) => r.ci === "success") ? "ok" : "neutral",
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
