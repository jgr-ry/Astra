// Integrations in the panel: one small tile per connected service — balance and
// last payment, last deploy, next booking, last workflow run…

import { createMemo, createSignal, For, onCleanup, Show, type Accessor, type JSX } from "solid-js";
import { integrationsBridge, settingsBridge, type ProviderId } from "../../shared/bridge";
import type { Catalog } from "../../shared/i18n";
import type { IntegrationsStore } from "../../state/integrations";
import type { ViewSpec } from "../Panel";
import { describe, type Ci, type GithubData, type GithubPr } from "./integrationLines";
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
  // A service opened in full (GitHub), or the tiles.
  const [detail, setDetail] = createSignal<ProviderId | null>(null);
  return {
    id: "integrations",
    get size() {
      if (detail() === "github") return { width: WIDTH, height: githubHeight(store.cards().github?.data as GithubData | null) };
      const rows = Math.max(1, Math.ceil(count() / 2));
      return { width: WIDTH, height: Math.min(MAX_HEIGHT, 24 + rows * TILE + (rows - 1) * 8 + 30) };
    },
    render: () => <Integrations catalog={catalog} store={store} detail={detail} setDetail={setDetail} />,
  };
}

/** The GitHub page's height: its sections, up to the panel's maximum (then it scrolls). */
function githubHeight(g: GithubData | null): number {
  const rows = (g?.prs.length ?? 0) + (g?.reviews.length ?? 0) + (g?.repos.length ?? 0);
  const sections = [g?.prs.length, g?.reviews.length, g?.repos.length].filter(Boolean).length;
  const grid = g?.activity ? 132 : 0;
  return Math.min(MAX_HEIGHT, 62 + grid + sections * 28 + rows * 40 + (rows === 0 ? 40 : 0) + 30);
}

function Integrations(props: {
  catalog: Catalog;
  store: IntegrationsStore;
  detail: Accessor<ProviderId | null>;
  setDetail: (id: ProviderId | null) => void;
}): JSX.Element {
  const t = (k: string) => props.catalog.t(`integrations.${k}`);
  // Opening the page again starts on the tiles.
  onCleanup(() => props.setDetail(null));
  // Keyed by provider: a new poll updates a tile in place, it never rebuilds it.
  const ids = createMemo(() => ORDER.filter((id) => props.store.cards()[id]), undefined, {
    equals: (a, b) => a.length === b.length && a.every((x, i) => x === b[i]),
  });
  const [spinning, setSpinning] = createSignal(false);
  return (
    <Show
      when={props.detail() === "github" && props.store.cards().github?.data}
      fallback={<Tiles />}
    >
      {(data) => <GithubPage catalog={props.catalog} data={data() as unknown as GithubData} back={() => props.setDetail(null)} />}
    </Show>
  );

  function Tiles(): JSX.Element {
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
              disabled={!noKey() && !line().open && !(id === "github" && card().data)}
              onClick={() =>
                noKey() ? void settingsBridge.open("integrations") : id === "github" ? props.setDetail("github") : line().open?.()
              }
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
}

const CI_COLOR: Record<string, string> = { pending: "#ffb340", success: "#39d377", failure: "#ff5a68" };

/** GitHub in full: your pull requests, the ones to review, your repositories'
 *  CI and your contribution calendar (as Coucou shows it). */
function GithubPage(props: { catalog: Catalog; data: GithubData; back: () => void }): JSX.Element {
  const t = (k: string, a?: Record<string, string | number>) => props.catalog.t(`integrations.github.${k}`, a);
  const open = (url: string) => url && void integrationsBridge.openUrl(url);
  const ciText = (ci: Ci) => t(`ci.${ci ?? "none"}`);
  const prMeta = (p: GithubPr, mine: boolean) =>
    [
      `${p.repo}#${p.number}`,
      p.draft && t("draft"),
      mine && p.review && t(`review.${p.review}`),
      !mine && p.author && t("by", { name: p.author }),
      mine && p.ci && ciText(p.ci),
    ]
      .filter(Boolean)
      .join(" · ");
  const nothing = () => !props.data.prs.length && !props.data.reviews.length && !props.data.repos.length;
  return (
    <div class="gh">
      <div class="gh-head">
        <button class="gh-back" onClick={() => props.back()}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M14.5 6 8.5 12l6 6" />
          </svg>
          {t("back")}
        </button>
        <span class="gh-login">{props.data.login ? `@${props.data.login}` : ""}</span>
        <button class="gh-link" onClick={() => open(props.data.login ? `https://github.com/${props.data.login}` : "https://github.com")}>
          {t("open")} ↗
        </button>
      </div>
      <div class="gh-body scrolls">
        <Show when={props.data.activity}>
          {(a) => (
            <div class="gh-activity">
              <div class="gh-grid" role="img" aria-label={t("activity", { count: a().total })}>
                <For each={a().weeks}>
                  {(week) => (
                    <div class="gh-week">
                      <For each={week}>{(day) => <i data-level={day.level} title={`${day.date}: ${day.count}`} />}</For>
                    </div>
                  )}
                </For>
              </div>
              <div class="gh-caption">{t("activity", { count: a().total })}</div>
            </div>
          )}
        </Show>
        <Show when={props.data.reviews.length}>
          <div class="gh-title">{t("toReview")}</div>
          <For each={props.data.reviews}>
            {(p) => (
              <button class="gh-row" onClick={() => open(p.url)}>
                <span class="gh-dot" style={{ background: "#7aa7ff" }} />
                <span class="gh-text">
                  <span class="gh-main">{p.title}</span>
                  <span class="gh-sub">{prMeta(p, false)}</span>
                </span>
              </button>
            )}
          </For>
        </Show>
        <Show when={props.data.prs.length}>
          <div class="gh-title">{t("mine")}</div>
          <For each={props.data.prs}>
            {(p) => (
              <button class="gh-row" onClick={() => open(p.url)}>
                <span class="gh-dot" style={{ background: CI_COLOR[p.ci ?? ""] ?? "rgba(255,255,255,0.25)" }} />
                <span class="gh-text">
                  <span class="gh-main">{p.title}</span>
                  <span class="gh-sub">{prMeta(p, true)}</span>
                </span>
              </button>
            )}
          </For>
        </Show>
        <Show when={props.data.repos.length}>
          <div class="gh-title">{t("repos")}</div>
          <For each={props.data.repos}>
            {(r) => (
              <button class="gh-row" onClick={() => open(r.url)}>
                <span class="gh-dot" style={{ background: CI_COLOR[r.ci ?? ""] ?? "rgba(255,255,255,0.25)" }} />
                <span class="gh-text">
                  <span class="gh-main">{r.repo}</span>
                  <span class="gh-sub">{[r.branch, ciText(r.ci)].filter(Boolean).join(" · ")}</span>
                </span>
              </button>
            )}
          </For>
        </Show>
        <Show when={nothing()}>
          <div class="gh-empty">{t("empty")}</div>
        </Show>
      </div>
    </div>
  );
}
