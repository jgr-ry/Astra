// ASTRA Settings: a sidebar of categories (with search) and the chosen page.

import { createMemo, createSignal, For, Match, Show, Switch, type JSX } from "solid-js";
import { on } from "../shared/bridge";
import { AutomationsPage } from "./automations";
import { UpdatesPage } from "./updates";
import { PAGES, type PageId } from "./meta";
import type { SettingsStore } from "./store";
import {
  AboutPage,
  AiPage,
  ClipboardPage,
  IntegrationsPage,
  ShortcutsPage,
  AppearancePage,
  ClaudeCodePage,
  DeveloperPage,
  DropPage,
  FeaturesPage,
  GeneralPage,
  MediaPage,
  MotionPage,
  NotificationsPage,
  PrivacyPage,
  SystemPage,
  BackupsPage,
  can,
  soonPage,
} from "./pages";

interface Category {
  id: string;
  color: string;
  /** SVG path(s) in a 24×24 box, drawn white on the colour. */
  icon: string;
}

const STYLE: Record<PageId, { color: string; icon: string }> = {
  general: { color: "#8e8e93", icon: "M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7ZM11 3h2l.5 2.6 1.9.8 2.2-1.5 1.4 1.4-1.5 2.2.8 1.9L21 11v2l-2.6.5-.8 1.9 1.5 2.2-1.4 1.4-2.2-1.5-1.9.8L13 21h-2l-.5-2.6-1.9-.8-2.2 1.5-1.4-1.4 1.5-2.2-.8-1.9L3 13v-2l2.6-.5.8-1.9-1.5-2.2 1.4-1.4 2.2 1.5 1.9-.8Z" },
  features: { color: "#3634a3", icon: "M8 4.5h8a3.5 3.5 0 0 1 0 7H8a3.5 3.5 0 0 1 0-7ZM16 8h.01M8 12.5h8a3.5 3.5 0 0 1 0 7H8a3.5 3.5 0 0 1 0-7ZM8 16h.01" },
  appearance: { color: "#0a84ff", icon: "M12 3a9 9 0 1 0 0 18V3Z M12 3a9 9 0 0 1 0 18" },
  motion: { color: "#bf5af2", icon: "M4 15c3 0 3-6 6-6s3 6 6 6 3-6 4-6" },
  drop: { color: "#1c1c1e", icon: "M12 3.5c3.2 4.2 5.5 7.4 5.5 10.2a5.5 5.5 0 0 1-11 0c0-2.8 2.3-6 5.5-10.2Z" },
  notifications: { color: "#ff453a", icon: "M12 4a5 5 0 0 0-5 5v3.5L5.5 15h13L17 12.5V9a5 5 0 0 0-5-5Zm-2 13a2 2 0 0 0 4 0" },
  media: { color: "#ff375f", icon: "M15 4v10.5a2.5 2.5 0 1 1-1.6-2.33V7.2L9.6 8v7.5A2.5 2.5 0 1 1 8 13.17V6.4Z" },
  claude: { color: "#ff9f0a", icon: "M5 7l4 5-4 5M11 17h8" },
  integrations: { color: "#30b0c7", icon: "M9.5 14.5l5-5M8 11l-2 2a3.2 3.2 0 0 0 4.5 4.5l2-2M16 13l2-2a3.2 3.2 0 0 0-4.5-4.5l-2 2" },
  ai: { color: "#5e5ce6", icon: "M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8ZM18.5 15l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8Z" },
  automations: { color: "#30d158", icon: "M13 3 5 13.5h6L10 21l8-10.5h-6Z" },
  plugins: { color: "#64d2ff", icon: "M9 4h4v3a1.5 1.5 0 0 0 3 0V4h3v6h-3a1.5 1.5 0 0 0 0 3h3v7H5v-7h3a1.5 1.5 0 0 0 0-3H5V4Z" },
  shortcuts: { color: "#8e8e93", icon: "M4 7h16v10H4ZM7 10h1M10 10h1M13 10h1M16 10h1M8 14h8" },
  clipboard: { color: "#ac8e68", icon: "M9 4h6v2H9ZM7 5H6v15h12V5h-1M9 11h6M9 15h4" },
  system: { color: "#0a84ff", icon: "M4 17l4-5 3 3 5-7 4 5M4 20h16" },
  privacy: { color: "#32ade6", icon: "M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6Z" },
  backups: { color: "#34c759", icon: "M12 4a8 8 0 1 0 8 8M20 4v5h-5M12 8v4l3 2" },
  updates: { color: "#007aff", icon: "M12 4v10.5M7.5 10l4.5 4.5 4.5-4.5M5 19.5h14" },
  developer: { color: "#636366", icon: "M9 8l-4 4 4 4M15 8l4 4-4 4" },
};

const CATEGORIES: Category[] = PAGES.map((id) => ({ id, ...STYLE[id] }));

const ABOUT: Category = { id: "about", color: "#8e8e93", icon: "M12 10.5v6M12 7.2v.3M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18Z" };

function Icon(props: { c: Category }): JSX.Element {
  return (
    <span class="cat-icon" style={{ background: props.c.color }}>
      <svg viewBox="0 0 24 24" aria-hidden="true">
        <path d={props.c.icon} />
      </svg>
    </span>
  );
}

