// Settings › Home: where Settings opens. A live preview of the drop, notch
// or island as it looks now (shape, theme, the drop's colour, the accent),
// with those four choices beside it, and the most used switches. Every
// control here is the same setting as on its own page (meta.ts HOME_SWITCHES).

import { createSignal, For, onCleanup, Show, type JSX } from "solid-js";
import { ShapePreview } from "../shared/ShapePreview";
import { accentOf, ASTRA_BLUE } from "../shared/look";
import type { AccentSource, AstraMode, DisplayMode, DropTone, FeaturesConfig, GeneralConfig, PersonalityConfig, ThemePref } from "../shared/bridge";
import { IS_TAURI, notificationsBridge, personalityBridge } from "../shared/bridge";
import { MODES } from "./personality";
import { Chevron, Page, Segmented } from "./controls";
import { homeSwitches, type HomeSwitch } from "./meta";
import { goToPage } from "./nav";
import { can } from "./pages";
import type { SettingsStore } from "./store";

/** Each quick switch's glyph (24×24, drawn in white or the text colour). */
const GLYPH: Record<string, string> = {
  dnd: "M14.5 4.2A8 8 0 1 0 19.8 13a6.3 6.3 0 0 1-5.3-8.8Z",
  mascot: "M12 7c4.2 0 7.3 2.8 7.3 6.6 0 3.7-3.1 6.4-7.3 6.4s-7.3-2.7-7.3-6.4C4.7 9.8 7.8 7 12 7ZM12 7c0-1.8.6-3.1 1.9-4.1M9.6 12.6v1.2M14.4 12.6v1.2M10.6 16.3a2 2 0 0 0 2.8 0",
  sounds: "M5 9.5h3l4-3.5v12l-4-3.5H5ZM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11",
  gameMode: "M7.5 8h9a4 4 0 0 1 3.9 4.9l-.8 3.4a2 2 0 0 1-3.4.9L14.5 15h-5l-1.7 2.2a2 2 0 0 1-3.4-.9l-.8-3.4A4 4 0 0 1 7.5 8ZM8 10.5v3M6.5 12h3M15.5 11h.01M17 13h.01",
  media: "M9 17.5V6l10-2v11.5M9 17.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0ZM19 15.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0Z",
  lyrics: "M4 6h11M4 10h11M4 14h7M17 18.5V9l3-1M17 18.5a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z",
  chat: "M5 6.5A2.5 2.5 0 0 1 7.5 4h9A2.5 2.5 0 0 1 19 6.5v7a2.5 2.5 0 0 1-2.5 2.5H11l-4 3.5V16h0a2.5 2.5 0 0 1-2-2.5Z",
  agents: "M5 7l4 5-4 5M11 17h8",
  notifications: "M12 4a5 5 0 0 0-5 5v3.5L5.5 15h13L17 12.5V9a5 5 0 0 0-5-5Zm-2 13a2 2 0 0 0 4 0",
  dictation: "M12 3.5a2.5 2.5 0 0 1 2.5 2.5v5.5a2.5 2.5 0 0 1-5 0V6A2.5 2.5 0 0 1 12 3.5ZM6.5 11a5.5 5.5 0 0 0 11 0M12 16.5v4M9 20.5h6",
  clipboard: "M9 4.5h6v2.5H9ZM9 5.5H7a1.5 1.5 0 0 0-1.5 1.5v12A1.5 1.5 0 0 0 7 20.5h10a1.5 1.5 0 0 0 1.5-1.5V7A1.5 1.5 0 0 0 17 5.5h-2M9 11h6M9 14.5h4",
};

