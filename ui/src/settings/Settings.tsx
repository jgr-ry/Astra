// ASTRA Settings: a sidebar of categories (with search) and the chosen page.

import { createMemo, createSignal, For, Match, onCleanup, Show, Switch, type JSX } from "solid-js";
import { on } from "../shared/bridge";
import { AutomationsPage } from "./automations";
import { UpdatesPage } from "./updates";
import { MOVED, PAGES, SECTION_OF, type PageId } from "./meta";
import { onGoToPage } from "./nav";
import { pageMatches } from "./search";
import type { SettingsStore } from "./store";
import {
  AboutPage,
  AccessibilityPage,
  AiPage,
  IntegrationsPage,
  ShortcutsPage,
  AppearancePage,
  ClaudeCodePage,
  DeveloperPage,
  DropPage,
  FeaturesPage,
  GeneralPage,
  NotificationsPage,
  PrivacyPage,
  SystemPage,
  BackupsPage,
  TodayPage,
  PhonePage,
  PanelPage,
  SoundsPage,
  DictationPage,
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
  appearance: { color: "#bf5af2", icon: "M12 3a9 9 0 1 0 0 18V3Z M12 3a9 9 0 0 1 0 18" },
  drop: { color: "#3a3a3c", icon: "M4 5.5h16v13H4ZM8.5 5.5h7v1.8a1.7 1.7 0 0 1-1.7 1.7h-3.6a1.7 1.7 0 0 1-1.7-1.7Z" },
  panel: { color: "#48484a", icon: "M5 5.5h14v13H5ZM5 9.5h14M8.5 13h7M8.5 15.5h4" },
  sounds: { color: "#ff375f", icon: "M5 9.5h3l4-3.5v12l-4-3.5H5ZM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11" },
  dictation: { color: "#ff6482", icon: "M12 3.5a2.5 2.5 0 0 1 2.5 2.5v5.5a2.5 2.5 0 0 1-5 0V6A2.5 2.5 0 0 1 12 3.5ZM6.5 11a5.5 5.5 0 0 0 11 0M12 16.5v4M9 20.5h6" },
  notifications: { color: "#ff453a", icon: "M12 4a5 5 0 0 0-5 5v3.5L5.5 15h13L17 12.5V9a5 5 0 0 0-5-5Zm-2 13a2 2 0 0 0 4 0" },
  today: { color: "#0a84ff", icon: "M5 6.5h14v13H5ZM5 10.5h14M9 4v4M15 4v4M8.5 14h2M13.5 14h2M8.5 17h2" },
  claude: { color: "#ff9f0a", icon: "M5 7l4 5-4 5M11 17h8" },
  integrations: { color: "#30b0c7", icon: "M9.5 14.5l5-5M8 11l-2 2a3.2 3.2 0 0 0 4.5 4.5l2-2M16 13l2-2a3.2 3.2 0 0 0-4.5-4.5l-2 2" },
  phone: { color: "#34c759", icon: "M8 3.5h8a1.5 1.5 0 0 1 1.5 1.5v14a1.5 1.5 0 0 1-1.5 1.5H8A1.5 1.5 0 0 1 6.5 19V5A1.5 1.5 0 0 1 8 3.5ZM10.5 17.5h3" },
  ai: { color: "#5e5ce6", icon: "M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8ZM18.5 15l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8Z" },
  automations: { color: "#e0a000", icon: "M13 3 5 13.5h6L10 21l8-10.5h-6Z" },
  shortcuts: { color: "#ac8e68", icon: "M4 7h16v10H4ZM7 10h1M10 10h1M13 10h1M16 10h1M8 14h8" },
  accessibility: { color: "#0a84ff", icon: "M12 3.5a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2ZM5 8.5l5 1v4l-2 6M19 8.5l-5 1v4l2 6M10 9.5h4" },
  system: { color: "#30d158", icon: "M5 8h11.5a1.5 1.5 0 0 1 1.5 1.5v5a1.5 1.5 0 0 1-1.5 1.5H5a1.5 1.5 0 0 1-1.5-1.5v-5A1.5 1.5 0 0 1 5 8ZM20.5 10.5v3M6.5 11v2M9.5 11v2" },
  privacy: { color: "#32ade6", icon: "M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6Z" },
  backups: { color: "#af52de", icon: "M12 4a8 8 0 1 0 8 8M20 4v5h-5M12 8v4l3 2" },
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

const KNOWN = new Set([...CATEGORIES.map((c) => c.id), ABOUT.id]);

/** An old or unknown page name (a link from an older ASTRA, a typo): its new home, or General. */
export function pagePick(page: string | null): string {
  if (!page) return "general";
  if (KNOWN.has(page)) return page;
  return MOVED[page] ?? "general";
}

export function Settings(props: { store: SettingsStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.store.catalog().t(`settings.${k}`, a);
  const pick = pagePick;
  const [current, setCurrentRaw] = createSignal(pick(new URLSearchParams(location.search).get("page")));
  const setCurrent = (page: string) => {
    props.store.clearError();
    setCurrentRaw(pick(page));
  };
  const [query, setQuery] = createSignal("");
  // The panel can ask for a page ("add your API key" → AI); so can a page.
  void on<string>("astra://settings-page", (page) => setCurrent(page));
  onCleanup(onGoToPage(setCurrent));

  // Each page's title plus words people search for, in the current language.
  const visible = createMemo(() => {
    const q = query().trim();
    // Battery saving is for laptops: a desktop PC has no Battery page.
    const snap = props.store.snap();
    const here = CATEGORIES.filter((c) => c.id !== "system" || !snap || snap.device.kind === "portable");
    if (!q) return here;
    // About is searched too ("licencia", "versión"); it also stays at the bottom.
    return [...here, ABOUT].filter((c) => pageMatches(`${t(`${c.id}.title`)} ${t(`${c.id}.keywords`)}`, q));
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
              else if (e.key === "Escape" && query()) {
                // WebView2 draws no clear button on a search field: Escape empties it.
                e.preventDefault();
                setQuery("");
              }
            }}
          />
        </div>
        <div class="cats">
          <For each={visible()}>
            {(c, i) => {
              // A section's title above its first page (not in search results).
              const section = () => {
                const here = SECTION_OF[c.id as PageId];
                const before = i() > 0 ? SECTION_OF[visible()[i() - 1].id as PageId] : null;
                return !query().trim() && here && here !== before ? here : null;
              };
              return (
                <>
                  <Show when={section()}>{(sec) => <div class="cats-section">{t(`section.${sec()}`)}</div>}</Show>
                  {item(c)}
                </>
              );
            }}
          </For>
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
                .list(
                  // Rust names the files ("general.json"): the page's title, or the file.
                  props.store.snap()!.readOnly.map((d) => {
                    const page = d.replace(/\.json$/, "");
                    return props.store.catalog().has(`settings.${page}.title`) ? t(`${page}.title`) : d;
                  }),
                ),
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
          <Switch fallback={<GeneralPage store={props.store} />}>
            <Match when={current() === "general"}>
              <GeneralPage store={props.store} />
            </Match>
            <Match when={current() === "features"}>
              <FeaturesPage store={props.store} />
            </Match>
            <Match when={current() === "appearance"}>
              <AppearancePage store={props.store} />
            </Match>
            <Match when={current() === "drop"}>
              <DropPage store={props.store} />
            </Match>
            <Match when={current() === "panel"}>
              <PanelPage store={props.store} />
            </Match>
            <Match when={current() === "notifications"}>
              <NotificationsPage store={props.store} />
            </Match>
            <Match when={current() === "sounds"}>
              <SoundsPage store={props.store} />
            </Match>
            <Match when={current() === "dictation"}>
              <DictationPage store={props.store} />
            </Match>
            <Match when={current() === "today"}>
              <TodayPage store={props.store} />
            </Match>
            <Match when={current() === "claude"}>
              <ClaudeCodePage store={props.store} />
            </Match>
            <Match when={current() === "shortcuts"}>
              <ShortcutsPage store={props.store} />
            </Match>
            <Match when={current() === "accessibility"}>
              <AccessibilityPage store={props.store} />
            </Match>
            <Match when={current() === "integrations"}>
              <IntegrationsPage store={props.store} />
            </Match>
            <Match when={current() === "phone"}>
              <PhonePage store={props.store} />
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
