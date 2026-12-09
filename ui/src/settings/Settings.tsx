// ASTRA Settings: a sidebar of categories (with a search that finds pages and
// single settings) and the chosen page. Home opens first.

import { ApplePage } from "./apple";
import { SmartHomePage } from "./smartHome";
import { createMemo, createSignal, For, Match, onCleanup, onMount, Show, Switch, type JSX } from "solid-js";
import { on } from "../shared/bridge";
import logoUrl from "../assets/astra-logo.svg";
import { AutomationsPage } from "./automations";
import { UpdatesPage } from "./updates";
import { pagePick, PAGES, SECTION_OF, type PageId } from "./meta";
import { onGoToPage } from "./nav";
import { marks, pageMatches, settingMatches, type SettingEntry } from "./search";
import { ROWS } from "./rows";
import { PAGE_LOOK } from "./icons";
import { ControlWords, PageLookContext, Tile } from "./controls";
import type { SettingsStore } from "./store";
import { HomePage } from "./home";
import { PersonalityPage } from "./personality";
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

export { pagePick };

type Id = PageId | "about";
const ORDER: Id[] = [...PAGES, "about"];

/** Is the user asking for less motion (ASTRA's own setting or the system's)? */
const reducedMotion = () => document.documentElement.hasAttribute("data-reduced") || window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export function Settings(props: { store: SettingsStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.store.catalog().t(`settings.${k}`, a);
  const has = (k: string) => props.store.catalog().has(`settings.${k}`);
  const [current, setCurrentRaw] = createSignal<Id>(pagePick(new URLSearchParams(location.search).get("page")));
  // Which way the page moved in the sidebar: the new one slides in from there.
  const [dir, setDir] = createSignal<"up" | "down">("down");
  let content!: HTMLElement;
  let search!: HTMLInputElement;
  let list!: HTMLDivElement;
  // Where you came from (and how far down it was), for «‹ Atrás»: every
  // move between pages, from the sidebar, a search result or a row that
  // sends you elsewhere. The newest last; twenty at most.
  const [trail, setTrail] = createSignal<{ page: Id; scroll: number }[]>([]);
  const setCurrent = (page: string, back?: { scroll: number }) => {
    props.store.clearError();
    const next = pagePick(page);
    if (next !== current()) {
      if (!back) setTrail((t) => [...t, { page: current(), scroll: content?.scrollTop ?? 0 }].slice(-20));
      setDir(ORDER.indexOf(next) < ORDER.indexOf(current()) ? "up" : "down");
      setCurrentRaw(next);
      // A page opens at its top, not where the last one was scrolled to;
      // going back, where it was left.
      if (content) content.scrollTop = 0;
      if (back) requestAnimationFrame(() => content && (content.scrollTop = back.scroll));
    }
  };
  const goBack = () => {
    const last = trail().at(-1);
    if (!last) return;
    setTrail((t) => t.slice(0, -1));
    setCurrent(last.page, { scroll: last.scroll });
  };
  const backTitle = () => {
    const last = trail().at(-1);
    return last ? t(`${last.page}.title`) : "";
  };
  const [query, setQuery] = createSignal("");
  const [picked, setPicked] = createSignal<string | null>(null);
  // The panel can ask for a page ("add your API key" → AI); so can a page.
  void on<string>("astra://settings-page", (page) => setCurrent(page));
  onCleanup(onGoToPage(setCurrent));

  // Ctrl+F: to the search, as in an app's own settings. Alt+← and the
  // mouse's back button: back to the page you came from.
  onMount(() => {
    const key = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.altKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        search.focus();
        search.select();
      } else if (e.altKey && !e.ctrlKey && e.key === "ArrowLeft" && trail().length) {
        e.preventDefault();
        goBack();
      }
    };
    const mouse = (e: MouseEvent) => {
      if (e.button === 3 && trail().length) {
        e.preventDefault();
        goBack();
      }
    };
    window.addEventListener("keydown", key);
    window.addEventListener("mouseup", mouse);
    onCleanup(() => {
      window.removeEventListener("keydown", key);
      window.removeEventListener("mouseup", mouse);
    });
  });

  // Pages this PC has: every PC has Usage and battery (screen time, play
  // time); its battery saving shows on laptops only.
  const here = createMemo<Id[]>(() => [...PAGES]);

  // Each page's title plus words people search for, in the current language.
  const pages = createMemo<Id[]>(() => {
    const q = query().trim();
    if (!q) return here();
    // About is searched too ("licencia", "versión").
    return [...here(), "about" as const].filter((id) => pageMatches(`${t(`${id}.title`)} ${has(`${id}.keywords`) ? t(`${id}.keywords`) : ""}`, q));
  });

  // Single settings: their label, hint and details.
  const entries = createMemo<SettingEntry[]>(() => {
    const out: SettingEntry[] = [];
    for (const page of [...here(), "about" as const]) {
      for (const key of ROWS[page]) {
        if (!has(key)) continue;
        const extra = [`${key}Hint`, `${key}Info`].filter(has).map((k) => t(k));
        out.push({ page, key, label: t(key), words: extra.join(" ") });
      }
    }
    return out;
  });
  const settings = createMemo(() => (query().trim() ? settingMatches(entries(), query()) : []));

  /** Opens a setting's page and shows it: scrolled to, lit for a moment;
   *  from the keyboard, its control gets the focus. */
  const reveal = (e: SettingEntry, fromKeyboard: boolean) => {
    setPicked(`${e.page}:${e.key}`);
    setCurrent(e.page);
    const find = (tries: number) => {
      // A row's label, a group's title, a fold's title, a button, and a
      // checklist's head («Qué avisos», «Qué cambia cada modo»).
      const targets = [...content.querySelectorAll<HTMLElement>(".row-label, .group-title, .howto-summary span, .button, .live-repos-head > span, .knob-head > .knob-name")];
      const hit = targets.find((el) => el.textContent?.trim() === e.label);
      if (!hit) {
        if (tries > 0) setTimeout(() => find(tries - 1), 80);
        return;
      }
      // Inside a folded list («Acciones», «Cómo crear el atajo»): open it.
      const fold = hit.closest<HTMLDetailsElement>("details");
      if (fold && !fold.open) fold.open = true;
      // In a tab not shown (Settings › iPhone): that tab first, then here.
      const panel = hit.closest<HTMLElement>("[data-tabpanel]");
      if (panel?.hidden) {
        panel.dispatchEvent(new CustomEvent("astra-tab", { bubbles: true }));
        if (tries > 0) setTimeout(() => find(tries - 1), 80);
        return;
      }
      const box = hit.closest<HTMLElement>(".row, .live-repos") ?? hit.closest<HTMLElement>(".group-wrap")?.querySelector<HTMLElement>(".group") ?? hit;
      box.scrollIntoView({ block: "center", behavior: reducedMotion() ? "auto" : "smooth" });
      box.removeAttribute("data-found");
      void box.offsetWidth;
      box.setAttribute("data-found", "");
      setTimeout(() => box.removeAttribute("data-found"), 1900);
      if (fromKeyboard) box.querySelector<HTMLElement>(".row-control button, .row-control select, .row-control input, button, select, input")?.focus({ preventScroll: true });
    };
    requestAnimationFrame(() => find(6));
  };

  // Up and down move between the sidebar's entries; from the search, down
  // goes to the first result.
  const step = (from: Element | null, by: 1 | -1) => {
    const all = [...list.querySelectorAll<HTMLButtonElement>("button.cat"), ...document.querySelectorAll<HTMLButtonElement>(".cats-bottom button.cat")];
    const i = from ? all.indexOf(from as HTMLButtonElement) : -1;
    const next = all[i + by];
    if (next) next.focus();
    else if (by === -1) search.focus();
  };
  const navKeys = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      step(document.activeElement, e.key === "ArrowDown" ? 1 : -1);
    } else if (e.key === "Escape" && query()) {
      e.preventDefault();
      search.focus();
    }
  };

  const Highlighted = (p: { text: string }) => (
    <For each={marks(p.text, query())}>{(m) => (m.hit ? <mark>{m.text}</mark> : <>{m.text}</>)}</For>
  );

  const item = (id: Id) => (
    <button class="cat" data-on={current() === id ? "" : undefined} aria-current={current() === id ? "page" : undefined} onClick={() => setCurrent(id)}>
      <Tile look={PAGE_LOOK[id]} />
      <span class="cat-name">
        <Show when={query().trim()} fallback={t(`${id}.title`)}>
          <Highlighted text={t(`${id}.title`)} />
        </Show>
      </span>
    </button>
  );

  // Home: the sidebar's first entry, with ASTRA's mark, as an account card.
  const home = () => (
    <button class="cat cat-home" data-on={current() === "home" ? "" : undefined} aria-current={current() === "home" ? "page" : undefined} onClick={() => setCurrent("home")}>
      <img class="cat-home-mark" src={logoUrl} alt="" aria-hidden="true" />
      <span class="cat-home-text">
        <span class="cat-home-title">{t("home.title")}</span>
        <span class="cat-home-sub">ASTRA {props.store.snap()?.version ?? ""}</span>
      </span>
    </button>
  );

  const look = () => PAGE_LOOK[current()] ?? null;

  return (
    <ControlWords.Provider value={{ moreInfo: (name) => t("moreInfoAbout", { name }) }}>
      <div class="settings">
        <nav class="sidebar" aria-label={t("title")} onKeyDown={navKeys}>
          <div class="search">
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M10.5 4a6.5 6.5 0 1 0 4 11.6l4 4 1.4-1.4-4-4A6.5 6.5 0 0 0 10.5 4Zm0 2a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9Z" />
            </svg>
            <input
              ref={search}
              type="search"
              placeholder={t("search")}
              aria-label={t("search")}
              aria-controls="settings-results"
              value={query()}
              onInput={(e) => {
                setQuery(e.currentTarget.value);
                setPicked(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && query().trim()) {
                  const page = pages()[0];
                  const row = settings()[0];
                  if (page) setCurrent(page);
                  else if (row) reveal(row, true);
                } else if (e.key === "ArrowDown") {
                  e.preventDefault();
                  e.stopPropagation();
                  list.querySelector<HTMLButtonElement>("button.cat")?.focus();
                } else if (e.key === "Escape" && query()) {
                  // WebView2 draws no clear button on a search field: Escape empties it.
                  e.preventDefault();
                  e.stopPropagation();
                  setQuery("");
                }
              }}
            />
          </div>
          <div class="cats" ref={list} id="settings-results">
            <Show
              when={query().trim()}
              fallback={
                <For each={here()}>
                  {(id, i) => {
                    // A section's title above its first page.
                    const section = () => {
                      const mine = SECTION_OF[id as PageId];
                      const before = i() > 0 ? SECTION_OF[here()[i() - 1] as PageId] : null;
                      return mine && mine !== before ? mine : null;
                    };
                    return (
                      <>
                        <Show when={section()}>{(sec) => <div class="cats-section">{t(`section.${sec()}`)}</div>}</Show>
                        {id === "home" ? home() : item(id)}
                      </>
                    );
                  }}
                </For>
              }
            >
              <Show when={pages().length > 0}>
                <div class="cats-section">{t("searchPages")}</div>
                <For each={pages()}>{(id) => item(id)}</For>
              </Show>
              <Show when={settings().length > 0}>
                <div class="cats-section">{t("searchSettings")}</div>
                <For each={settings()}>
                  {(e) => (
                    <button
                      class="cat cat-hit"
                      data-on={picked() === `${e.page}:${e.key}` ? "" : undefined}
                      aria-label={t("found", { label: e.label, page: t(`${e.page}.title`) })}
                      onClick={(ev) => reveal(e, ev.detail === 0)}
                    >
                      <Tile look={PAGE_LOOK[e.page as Id]} />
                      <span class="cat-hit-text">
                        <span class="cat-hit-label">
                          <Highlighted text={e.label} />
                        </span>
                        <span class="cat-hit-page">{t(`${e.page}.title`)}</span>
                      </span>
                    </button>
                  )}
                </For>
              </Show>
              <Show when={pages().length === 0 && settings().length === 0}>
                <div class="cats-empty" role="status">
                  {t("noResults")}
                </div>
              </Show>
            </Show>
          </div>
          <div class="cats cats-bottom">{item("about")}</div>
        </nav>

        <main class="content" ref={content} data-dir={dir()}>
          <Show when={trail().length > 0}>
            <button class="back" onClick={goBack} aria-label={t("backTo", { page: backTitle() })} title={t("backKeys")}>
              <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
                <path d="M10 3 5 8l5 5" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
              </svg>
              <span>{backTitle()}</span>
            </button>
          </Show>
          <Show when={(props.store.snap()?.readOnly.length ?? 0) > 0}>
            <div class="banner" data-kind="info" role="status">
              {t("readOnly", {
                list: props.store
                  .catalog()
                  .list(
                    // Rust names the files ("general.json"): the page's title, or the file.
                    props.store.snap()!.readOnly.map((d) => {
                      const page = d.replace(/\.json$/, "");
                      return has(`${page}.title`) ? t(`${page}.title`) : d;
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
          <PageLookContext.Provider value={look}>
            <Show when={props.store.snap()}>
              <Switch fallback={<HomePage store={props.store} />}>
                <Match when={current() === "general"}>
                  <GeneralPage store={props.store} />
                </Match>
                <Match when={current() === "features"}>
                  <FeaturesPage store={props.store} />
                </Match>
                <Match when={current() === "appearance"}>
                  <AppearancePage store={props.store} />
                </Match>
                <Match when={current() === "personality"}>
                  <PersonalityPage store={props.store} />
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
                <Match when={current() === "apple"}>
                  <ApplePage store={props.store} />
                </Match>
                <Match when={current() === "smartHome"}>
                  <SmartHomePage store={props.store} />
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
          </PageLookContext.Provider>
        </main>
      </div>
    </ControlWords.Provider>
  );
}