/** Lower case, no accents: "Música" and "musica" match. */
export function fold(text: string): string {
  return text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLowerCase();
}

const KNOWN = new Set([...CATEGORIES.map((c) => c.id), ABOUT.id]);

export function Settings(props: { store: SettingsStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.store.catalog().t(`settings.${k}`, a);
  // An unknown page (an old link, a typo) opens General rather than a blank one.
  const pick = (page: string | null) => (page && KNOWN.has(page) ? page : "general");
  const [current, setCurrentRaw] = createSignal(pick(new URLSearchParams(location.search).get("page")));
  const setCurrent = (page: string) => {
    props.store.clearError();
    setCurrentRaw(pick(page));
  };
  const [query, setQuery] = createSignal("");
  // The panel can ask for a page ("add your API key" → AI).
  void on<string>("astra://settings-page", (page) => setCurrent(page));

  // Each page's title plus words people search for, in the current language.
  const visible = createMemo(() => {
    const q = fold(query().trim());
    // Windows notifications are a Windows thing: elsewhere the page is not there.
    const snap = props.store.snap();
    const here = CATEGORIES.filter((c) => c.id !== "notifications" || !snap || can(snap, "notifications"));
    if (!q) return here;
    return here.filter((c) => fold(`${t(`${c.id}.title`)} ${t(`${c.id}.keywords`)}`).includes(q));
  });

  const item = (c: Category) => (
    <button class="cat" data-on={current() === c.id ? "" : undefined} aria-current={current() === c.id ? "page" : undefined} onClick={() => setCurrent(c.id)}>
      <Icon c={c} />
      <span>{t(`${c.id}.title`)}</span>
    </button>
  );

  return (
    <div class="settings">
      <nav class="sidebar">
        <div class="search">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M10.5 4a6.5 6.5 0 1 0 4 11.6l4 4 1.4-1.4-4-4A6.5 6.5 0 0 0 10.5 4Zm0 2a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9Z" />
          </svg>
          <input
            type="search"
            placeholder={t("search")}
            aria-label={t("search")}
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && visible()[0]) setCurrent(visible()[0].id);
            }}
          />
        </div>
        <div class="cats">
          <For each={visible()}>{item}</For>
          <Show when={visible().length === 0}>
            <div class="cats-empty">{t("noResults")}</div>
          </Show>
        </div>
        <div class="cats cats-bottom">{item(ABOUT)}</div>
      </nav>

      <main class="content">
        <Show when={(props.store.snap()?.readOnly.length ?? 0) > 0}>
          <div class="banner" data-kind="info" role="status">
            {t("readOnly", {
              list: props.store
                .catalog()
                .list(props.store.snap()!.readOnly.map((d) => t(`${d}.title`))),
            })}
          </div>
        </Show>
        <Show when={props.store.error()}>
          <div class="banner banner-action" data-kind="error" role="alert">
            <span>{props.store.error()}</span>
            <button class="banner-close" aria-label={t("close")} onClick={() => props.store.clearError()}>
              ×
            </button>
          </div>
        </Show>
        <Show when={props.store.snap()}>
          <Switch fallback={soonPage(props, current())}>
            <Match when={current() === "general"}>
              <GeneralPage store={props.store} />
            </Match>
            <Match when={current() === "features"}>
              <FeaturesPage store={props.store} />
            </Match>
            <Match when={current() === "appearance"}>
              <AppearancePage store={props.store} />
            </Match>
            <Match when={current() === "motion"}>
              <MotionPage store={props.store} />
            </Match>
            <Match when={current() === "drop"}>
              <DropPage store={props.store} />
            </Match>
            <Match when={current() === "notifications"}>
              <NotificationsPage store={props.store} />
            </Match>
            <Match when={current() === "media"}>
              <MediaPage store={props.store} />
            </Match>
            <Match when={current() === "claude"}>
              <ClaudeCodePage store={props.store} />
            </Match>
            <Match when={current() === "shortcuts"}>
              <ShortcutsPage store={props.store} />
            </Match>
            <Match when={current() === "clipboard"}>
              <ClipboardPage store={props.store} />
            </Match>
            <Match when={current() === "integrations"}>
              <IntegrationsPage store={props.store} />
            </Match>
            <Match when={current() === "ai"}>
              <AiPage store={props.store} />
            </Match>
            <Match when={current() === "automations"}>
              <AutomationsPage store={props.store} />
            </Match>
            <Match when={current() === "backups"}>
              <BackupsPage store={props.store} />
            </Match>
            <Match when={current() === "updates"}>
              <UpdatesPage store={props.store} />
            </Match>
            <Match when={current() === "system"}>
              <SystemPage store={props.store} />
            </Match>
            <Match when={current() === "privacy"}>
              <PrivacyPage store={props.store} />
            </Match>
            <Match when={current() === "developer"}>
              <DeveloperPage store={props.store} />
            </Match>
            <Match when={current() === "about"}>
              <AboutPage store={props.store} />
            </Match>
          </Switch>
        </Show>
      </main>
    </div>
  );
}