export function HomePage(props: { store: SettingsStore }): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.store.catalog().t(`settings.${k}`, a);
  const s = () => props.store.snap()!;

  // The theme Windows has now, for "System" (live).
  const media = window.matchMedia("(prefers-color-scheme: dark)");
  const [systemDark, setSystemDark] = createSignal(media.matches);
  const follow = (e: MediaQueryListEvent) => setSystemDark(e.matches);
  media.addEventListener("change", follow);
  onCleanup(() => media.removeEventListener("change", follow));

  const theme = (): "dark" | "light" => {
    const pref = s().appearance.theme;
    return pref === "system" ? (systemDark() ? "dark" : "light") : pref;
  };
  // The drop's colour as the drop resolves it (main.tsx): "system" follows the theme.
  const tone = (): "dark" | "light" => {
    const t = s().appearance.dropTone ?? "dark";
    return t === "system" ? theme() : t;
  };
  const mode = (): DisplayMode => (can(s(), "drop") ? s().general.displayMode : "notch");
  const reduced = () => s().motion.preset === "reduced" || (s().motion.followSystem && s().systemReducedMotion);
  const [open, setOpen] = createSignal(true);
  const [hover, setHover] = createSignal(false);

  const systemAccent = () => s().systemLook?.accent ?? null;
  const swatch = (a: AccentSource) => (a === "astra" ? ASTRA_BLUE : a === "wallpaper" ? (s().wallpaper?.accent ?? systemAccent() ?? ASTRA_BLUE) : (systemAccent() ?? ASTRA_BLUE));
  const accentName = (a: AccentSource) => (a === "astra" ? t("appearance.accentAstra") : a === "wallpaper" ? t("appearance.accentWallpaper") : t("appearance.accentWindows"));
  // The wallpaper's colour only where it can be read (Windows).
  const sources = (): AccentSource[] => (s().platform?.os === "linux" ? ["windows", "astra"] : ["windows", "wallpaper", "astra"]);

  const value = (sw: HomeSwitch): boolean =>
    sw.domain === "features"
      ? !!s().features[sw.key as keyof FeaturesConfig]
      : sw.domain === "personality"
        ? !!s().personality[sw.key as keyof PersonalityConfig]
        : !!s().general[sw.key as keyof GeneralConfig];
  // A mode with one touch (Settings › Personality says what each changes).
  const switchMode = async (mode: AstraMode) => {
    if (!IS_TAURI) return void props.store.update("personality", { mode });
    const r = await personalityBridge.apply(mode);
    if (!r.ok) void props.store.refresh();
  };
  const set = (sw: HomeSwitch, on: boolean) => {
    if (sw.domain === "personality") void props.store.update("personality", { [sw.key]: on } as Partial<PersonalityConfig>);
    else if (sw.domain === "features") {
      void props.store.update("features", { [sw.key]: on } as Partial<FeaturesConfig>);
      // Windows asks once before ASTRA may read notifications (as in Features).
      if (sw.key === "notifications" && on) void notificationsBridge.requestAccess();
    } else void props.store.update("general", { [sw.key]: on } as Partial<GeneralConfig>);
  };

  return (
    <Page title={t("home.title")} subtitle={t("home.subtitle")}>
      <section class="group-wrap">
        <div class="group home-hero">
          <button
            type="button"
            class="home-preview"
            data-tone={tone()}
            data-theme={theme()}
            data-glass={s().appearance.glass ? "" : undefined}
            style={{ "--preview-accent": accentOf(s()) }}
            aria-label={t("home.preview")}
            title={t("home.preview")}
            aria-pressed={open()}
            onClick={() => setOpen(!open())}
            onPointerEnter={() => setHover(true)}
            onPointerLeave={() => setHover(false)}
          >
            <ShapePreview mode={mode()} open={open()} hover={hover()} reduced={reduced()} floating={(s().general.dropGap ?? 3) > 0} />
          </button>
          <div class="home-look">
            <div class="home-field">
              <span class="home-field-label">{t("drop.mode")}</span>
              <Segmented<DisplayMode>
                label={t("drop.mode")}
                value={mode()}
                options={(["bubble", "notch", "island"] as DisplayMode[]).map((m) => ({ value: m, label: t(`drop.${m}`), disabled: m === "bubble" && !can(s(), "drop") }))}
                onChange={(displayMode) => void props.store.update("general", { displayMode })}
              />
            </div>
            <Show when={s().personality.modes}>
              <div class="home-field home-modes">
                <span class="home-field-label">{t("home.mode")}</span>
                <Segmented<AstraMode>
                  label={t("home.mode")}
                  value={s().personality.mode}
                  options={MODES.map((m) => ({ value: m, label: t(`personality.mode.${m}`) }))}
                  onChange={(m) => void switchMode(m)}
                />
              </div>
            </Show>
            <div class="home-field">
              <span class="home-field-label">{t("home.theme")}</span>
              <Segmented<ThemePref>
                label={t("home.theme")}
                value={s().appearance.theme}
                options={[
                  { value: "system", label: t("appearance.system") },
                  { value: "light", label: t("appearance.light") },
                  { value: "dark", label: t("appearance.dark") },
                ]}
                onChange={(v) => void props.store.update("appearance", { theme: v })}
              />
            </div>
            <div class="home-field">
              <span class="home-field-label">{t("appearance.tone")}</span>
              <Segmented<DropTone>
                label={t("appearance.tone")}
                value={s().appearance.dropTone ?? "dark"}
                options={[
                  { value: "dark", label: t("appearance.toneDark") },
                  { value: "light", label: t("appearance.toneLight") },
                  { value: "system", label: t("appearance.toneSystem") },
                ]}
                onChange={(v) => void props.store.update("appearance", { dropTone: v })}
              />
            </div>
            <div class="home-field">
              <span class="home-field-label" id="home-accent">
                {t("home.accent")}
              </span>
              <div class="swatches" role="radiogroup" aria-labelledby="home-accent">
                <For each={sources()}>
                  {(a) => {
                    const name = () => accentName(a);
                    const on = () => (s().appearance.accent ?? "windows") === a;
                    return (
                      <button
                        type="button"
                        class="swatch-button"
                        role="radio"
                        aria-checked={on()}
                        aria-label={name()}
                        title={name()}
                        data-on={on() ? "" : undefined}
                        style={{ "--swatch": swatch(a) }}
                        onClick={() => void props.store.update("appearance", { accent: a })}
                      />
                    );
                  }}
                </For>
                <span class="swatch-name">{accentName(s().appearance.accent ?? "windows")}</span>
              </div>
            </div>
          </div>
        </div>
      </section>

      <section class="group-wrap">
        <h2 class="group-title">{t("home.quickTitle")}</h2>
        <div class="quick-grid">
          <For each={homeSwitches(s().platform)}>
            {(sw) => (
              <div class="quick-tile" data-on={value(sw) ? "" : undefined}>
                <button type="button" class="quick-toggle" role="switch" aria-checked={value(sw)} onClick={() => set(sw, !value(sw))}>
                  <span class="quick-icon" aria-hidden="true">
                    <svg viewBox="0 0 24 24">
                      <path d={GLYPH[sw.id]} />
                    </svg>
                  </span>
                  <span class="quick-text">
                    <span class="quick-name">{t(`home.switch.${sw.id}`)}</span>
                    <span class="quick-state">{value(sw) ? t("home.on") : t("home.off")}</span>
                  </span>
                </button>
                <Chevron label={t("home.openPage", { page: t(`${sw.page}.title`) })} onClick={() => goToPage(sw.page)} />
              </div>
            )}
          </For>
        </div>
        <button type="button" class="home-more" onClick={() => goToPage("features")}>
          {t("home.allFeatures")}
          <svg viewBox="0 0 12 12" aria-hidden="true">
            <path d="M4.5 2.5 8 6l-3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" />
          </svg>
        </button>
      </section>
    </Page>
  );
}
