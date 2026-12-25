// The pages of ASTRA Settings. Each one reads the snapshot and writes through
// the store; nothing here talks to Windows directly.

import { createResource, createSignal, For, onCleanup, onMount, Show, type Accessor, type JSX } from "solid-js";
import {
  effectiveLook,
  recordBridge,
  type SoundInput,
  steamBridge,
  customSoundBridge,
  screenTimeBridge,
  watchingBridge,
  type ScreenTimeView,
  type SoundEvent,
  isFixedMode,
  DEFAULT_QUICK,
  type QuickAlerts,
  aboutBridge,
  backupBridge,
  bridge,
  clipboardBridge,
  devBridge,
  IS_TAURI,
  NOT_IN_ASTRA,
  notificationsBridge,
  parcelsBridge,
  type Tracking,
  settingsBridge,
  setupBridge,
  systemBridge,
  todayBridge,
  phoneBridge,
  dictationBridge,
  voiceBridge,
  DEFAULT_VOICE,
  on,
  type DictationStatus,
  type SystemVoice,
  type VoiceSensitivity,
  type VoiceSettings,
  type VoiceStatus,
  type PhonePayload,
  type BackupFile,
  type BackupSummary,
  type BatterySaver,
  type BusEvent,
  type ConnectFound,
  type AccountId,
  type AgentTool,
  type AiProviderId,
  type AiProviderSetting,
  type FeatureId,
  type FeaturesConfig,
  type HookPreview,
  type MotionPreset,
  type NotchScreen,
  type Arrival,
  type ShotAfter,
  type TapOpens,
  type Place,
  type Countdown,
  type TodayConfig,
  type NotificationAccess,
  type NotificationsPayload,
  type PlatformInfo,
  type ProviderId,
  type SettingsSnapshot,
  type ThemePref,
  type DropTone,
  type AccentSource,
  type TextSize,
  type ActionKind,
  type ActionPolicy,
} from "../shared/bridge";
import { AI_NAMES, isLocal, KEEP_CHAT_MINUTES, keepLabel } from "../shared/ai";
import type { Args } from "../shared/i18n";
import { Sounds, type Cue } from "../shared/sound";
import { playedFor } from "../state/steam";
import { daysLeft } from "../shared/countdown";
import type { NotchItemId } from "../panel/notch";
import type { PageId } from "../panel/router";
import { ACTION_KINDS, FEATURE_GROUPS, PHONE_ERRORS, SOUND_EVENTS, TODAY_ERRORS, type PageId as SettingsPageId } from "./meta";
import type { SettingsStore } from "./store";
import logoUrl from "../assets/astra-logo.svg";
import { Button, Chevron, Group, HowTo, keepingFocus, Page, Row, SecretField, Segmented, Select, Slider, Toggle } from "./controls";
import { Reveal } from "./apple";
import { IcloudTodayRow } from "./icloud";
import { DevGroup } from "./dev";
import { IslandAlertsGroups, TryButton } from "./islandAlerts";
import { LiveGroups } from "./live";
import { ConnectRow, FoundOnThisPc, importFound, useFound, type FoundItem } from "./connect";
import { linesOf } from "../shared/lines";
import { ShapeChooser } from "../shared/ShapeChooser";
import { goToPage } from "./nav";
import { withCurrent } from "./options";
import { accentOf } from "../shared/look";

type P = { store: SettingsStore };

const tr = (p: P) => (k: string, a?: Args) => p.store.catalog().t(`settings.${k}`, a);

/** A text that may not exist (an ⓘ's details): the words, or nothing. */
const maybe = (p: P) => (k: string) => (p.store.catalog().has(`settings.${k}`) ? p.store.catalog().t(`settings.${k}`) : undefined);

/** OpenRouter names the free variant of a model with ":free". */
const isFree = (model: string) => model.endsWith(":free");

/** "Ctrl+Alt+Space" in the user's words ("Ctrl+Alt+Espacio"). */
export function keyLabel(combo: string, t: (k: string) => string): string {
  return combo
    .split("+")
    .map((part) => {
      const key = `keys.${part.toLowerCase()}`;
      const name = t(key);
      return name === `settings.${key}` ? part : name;
    })
    .join("+");
}

/** Can this system do it? (Linux is a beta: no Windows notifications, no
 * global shortcuts or clipboard history, and on Wayland no drop.) A missing
 * `platform` (an older snapshot, the browser demo) means Windows: everything. */
export function can(snap: SettingsSnapshot, what: keyof Omit<PlatformInfo, "os" | "capture">): boolean {
  return snap.platform?.[what] ?? true;
}

/** A feature that is off says so at the top of its page, with a way back on. */
export function FeatureOff(props: P & { feature: FeatureId }): JSX.Element {
  const t = tr(props);
  return (
    <Show when={!props.store.snap()!.features[props.feature]}>
      <div class="banner banner-action" data-kind="info" role="status">
        <span>{t("features.offBanner", { name: t(`features.${props.feature}`) })}</span>
        <Button kind="primary" onClick={() => void props.store.update("features", { [props.feature]: true } as Partial<FeaturesConfig>)}>
          {t("features.turnOn")}
        </Button>
      </div>
    </Show>
  );
}

/** Where a feature's own settings live (Features links there). */
const FEATURE_HOME: Partial<Record<FeatureId, SettingsPageId>> = {
  agents: "claude",
  chat: "ai",
  dictation: "dictation",
  wakeWord: "dictation",
  screenLook: "dictation",
  integrations: "integrations",
  inUse: "drop",
  record: "drop",
  notifications: "notifications",
  phone: "phone",
  airpods: "apple",
  shortcuts: "apple",
  screenTime: "system",
  clipboard: "shortcuts",
  palette: "shortcuts",
  automations: "automations",
  remote: "apple",
  smartHome: "smartHome",
  steam: "system",
  watching: "panel",
  downloads: "files",
};

export function FeaturesPage(props: P): JSX.Element {
  const t = tr(props);
  const info = maybe(props);
  const s = () => props.store.snap()!;
  const set = (id: FeatureId, on: boolean) => {
    void props.store.update("features", { [id]: on } as Partial<FeaturesConfig>);
    // Windows asks the user once before ASTRA may read notifications.
    if (id === "notifications" && on) void notificationsBridge.requestAccess();
  };
  return (
    <Page title={t("features.title")} subtitle={t("features.subtitle")}>
      <For each={FEATURE_GROUPS}>
        {(group, gi) => (
          <Group
            title={t(`features.group.${group.id}`)}
            fold={gi() === 0 ? "open" : "closed"}
            summary={t("inUse", { on: String(group.items.filter((id) => s().features[id]).length), total: String(group.items.length) })}
            note={gi() === FEATURE_GROUPS.length - 1 ? t("features.note") : undefined}>
            {/* Presentation mode reads Windows' own windows: not offered elsewhere. */}
            <For each={group.items.filter((id) => (id !== "notifications" || can(s(), "notifications")) && (id !== "presentation" || s().platform?.os !== "linux"))}>
              {(id) => {
                // Clipboard history needs what this system cannot give yet; the
                // song's words need Music on.
                const unavailable = () => (id === "clipboard" && !can(s(), "clipboard")) || (id === "record" && !can(s(), "record"));
                const needsMedia = () => (id === "lyrics" || id === "watching") && !s().features.media;
                // Acting on the selected text needs the palette (to choose) and the chat (to answer).
                const needsChat = () => id === "selection" && (!s().features.chat || !s().features.palette);
                const off = () => unavailable() || needsMedia() || needsChat();
                const description = () =>
                  unavailable()
                    ? t("platform.unavailable")
                    : needsMedia()
                      ? t(id === "watching" ? "features.watchingNeedsMedia" : "features.lyricsNeedsMedia")
                      : needsChat()
                        ? t("features.selectionNeedsChat")
                        : t(`features.${id}Hint`);
                return (
                  <Row label={t(`features.${id}`)} description={description()} info={off() ? undefined : info(`features.${id}Info`)} disabled={off()}>
                    <Toggle label={t(`features.${id}`)} checked={s().features[id] && !off()} disabled={off()} onChange={(v) => set(id, v)} />
                    {/* Without a page of its own, the same room: the switches stay in one column. */}
                    <Show when={FEATURE_HOME[id]} fallback={<span class="chevron-space" aria-hidden="true" />}>
                      {(home) => <Chevron label={t("features.openLabel", { name: t(`features.${id}`) })} onClick={() => goToPage(home())} />}
                    </Show>
                  </Row>
                );
              }}
            </For>
          </Group>
        )}
      </For>
    </Page>
  );
}

export function GeneralPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const languageValue = () => {
    const l = s().general.language;
    return l.mode === "auto" ? "auto" : l.tag;
  };
  // "Automatic (…)": the system's language when ASTRA has it, else the one
  // automatic resolves to (a system language ASTRA lacks, or none detected:
  // never a bare "—" or a tag like "de-DE" that ASTRA would not use).
  const nameOf = (tag: string | null | undefined) => (tag ? s().languages.find((l) => l.tag === tag)?.name : undefined);
  const systemName = () => nameOf(s().language.detected) ?? nameOf(s().language.tag) ?? s().language.tag;
  return (
    <Page title={t("general.title")} subtitle={t("general.subtitle")}>
      <Group>
        <Row label={t("general.language")} description={t("general.languageHint")}>
          <Select
            label={t("general.language")}
            value={languageValue()}
            options={[
              { value: "auto", label: t("general.languageAuto", { name: systemName() }) },
              ...s().languages.map((l) => ({ value: l.tag, label: l.name })),
            ]}
            onChange={(v) => void props.store.update("general", { language: v === "auto" ? { mode: "auto" } : { mode: "manual", tag: v } })}
          />
        </Row>
        <Row label={t("general.autostart")} description={t("general.autostartHint")}>
          <Toggle label={t("general.autostart")} checked={s().autostart} onChange={(v) => void props.store.setAutostart(v)} />
        </Row>
        <Row label={t("general.setupAgain")} description={t("general.setupAgainHint")}>
          <Button onClick={() => void setupBridge.open()}>{t("general.setupAgainButton")}</Button>
        </Row>
      </Group>
      <Group>
        <Row label={t("general.quit")} description={t("general.quitHint")}>
          <Button kind="danger" onClick={() => void systemBridge.quit()}>
            {t("general.quitButton")}
          </Button>
        </Row>
      </Group>
    </Page>
  );
}

export function AppearancePage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const systemAccent = () => s().systemLook?.accent ?? null;
  const accentNow = () => accentOf(s());
  const linux = () => s().platform?.os === "linux";
  // Why the accent is what it is: the wallpaper's has none to give (or this
  // system cannot read it), or there is no system accent at all.
  const accentHint = () => {
    if (s().appearance.accent === "wallpaper") {
      if (linux()) return t("appearance.accentWallpaperLinux");
      if (s().wallpaper && !s().wallpaper?.accent) return t("appearance.accentWallpaperNone");
    }
    return systemAccent() ? t("appearance.accentHint") : t("appearance.accentNone");
  };
  // Reduce transparency (Accessibility, or Windows' while following it) keeps it solid.
  const opaque = () => (s().accessibility && s().systemLook ? effectiveLook(s().accessibility, s().systemLook).opaque : false);
  return (
    <Page title={t("appearance.title")} subtitle={t("appearance.subtitle")}>
      <Group>
        <Row label={t("appearance.theme")} description={t("appearance.themeHint")}>
          <Segmented<ThemePref>
            label={t("appearance.theme")}
            value={s().appearance.theme}
            options={[
              { value: "system", label: t("appearance.system") },
              { value: "light", label: t("appearance.light") },
              { value: "dark", label: t("appearance.dark") },
            ]}
            onChange={(v) => void props.store.update("appearance", { theme: v })}
          />
        </Row>
        <Row label={t("appearance.tone")} description={t("appearance.toneHint")} info={t("appearance.toneNote")}>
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
        </Row>
        {/* No accent from the system (Linux), or none in the wallpaper: said where the choice is. */}
        <Row label={t("appearance.accent")} description={accentHint()} info={t("appearance.accentInfo")}>
          <span class="swatch" style={{ background: accentNow() }} aria-hidden="true" />
          <Segmented<AccentSource>
            label={t("appearance.accent")}
            value={s().appearance.accent ?? "windows"}
            options={[
              { value: "windows", label: t("appearance.accentWindows") },
              { value: "wallpaper", label: t("appearance.accentWallpaper"), disabled: linux() },
              { value: "astra", label: t("appearance.accentAstra") },
            ]}
            onChange={(v) => void props.store.update("appearance", { accent: v })}
          />
        </Row>
      </Group>
      <Group>
        <Row label={t("appearance.glass")} description={s().appearance.glass && opaque() ? t("appearance.glassOpaque") : t("appearance.glassHint")} info={t("appearance.glassInfo")}>
          <Toggle label={t("appearance.glass")} checked={!!s().appearance.glass} onChange={(v) => void props.store.update("appearance", { glass: v })} />
        </Row>
      </Group>
      <Group>
        <Row label={t("appearance.a11yLink")} description={t("appearance.a11yLinkHint")}>
          <Button onClick={() => goToPage("accessibility")}>{t("appearance.a11yOpen")}</Button>
        </Row>
      </Group>
    </Page>
  );
}


export function AccessibilityPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const a = () => s().accessibility;
  const look = () => s().systemLook ?? { textScale: 1, highContrast: false, transparency: true, accent: null, lightTheme: false };
  const percent = (scale: number) => props.store.catalog().percent(Math.round(scale * 100));
  const linux = () => s().platform?.os === "linux";
  const sizeHint = () => {
    if (a().textSize !== "system") return t("accessibility.textSizeHint");
    const sys = look().textScale;
    return sys > 1.5 ? t("accessibility.systemSizeCapped", { percent: percent(sys) }) : t("accessibility.systemSize", { percent: percent(sys) });
  };
  return (
    <Page title={t("accessibility.title")} subtitle={t("accessibility.subtitle")}>
      <Group title={t("accessibility.text")}>
        <Row label={t("accessibility.textSize")} description={sizeHint()}>
          <Segmented<TextSize>
            label={t("accessibility.textSize")}
            value={a().textSize}
            options={(["system", "normal", "large", "larger", "largest"] as TextSize[]).map((v) => ({ value: v, label: t(`accessibility.size.${v}`) }))}
            onChange={(v) => void props.store.update("accessibility", { textSize: v })}
          />
        </Row>
      </Group>
      <Group title={t("accessibility.vision")} note={t("accessibility.visionNote")}>
        <Row label={t("accessibility.contrast")} description={t("accessibility.contrastHint")}>
          <Toggle label={t("accessibility.contrast")} checked={a().increaseContrast} onChange={(v) => void props.store.update("accessibility", { increaseContrast: v })} />
        </Row>
        {/* Windows' contrast theme and transparency effects: Linux reports
            neither (astra-platform look.rs), so a switch there would do nothing. */}
        <Show when={!linux()}>
          <Row label={t("accessibility.followContrast")} description={look().highContrast ? t("accessibility.followContrastOn") : t("accessibility.followContrastOff")}>
            <Toggle
              label={t("accessibility.followContrast")}
              checked={a().followSystemContrast}
              onChange={(v) => void props.store.update("accessibility", { followSystemContrast: v })}
            />
          </Row>
        </Show>
        <Row label={t("accessibility.transparency")} description={t("accessibility.transparencyHint")}>
          <Toggle label={t("accessibility.transparency")} checked={a().reduceTransparency} onChange={(v) => void props.store.update("accessibility", { reduceTransparency: v })} />
        </Row>
        <Show when={!linux()}>
          <Row
            label={t("accessibility.followTransparency")}
            description={look().transparency ? t("accessibility.followTransparencyOn") : t("accessibility.followTransparencyOff")}
          >
            <Toggle
              label={t("accessibility.followTransparency")}
              checked={a().followSystemTransparency}
              onChange={(v) => void props.store.update("accessibility", { followSystemTransparency: v })}
            />
          </Row>
        </Show>
      </Group>
      <Group title={t("motion.title")} note={t(`motion.note.${s().motion.preset}`)}>
        <Row label={t("motion.preset")}>
          <Segmented<MotionPreset>
            label={t("motion.preset")}
            value={s().motion.preset}
            options={[
              { value: "full", label: t("motion.full") },
              { value: "balanced", label: t("motion.balanced") },
              { value: "minimal", label: t("motion.minimal") },
              { value: "reduced", label: t("motion.reduced") },
            ]}
            onChange={(v) => void props.store.update("motion", { preset: v })}
          />
        </Row>
        <Row label={t("motion.followSystem")} description={s().systemReducedMotion ? t("motion.systemOff") : t("motion.systemOn")}>
          <Toggle
            label={t("motion.followSystem")}
            checked={s().motion.followSystem}
            onChange={(v) => void props.store.update("motion", { followSystem: v })}
          />
        </Row>
      </Group>
    </Page>
  );
}


const AUTO_CLOSE = [3, 5, 8, 10, 15, 30, 60];
const DROP_GAPS = [0, 1, 2, 3, 4, 6, 8];
/** Fine, normal, wide (crates/astra-core GeneralConfig::GRAB_DEPTHS). */
const GRAB_DEPTHS: [number, string][] = [
  [6, "fine"],
  [14, "normal"],
  [22, "wide"],
];

/** Which feature switches a panel page off (the clock has none). */
const PAGE_FEATURE: Partial<Record<PageId, FeatureId>> = {
  notifications: "notifications",
  agent: "agents",
  media: "media",
  integrations: "integrations",
  system: "system",
  chat: "chat",
};

/** A list the user can reorder (↑ ↓) and switch on and off, one row each. */
function OrderedList<T extends string>(props: {
  items: { id: T; visible: boolean }[];
  label: (id: T) => string;
  description?: (id: T) => string | undefined;
  t: (k: string, a?: Args) => string;
  onChange: (items: { id: T; visible: boolean }[]) => void;
}): JSX.Element {
  const move = (from: number, to: number) =>
    keepingFocus(() => {
      const list = [...props.items];
      const [item] = list.splice(from, 1);
      list.splice(to, 0, item);
      props.onChange(list);
    });
  const toggle = (i: number, visible: boolean) => props.onChange(props.items.map((it, n) => (n === i ? { ...it, visible } : it)));
  // Keyed by id, not by the item: a new snapshot (Rust's reply) brings new
  // objects, and rows rebuilt from them would drop the focus again.
  const ids = () => props.items.map((it) => it.id);
  return (
    <For each={ids()}>
      {(id, i) => {
        const visible = () => props.items[i()]?.visible ?? false;
        return (
          <Row label={props.label(id)} description={props.description?.(id)}>
            {/* The name on the button itself: on a <span> inside it, it was never read. */}
            <Button label={props.t("drop.moveUp")} disabled={i() === 0} onClick={() => move(i(), i() - 1)}>
              <span aria-hidden="true">↑</span>
            </Button>
            <Button label={props.t("drop.moveDown")} disabled={i() === props.items.length - 1} onClick={() => move(i(), i() + 1)}>
              <span aria-hidden="true">↓</span>
            </Button>
            <span class="row-gap" />
            <Toggle label={props.t("drop.show", { name: props.label(id) })} checked={visible()} onChange={(v) => toggle(i(), v)} />
          </Row>
        );
      }}
    </For>
  );
}

export function DropPage(props: P): JSX.Element {
  const t = tr(props);
  const info = maybe(props);
  const s = () => props.store.snap()!;
  // Screen recordings: the microphone too (on unless turned off), and which one.
  const recordMic = () => s().general.recordMic ?? true;
  const [mics] = createResource(async () => (can(s(), "record") ? ((await recordBridge.mics()) ?? []) : []));
  const micOptions = () => {
    const list = (mics() ?? []) as SoundInput[];
    const chosen = s().general.recordMicId ?? "";
    const def = list.find((m) => m.current);
    return [
      { value: "", label: def ? t("drop.recordMicDefaultNamed", { name: def.name }) : t("drop.recordMicDefault") },
      ...list.map((m) => ({ value: m.id, label: m.name })),
      // The one chosen, unplugged now: kept (the default records meanwhile).
      ...(chosen && !list.some((m) => m.id === chosen) ? [{ value: chosen, label: t("drop.recordMicGone") }] : []),
    ];
  };
  // Where the drop cannot follow the pointer (Wayland) the notch is what shows.
  const mode = () => (can(s(), "drop") ? s().general.displayMode : "notch");
  // The notch on several screens: where the system can draw it, with more than one.
  const manyScreens = () => (s().platform?.mirrors ?? false) && (s().screens?.length ?? 0) > 1;
  /** The screens chosen now (none saved, or none of them connected: the main one). */
  const chosenKeys = () => {
    const present = (s().screens ?? []).map((x) => x.key);
    const saved = (s().general.notchMonitors ?? []).filter((k) => present.includes(k));
    if (saved.length > 0) return saved;
    const main = (s().screens ?? []).find((x) => x.primary) ?? s().screens?.[0];
    return main ? [main.key] : [];
  };
  const setChosen = (key: string, on: boolean) => {
    const now = chosenKeys().filter((k) => k !== key);
    const next = on ? [...now, key] : now;
    if (next.length > 0) void props.store.update("general", { notchMonitors: next });
  };
  return (
    <Page title={t("drop.title")} subtitle={t("drop.subtitle")}>
      <Group note={can(s(), "drop") ? undefined : t("platform.notchOnly")}>
        <div class="row row-stack">
          <span class="row-label">{t("drop.mode")}</span>
          <ShapeChooser
            value={mode()}
            onChange={(displayMode) => void props.store.update("general", { displayMode })}
            dropAvailable={can(s(), "drop")}
            name={(m) => t(`drop.${m}`)}
            text={(m) => t(`drop.${m}Text`)}
            groupLabel={t("drop.mode")}
            floating={(s().general.dropGap ?? 3) > 0}
            reduced={s().motion.preset === "reduced" || (s().motion.followSystem && s().systemReducedMotion)}
          />
        </div>
        <Show when={isFixedMode(mode())}>
          <Row label={t("drop.screen")} description={t(`drop.screenHint.${s().general.notchScreen}`)}>
            <Segmented<NotchScreen>
              label={t("drop.screen")}
              value={s().general.notchScreen}
              options={[
                { value: "primary", label: t("drop.screenPrimary") },
                { value: "cursor", label: t("drop.screenCursor") },
                ...(manyScreens() ? [{ value: "chosen" as const, label: t("drop.screenChosen") }] : []),
              ]}
              onChange={(v) => void props.store.update("general", { notchScreen: v })}
            />
          </Row>
          <Show when={s().general.notchScreen === "chosen"}>
            <For each={s().screens ?? []}>
              {(screen, i) => (
                <Row
                  label={screen.name ?? t("drop.screenN", { n: i() + 1 })}
                  description={`${screen.width} × ${screen.height}${screen.primary ? ` · ${t("drop.screenMain")}` : ""}`}
                >
                  <Toggle
                    label={screen.name ?? t("drop.screenN", { n: i() + 1 })}
                    checked={chosenKeys().includes(screen.key)}
                    disabled={chosenKeys().length === 1 && chosenKeys()[0] === screen.key}
                    onChange={(on) => setChosen(screen.key, on)}
                  />
                </Row>
              )}
            </For>
          </Show>
          <Row label={t("drop.mascot")} description={t("drop.mascotHint")}>
            <Toggle
              label={t("drop.mascot")}
              checked={s().personality.mascot}
              onChange={(v) => void props.store.update("personality", { mascot: v })}
            />
            <Chevron label={t("drop.mascotMore")} onClick={() => goToPage("personality")} />
          </Row>
        </Show>
        <Show when={mode() === "bubble"}>
          <Row label={t("drop.grab")} description={t("drop.grabHint")} info={info("drop.grabInfo")}>
            <Select
              label={t("drop.grab")}
              value={String(s().general.grabDepth)}
              options={[
                ...GRAB_DEPTHS.map(([n, id]) => ({ value: String(n), label: t(`drop.grabSize.${id}`, { count: n }) })),
                ...(GRAB_DEPTHS.some(([n]) => n === s().general.grabDepth)
                  ? []
                  : [{ value: String(s().general.grabDepth), label: t("drop.px", { count: s().general.grabDepth }) }]),
              ]}
              onChange={(v) => void props.store.update("general", { grabDepth: Number(v) })}
            />
          </Row>
          <Row label={t("drop.gap")} description={t("drop.gapHint")}>
            <Select
              label={t("drop.gap")}
              value={String(s().general.dropGap)}
              options={[...new Set([...DROP_GAPS, s().general.dropGap])]
                .sort((a, b) => a - b)
                .map((n) => ({ value: String(n), label: n === 0 ? t("drop.gapNone") : t("drop.px", { count: n }) }))}
              onChange={(v) => void props.store.update("general", { dropGap: Number(v) })}
            />
          </Row>
        </Show>
      </Group>
      <Group
        title={t("drop.notchTitle")}
        fold="closed"
        summary={t("inUse", { on: String(s().general.notchItems.filter((i) => i.visible).length), total: String(s().general.notchItems.length) })}
        note={(() => {
          const n = t((s().general.notchRecentFirst ?? true) ? "drop.notchNoteRecent" : "drop.notchNote");
          return isFixedMode(mode()) ? n : `${n} ${t("drop.notchOnly")}`;
        })()}
      >
        <Row label={t("drop.notchMax")} description={t(mode() === "island" ? "drop.notchMaxHint" : mode() === "notch" ? "drop.notchMaxNotch" : "drop.notchMaxBoth")}>
          <Segmented<"1" | "2" | "3">
            label={t("drop.notchMax")}
            value={String(Math.min(3, Math.max(1, s().general.notchMax ?? 2))) as "1" | "2" | "3"}
            options={(["1", "2", "3"] as const).map((n) => ({ value: n, label: n }))}
            onChange={(v) => void props.store.update("general", { notchMax: Number(v) })}
          />
        </Row>
        <OrderedList<NotchItemId>
          items={s().general.notchItems}
          t={t}
          label={(id) => t(`drop.notchItem.${id}`)}
          description={(id) => {
            if (id === "battery" && s().device.kind !== "portable") return t("drop.notchItemBatteryDesktop");
            if (id === "weather" && !s().general.today?.place) return t("drop.notchItemWeatherOff");
            if (id === "call" && !s().features.inUse) return t("drop.notchItemCallOff");
            if (id === "download" && !s().features.downloads) return t("drop.notchItemDownloadOff");
            if (id === "phone" && !s().features.phone) return t("drop.notchItemPhoneOff");
            if (id === "steam" && !s().features.steam) return t("drop.notchItemSteamOff");
            if (id === "printer" && !s().features.printer) return t("drop.notchItemPrinterOff");
            if (id === "builds" && !s().general.dev?.builds) return t("drop.notchItemBuildsOff");
            if (id === "servers" && !s().general.dev?.servers) return t("drop.notchItemServersOff");
            if ((id === "meeting" || id === "event") && !(s().general.today?.calendars.length ?? 0)) return t("drop.notchItemMeetingOff");
            return undefined;
          }}
          onChange={(notchItems) => void props.store.update("general", { notchItems })}
        />
        <Row label={t("drop.notchRecent")} description={t("drop.notchRecentHint")} info={info("drop.notchRecentInfo")}>
          <Toggle
            label={t("drop.notchRecent")}
            checked={s().general.notchRecentFirst ?? true}
            onChange={(v) => void props.store.update("general", { notchRecentFirst: v })}
          />
        </Row>
      </Group>
      <Group title={t("drop.shotsTitle")} fold="closed">
        <Row
          label={t("drop.shotAfter")}
          description={s().features.screenshots ? t(`drop.shotAfterHint.${s().general.shotAfter ?? "actions"}`) : t("drop.shotsOff")}
          info={info("drop.shotAfterInfo")}
          disabled={!s().features.screenshots}
        >
          <Segmented<ShotAfter>
            label={t("drop.shotAfter")}
            value={s().general.shotAfter ?? "actions"}
            options={[
              { value: "actions", label: t("drop.shotActions") },
              { value: "files", label: t("drop.shotFiles") },
            ]}
            onChange={(v) => void props.store.update("general", { shotAfter: v })}
          />
        </Row>
        <Row
          label={t("features.record")}
          description={can(s(), "record") ? t("features.recordHint") : t("platform.unavailable")}
          info={can(s(), "record") ? info("features.recordInfo") : undefined}
          disabled={!can(s(), "record")}
        >
          <Toggle
            label={t("features.record")}
            checked={s().features.record && can(s(), "record")}
            disabled={!can(s(), "record")}
            onChange={(v) => void props.store.update("features", { record: v })}
          />
        </Row>
        <Show when={can(s(), "record")}>
          <Row
            label={t("drop.recordMic")}
            description={s().features.record ? t("drop.recordMicHint") : t("drop.recordOff")}
            info={info("drop.recordMicInfo")}
            disabled={!s().features.record}
          >
            <Toggle
              label={t("drop.recordMic")}
              checked={recordMic() && s().features.record}
              disabled={!s().features.record}
              onChange={(v) => void props.store.update("general", { recordMic: v })}
            />
          </Row>
          <Row label={t("drop.recordMicDevice")} description={t("drop.recordMicDeviceHint")} disabled={!s().features.record || !recordMic()}>
            <Select
              label={t("drop.recordMicDevice")}
              value={s().general.recordMicId ?? ""}
              options={micOptions()}
              onChange={(v) => void props.store.update("general", { recordMicId: v })}
            />
          </Row>
        </Show>
      </Group>
      <Group title={t("drop.quickTitle")} fold="closed" note={isFixedMode(mode()) ? t("drop.quickNote") : `${t("drop.quickNote")} ${t("drop.quickOnlyFixed")}`}>
        {(() => {
          const quick = (): QuickAlerts => ({ ...DEFAULT_QUICK, ...s().general.quick });
          const set = (patch: Partial<QuickAlerts>) => void props.store.update("general", { quick: { ...quick(), ...patch } });
          const tryLabel = (label: string) => t("drop.alert.try", { name: t(label) });
          const row = (id: keyof QuickAlerts, label: string, hint: string, sample: string, off: () => boolean = () => false) => (
            <Row label={t(label)} description={off() ? t("drop.quickCopiedOff") : t(hint)}>
              <span class="try-row">
                <TryButton sample={sample} label={tryLabel(label)} />
                <Toggle label={t(label)} checked={quick()[id] && !off()} disabled={off()} onChange={(v) => set({ [id]: v })} />
              </span>
            </Row>
          );
          return (
            <>
              {row("sound", "drop.quickSound", "drop.quickSoundHint", "volume")}
              {/* Windows only: Linux has no volume pop-up of its own to replace. */}
              <Show when={s().platform?.os !== "linux"}>
                <Row
                  label={t("drop.quickReplaceOsd")}
                  description={quick().sound ? t("drop.quickReplaceOsdHint") : t("drop.quickReplaceOsdOff")}
                  info={quick().sound ? info("drop.quickReplaceOsdInfo") : undefined}
                >
                  <Toggle
                    label={t("drop.quickReplaceOsd")}
                    checked={quick().replaceWindowsOsd && quick().sound}
                    disabled={!quick().sound}
                    onChange={(v) => set({ replaceWindowsOsd: v })}
                  />
                </Row>
              </Show>
              {row("bluetooth", "drop.quickBluetooth", "drop.quickBluetoothHint", "bt")}
              {row("outputDevice", "drop.quickOutput", "drop.quickOutputHint", "output")}
              {/* The lock lights can't be read on Wayland (no global keyboard state). */}
              <Row label={t("drop.quickLockKeys")} description={s().platform?.drop === false ? t("drop.quickLockKeysOff") : t("drop.quickLockKeysHint")}>
                <span class="try-row">
                  <TryButton sample="caps" label={tryLabel("drop.quickLockKeys")} />
                  <Toggle label={t("drop.quickLockKeys")} checked={quick().lockKeys} onChange={(v) => set({ lockKeys: v })} />
                </span>
              </Row>
              {row("dnd", "drop.quickDnd", "drop.quickDndHint", "dnd")}
              {row("network", "drop.quickNetwork", "drop.quickNetworkHint", "offline")}
              {row("vpn", "drop.quickVpn", "drop.quickVpnHint", "vpn")}
              <Row
                label={t("drop.quickScreenshot")}
                description={s().general.shotAfter === "files" ? t("drop.quickScreenshotHint") : t("drop.quickScreenshotActions")}
                disabled={s().general.shotAfter !== "files"}
              >
                <span class="try-row">
                  <TryButton sample="shot" label={tryLabel("drop.quickScreenshot")} />
                  <Toggle
                    label={t("drop.quickScreenshot")}
                    checked={quick().screenshot && s().general.shotAfter === "files"}
                    disabled={s().general.shotAfter !== "files"}
                    onChange={(v) => set({ screenshot: v })}
                  />
                </span>
              </Row>
              {row("copied", "drop.quickCopied", "drop.quickCopiedHint", "copied", () => !s().features.clipboard)}
              {/* The camera and microphone dot is a feature of its own (Features
                  lists it too); it shows here, with the rest of the top. */}
              <Row label={t("features.inUse")} description={t("features.inUseHint")} info={info("features.inUseInfo")}>
                <Toggle
                  label={t("features.inUse")}
                  checked={s().features.inUse}
                  onChange={(v) => void props.store.update("features", { inUse: v })}
                />
              </Row>
              {/* During a call, the island's call page: Silenciar, Colgar, Abrir. */}
              <Row
                label={t("drop.callControls")}
                description={t("drop.callControlsHint")}
                disabled={!s().features.inUse}
              >
                <Toggle
                  label={t("drop.callControls")}
                  checked={s().general.callControls !== false}
                  disabled={!s().features.inUse}
                  onChange={(v) => void props.store.update("general", { callControls: v })}
                />
              </Row>
            </>
          );
        })()}
      </Group>
      <IslandAlertsGroups store={props.store} />
      <HowTo title={t("drop.howTitle")}>
        <Show
          when={isFixedMode(mode())}
          fallback={
            <div class="howto">
              <p>{t("drop.how1")}</p>
              <p>{t("drop.how2")}</p>
              <p>{t("drop.how3")}</p>
            </div>
          }
        >
          <div class="howto">
            <p>
              {s().general.notchScreen === "cursor"
                ? t("drop.notchHow1Cursor")
                : s().general.notchScreen === "chosen"
                  ? t("drop.notchHow1Chosen")
                  : t("drop.notchHow1")}
            </p>
            <p>{t("drop.notchHow2")}</p>
            <p>{t("drop.how3")}</p>
          </div>
        </Show>
      </HowTo>
    </Page>
  );
}

/** The drop opened: what a click opens, when it closes, and its pages. */
export function PanelPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Page title={t("panel.title")} subtitle={t("panel.subtitle")}>
      <Group title={t("panel.openTitle")}>
        <Row label={t("drop.tapOpens")} description={t("drop.tapOpensHint")}>
          <Segmented<TapOpens>
            label={t("drop.tapOpens")}
            value={s().general.tapOpens ?? "media"}
            options={[
              { value: "media", label: t("drop.tapMedia") },
              { value: "first", label: t("drop.tapFirst") },
            ]}
            onChange={(v) => void props.store.update("general", { tapOpens: v })}
          />
        </Row>
        <Row label={t("drop.autoClose")} description={t("drop.autoCloseHint")}>
          <Select
            label={t("drop.autoClose")}
            value={String(s().general.autoCloseSecs)}
            options={[...new Set([...AUTO_CLOSE, s().general.autoCloseSecs])]
              .sort((a, b) => a - b)
              .map((n) => ({ value: String(n), label: t("drop.seconds", { count: n }) }))}
            onChange={(v) => void props.store.update("general", { autoCloseSecs: Number(v) })}
          />
        </Row>
      </Group>
      <Group title={t("drop.pagesTitle")} note={t("drop.pagesNote")}>
        <OrderedList<PageId>
          items={s().general.pages}
          t={t}
          label={(id) => t(`drop.page.${id}`)}
          description={(id) => {
            const f = PAGE_FEATURE[id];
            if (id === "sound" && !can(s(), "sound")) return t("drop.pageUnavailable");
            return f && !s().features[f] ? t("drop.pageOff") : undefined;
          }}
          onChange={(pages) => void props.store.update("general", { pages })}
        />
      </Group>
      <WatchingGroup store={props.store} />
    </Page>
  );
}

/** «Te quedaste en…» (Panel): the switch (the same as in Funciones), YouTube
 *  videos or not, and «Borrar historial». Kept on this PC only
 *  (crates/astra-app/src/watching.rs). */
function WatchingGroup(props: { store: P["store"] }): JSX.Element {
  const c = () => props.store.catalog();
  const t = (k: string, a?: Args) => c().t(`settings.panel.${k}`, a);
  const s = () => props.store.snap()!;
  const needsMedia = () => !s().features.media;
  const on = () => s().features.watching && !needsMedia();
  const [confirm, setConfirm] = createSignal(false);
  const [cleared, setCleared] = createSignal(false);
  const clear = async () => {
    if (!confirm()) {
      setConfirm(true);
      return;
    }
    setConfirm(false);
    const r = await watchingBridge.clear();
    if (r.ok || !IS_TAURI) setCleared(true);
  };
  return (
    <Group title={t("watchingTitle")} note={t("watchingNote")}>
      <Row label={t("watching")} description={needsMedia() ? c().t("settings.features.watchingNeedsMedia") : t("watchingHint")} info={needsMedia() ? undefined : t("watchingInfo")} disabled={needsMedia()}>
        <Toggle label={t("watching")} checked={on()} disabled={needsMedia()} onChange={(v) => void props.store.update("features", { watching: v })} />
      </Row>
      <Reveal when={on()}>
        <Row label={t("watchingYoutube")} description={t("watchingYoutubeHint")}>
          <Toggle label={t("watchingYoutube")} checked={s().general.watchingYoutube ?? false} onChange={(v) => void props.store.update("general", { watchingYoutube: v })} />
        </Row>
        <Row label={t("watchingClear")} description={cleared() ? t("watchingCleared") : t("watchingClearHint")}>
          <Button kind="danger" onClick={() => void clear()}>
            {confirm() ? t("watchingClearSure") : t("watchingClearButton")}
          </Button>
        </Row>
      </Reveal>
    </Group>
  );
}

/** One player for the Settings window: each one keeps an audio context open. */
let player: Sounds | null = null;
const settingsSounds = () => (player ??= new Sounds());

const EMPTY_NOTIFICATIONS: NotificationsPayload = { access: "unspecified", items: [], icons: {}, fresh: [], apps: {}, openable: [] };

export function NotificationsPage(props: P): JSX.Element {
  const t = tr(props);
  const info = maybe(props);
  const s = () => props.store.snap()!;
  const [win, setWin] = createSignal<NotificationsPayload>(EMPTY_NOTIFICATIONS);
  const [quiet, setQuiet] = createSignal<string | null>(null);
  const load = async () => {
    // Browser preview (`?notifications`): access granted, as on a PC that allowed it.
    if (!IS_TAURI && new URLSearchParams(location.search).has("notifications")) {
      setWin({ ...EMPTY_NOTIFICATIONS, access: "allowed" });
      return;
    }
    const [n, q] = await Promise.all([notificationsBridge.snapshot(), bridge.quiet()]);
    if (n) setWin(n);
    setQuiet(q ?? null);
  };
  onMount(() => void load());
  // Access is granted in Windows' own window: look again while this page is open.
  const timer = setInterval(() => void load(), 4000);
  onCleanup(() => clearInterval(timer));

  const on = () => s().features.notifications;
  const setFeature = (v: boolean) => {
    void props.store.update("features", { notifications: v });
    if (v) void ask();
  };
  const ask = async () => {
    const a = await notificationsBridge.requestAccess();
    if (a) setWin((w) => ({ ...w, access: a }));
    void load();
  };
  // Apps seen this session plus any muted earlier (named by id if not seen).
  const apps = () => {
    const known = win().apps;
    const ids = [...new Set([...Object.keys(known), ...s().notifications.muted])];
    return ids.map((id) => ({ id, name: known[id] ?? id })).sort((a, b) => a.name.localeCompare(b.name, props.store.catalog().tag));
  };
  const muted = (id: string) => s().notifications.muted.includes(id);
  const setShown = (id: string, shown: boolean) => {
    const rest = s().notifications.muted.filter((m) => m !== id);
    void props.store.update("notifications", { muted: shown ? rest : [...rest, id] });
  };
  // Apps that keep Windows' own banner (to answer or act on it there): those
  // seen this session plus any kept earlier, but the muted ones (a muted app
  // keeps its banner anyway).
  const kept = () => s().notifications.keepWindowsBanner ?? [];
  const keepable = () => {
    const known = win().apps;
    const ids = [...new Set([...Object.keys(known), ...kept()])].filter((id) => !muted(id));
    return ids.map((id) => ({ id, name: known[id] ?? id })).sort((a, b) => a.name.localeCompare(b.name, props.store.catalog().tag));
  };
  const setKept = (id: string, keep: boolean) => {
    const rest = kept().filter((k) => k !== id);
    void props.store.update("notifications", { keepWindowsBanner: keep ? [...rest, id] : rest });
  };
  const access = (): NotificationAccess => win().access;
  const linux = () => s().platform?.os === "linux";

  return (
    <Page title={t("notifications.title")} subtitle={t("notifications.subtitle")}>
      <Group title={t("notifications.quietTitle")} note={t("notifications.quietNote")}>
        <Row label={t("general.dnd")} description={t("general.dndHint")}>
          <Toggle label={t("general.dnd")} checked={s().general.doNotDisturb} onChange={(v) => void props.store.update("general", { doNotDisturb: v })} />
        </Row>
        {/* Linux tells ASTRA nothing about its quiet modes (astra-platform power::quiet): no switch that does nothing. */}
        <Show when={!linux()}>
          <Row
            label={t("notifications.followWindows")}
            description={quiet() ? t(`notifications.quietNow.${quiet()}`) : t("notifications.followWindowsHint")}
          >
            <Toggle
              label={t("notifications.followWindows")}
              checked={s().general.followWindowsQuiet}
              onChange={(v) => void props.store.update("general", { followWindowsQuiet: v })}
            />
          </Row>
        </Show>
      </Group>

      <Group title={t("notifications.fullscreenTitle")}>
        <Row
          label={t("general.fullscreen")}
          description={can(s(), "fullscreen") ? t("general.fullscreenHint") : t("platform.noFullscreen")}
          disabled={!can(s(), "fullscreen")}
        >
          <Toggle
            label={t("general.fullscreen")}
            checked={s().general.hideInFullscreen}
            disabled={!can(s(), "fullscreen")}
            onChange={(v) => void props.store.update("general", { hideInFullscreen: v })}
          />
        </Row>
        <Row
          label={t("system.gameMode")}
          description={can(s(), "fullscreen") ? t("system.gameModeHint") : t("platform.noFullscreen")}
          info={can(s(), "fullscreen") ? info("system.gameModeInfo") : undefined}
          disabled={!can(s(), "fullscreen")}
        >
          <Toggle
            label={t("system.gameMode")}
            checked={s().general.gameMode}
            disabled={!can(s(), "fullscreen")}
            onChange={(v) => void props.store.update("general", { gameMode: v })}
          />
        </Row>
      </Group>

      <Show when={can(s(), "notifications")}>
      <Group title={t("notifications.windowsTitle")} note={t("notifications.windowsNote")}>
        {/* On and off is in Features; here, only what it needs to work. */}
        <Show when={!on()}>
          <Row label={t("features.notifications")} description={t("notifications.windowsOff")}>
            <Button kind="primary" onClick={() => setFeature(true)}>
              {t("features.turnOn")}
            </Button>
          </Row>
        </Show>
        <Show when={on()}>
          <Row label={t("notifications.access")} description={t(`notifications.accessHint.${access()}`)} info={info("notifications.windowsInfo")}>
            <span class="status" data-state={access() === "allowed" ? "on" : access() === "denied" ? "problem" : "off"}>
              {t(`notifications.accessState.${access()}`)}
            </span>
          </Row>
          <Show when={access() !== "allowed" && access() !== "unavailable"}>
            <div class="row row-actions">
              <Show when={access() === "unspecified"}>
                <Button kind="primary" onClick={() => void ask()}>
                  {t("notifications.allow")}
                </Button>
              </Show>
              <Button onClick={() => void notificationsBridge.openPrivacy()}>{t("notifications.openWindows")}</Button>
            </div>
          </Show>
        </Show>
      </Group>

      <Show when={on() && access() === "allowed"}>
        <Group>
          <Row label={t("notifications.arrival")} description={t("notifications.arrivalHint")}>
            <Segmented<Arrival>
              label={t("notifications.arrival")}
              value={s().notifications.arrival ?? "one"}
              options={[
                { value: "one", label: t("notifications.arrivalOne") },
                { value: "list", label: t("notifications.arrivalList") },
                { value: "closed", label: t("notifications.arrivalClosed") },
              ]}
              onChange={(v) => void props.store.update("notifications", { arrival: v })}
            />
          </Row>
        </Group>
        <Group title={t("notifications.otpTitle")}>
          <Row label={t("notifications.otp")} description={t("notifications.otpHint")} info={info("notifications.otpInfo")}>
            <Toggle
              label={t("notifications.otp")}
              checked={s().notifications.otp ?? true}
              onChange={(v) => void props.store.update("notifications", { otp: v })}
            />
          </Row>
          {/* Only Windows' clipboard counts its changes (so a later copy is never wiped). */}
          <Show when={s().platform?.os !== "linux"}>
            <Row label={t("notifications.otpClear")} description={t("notifications.otpClearHint")} disabled={!(s().notifications.otp ?? true)}>
              <Toggle
                label={t("notifications.otpClear")}
                checked={(s().notifications.otpClear ?? true) && (s().notifications.otp ?? true)}
                disabled={!(s().notifications.otp ?? true)}
                onChange={(v) => void props.store.update("notifications", { otpClear: v })}
              />
            </Row>
          </Show>
        </Group>
        <Group title={t("notifications.aiTitle")} note={s().features.chat ? t("notifications.aiNote", { ai: AI_NAMES[s().ai.active] }) : t("notifications.aiNoChat")}>
          <Row
            label={t("notifications.aiSummary")}
            description={t("notifications.aiSummaryHint")}
            info={info("notifications.aiSummaryInfo")}
            disabled={!s().features.chat}
          >
            <Toggle
              label={t("notifications.aiSummary")}
              checked={(s().notifications.aiSummary ?? true) && s().features.chat}
              disabled={!s().features.chat}
              onChange={(v) => void props.store.update("notifications", { aiSummary: v })}
            />
          </Row>
          <Row
            label={t("notifications.summaryOnBack")}
            description={t("notifications.summaryOnBackHint")}
            disabled={!s().features.chat || !(s().notifications.aiSummary ?? true)}
          >
            <Toggle
              label={t("notifications.summaryOnBack")}
              checked={(s().notifications.summaryOnBack ?? false) && (s().notifications.aiSummary ?? true) && s().features.chat}
              disabled={!s().features.chat || !(s().notifications.aiSummary ?? true)}
              onChange={(v) => void props.store.update("notifications", { summaryOnBack: v })}
            />
          </Row>
        </Group>
        <Group title={t("notifications.parcelsTitle")} note={t("notifications.parcelsNote")}>
          <Row label={t("notifications.parcels")} description={t("notifications.parcelsHint")} info={info("notifications.parcelsInfo")}>
            <Toggle
              label={t("notifications.parcels")}
              checked={s().notifications.parcels ?? true}
              onChange={(v) => void props.store.update("notifications", { parcels: v })}
            />
          </Row>
          <Show when={s().notifications.parcels ?? true}>
            <ParcelTracker store={props.store} />
          </Show>
        </Group>
        <Group note={t("notifications.bannersNote")}>
          <Row label={t("notifications.hideBanners")} description={t("notifications.hideBannersHint")} info={info("notifications.hideBannersInfo")}>
            <Toggle
              label={t("notifications.hideBanners")}
              checked={s().notifications.hideWindowsBanners}
              onChange={(v) => void props.store.update("notifications", { hideWindowsBanners: v })}
            />
          </Row>
        </Group>
        <Show when={s().notifications.hideWindowsBanners}>
          <Group title={t("notifications.keepTitle")} fold="closed" note={keepable().length === 0 ? t("notifications.appsNone") : t("notifications.keepNote")}>
            <For each={keepable()}>
              {(a) => (
                <Row label={a.name}>
                  <Toggle label={t("notifications.keepApp", { app: a.name })} checked={kept().includes(a.id)} onChange={(v) => setKept(a.id, v)} />
                </Row>
              )}
            </For>
          </Group>
        </Show>
        <Group title={t("notifications.appsTitle")} fold="closed" note={apps().length === 0 ? t("notifications.appsNone") : t("notifications.appsNote")}>
          <For each={apps()}>
            {(a) => (
              <Row label={a.name}>
                <Toggle label={t("notifications.showApp", { app: a.name })} checked={!muted(a.id)} onChange={(v) => setShown(a.id, v)} />
              </Row>
            )}
          </For>
        </Group>
      </Show>
      </Show>

      <Group>
        {/* The short alerts at the top (volume, Bluetooth…) live with the rest of the top. */}
        <Row label={t("drop.quickTitle")} description={t("notifications.quickLinkHint")}>
          <Button onClick={() => goToPage("drop")}>{t("notifications.quickLinkOpen")}</Button>
        </Row>
      </Group>
    </Page>
  );
}


/** «Seguir un envío»: a tracking number pasted opens its carrier's own page
 *  (Rust reads whose it may be; nothing is looked up anywhere). */
function ParcelTracker(props: { store: P["store"] }): JSX.Element {
  const c = () => props.store.catalog();
  const t = (k: string, a?: Record<string, string | number>) => c().t(`settings.notifications.${k}`, a);
  const [text, setText] = createSignal("");
  const [found, setFound] = createSignal<Tracking | null>(null);
  const [failed, setFailed] = createSignal(false);
  let asked = 0;
  const read = (v: string) => {
    setText(v);
    setFailed(false);
    const n = ++asked;
    if (v.trim().length < 8) return setFound(null);
    void parcelsBridge.detect(v).then((r) => n === asked && setFound(r));
  };
  const open = async (carrier: Tracking["carriers"][number], number: string) => {
    const r = await parcelsBridge.track(carrier, number);
    setFailed(!r.ok);
  };
  return (
    <>
      <Row label={t("parcelsTrack")} description={t("parcelsTrackHint")}>
        <input
          class="field parcel-field"
          type="text"
          maxLength={40}
          spellcheck={false}
          placeholder={t("parcelsTrackPlaceholder")}
          aria-label={t("parcelsTrack")}
          value={text()}
          onInput={(e) => read(e.currentTarget.value)}
        />
      </Row>
      <Show when={text().trim().length >= 8}>
        <div class="row row-actions parcel-carriers">
          <Show when={found()} fallback={<span class="parcel-note">{t("parcelsTrackUnknown")}</span>}>
            {(f) => (
              <For each={f().carriers}>
                {(carrier, i) => (
                  <Button kind={i() === 0 ? "primary" : undefined} onClick={() => void open(carrier, f().number)}>
                    {t("parcelsTrackOpen", { carrier: c().t(`parcels.carrier.${carrier}`) })}
                  </Button>
                )}
              </For>
            )}
          </Show>
          <Show when={failed()}>
            <span class="parcel-note">{t("parcelsTrackFailed")}</span>
          </Show>
        </div>
      </Show>
    </>
  );
}

/** ASTRA's own sounds: on or off, how loud, and which ones. */
export function SoundsPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const sounds = settingsSounds();
  const test = (cue: Cue = "notification") => {
    sounds.enabled = true;
    sounds.volume = s().general.soundVolume;
    sounds.play(cue);
  };
  // The user's own sound for an event: played when it has one (and they are on).
  const customOn = () => s().general.customSoundsOn !== false;
  const fileOf = (id: SoundEvent) => s().general.customSounds?.[id];
  const listen = async (id: SoundEvent, cue: Cue) => {
    const file = customOn() ? fileOf(id) : undefined;
    sounds.enabled = true;
    sounds.volume = s().general.soundVolume;
    if (file && (await sounds.playFile(file, () => customSoundBridge.read(id)))) return;
    sounds.play(cue);
  };
  const [why, setWhy] = createSignal<{ id: SoundEvent; code: string } | null>(null);
  const pick = async (id: SoundEvent) => {
    setWhy(null);
    const r = await customSoundBridge.pick(id);
    if (!r.ok) setWhy({ id, code: r.error });
    else if (r.value) void listen(id, "notification");
  };
  return (
    <Page title={t("sounds.title")} subtitle={t("sounds.subtitle")}>
      <Group title={t("notifications.soundsTitle")}>
        <Row label={t("notifications.sounds")} description={t("notifications.soundsHint")}>
          <Toggle label={t("notifications.sounds")} checked={s().general.sounds} onChange={(v) => void props.store.update("general", { sounds: v })} />
        </Row>
        <Row label={t("sounds.custom")} description={t("sounds.customHint")} info={t("sounds.customInfo")} disabled={!s().general.sounds}>
          <Toggle label={t("sounds.custom")} checked={customOn()} disabled={!s().general.sounds} onChange={(v) => void props.store.update("general", { customSoundsOn: v })} />
        </Row>
        <Row label={t("notifications.volume")} disabled={!s().general.sounds}>
          <Slider
            label={t("notifications.volume")}
            value={s().general.soundVolume}
            min={0}
            max={100}
            step={5}
            disabled={!s().general.sounds}
            format={(v) => props.store.catalog().percent(v)}
            onCommit={(v) => void props.store.update("general", { soundVolume: v })}
          />
          <span class="row-gap" />
          <Button disabled={!s().general.sounds || s().general.soundVolume === 0} onClick={() => test()}>
            {t("notifications.test")}
          </Button>
        </Row>
      </Group>

      <Group title={t("notifications.whatTitle")} note={t("notifications.whatNote")}>
        <For each={SOUND_EVENTS.filter((e) => e.id !== "notification" || can(s(), "notifications"))}>
          {(e) => {
            const muted = () => (s().general.mutedSounds ?? []).includes(e.id);
            const setOn = (on: boolean) => {
              const rest = (s().general.mutedSounds ?? []).filter((m) => m !== e.id);
              void props.store.update("general", { mutedSounds: on ? rest : [...rest, e.id] });
            };
            return (
              <Row
                label={t(`notifications.what.${e.id}`)}
                description={
                  why()?.id === e.id
                    ? t(`sounds.error.${why()!.code}`)
                    : fileOf(e.id) && customOn()
                      ? t("sounds.yours")
                      : undefined
                }
                disabled={!s().general.sounds}
              >
                <Show when={customOn()}>
                  <span class="sound-custom" data-error={why()?.id === e.id ? "" : undefined}>
                    <Show when={fileOf(e.id)}>
                      <button class="sound-reset" disabled={!s().general.sounds} onClick={() => void customSoundBridge.reset(e.id).then(() => setWhy(null))}>
                        {t("sounds.reset")}
                      </button>
                    </Show>
                    <button class="sound-pick" disabled={!s().general.sounds} onClick={() => void pick(e.id)}>
                      {t("sounds.pick")}
                    </button>
                  </span>
                  <span class="row-gap" />
                </Show>
                <button
                  class="sound-play"
                  aria-label={t("notifications.listen", { what: t(`notifications.what.${e.id}`) })}
                  title={t("notifications.listen", { what: t(`notifications.what.${e.id}`) })}
                  disabled={!s().general.sounds || s().general.soundVolume === 0}
                  onClick={() => void listen(e.id, e.cue)}
                >
                  <svg viewBox="0 0 24 24" aria-hidden="true">
                    <path d="M8 5.5v13l10.5-6.5z" />
                  </svg>
                </button>
                <span class="row-gap" />
                <Toggle label={t(`notifications.what.${e.id}`)} checked={!muted()} disabled={!s().general.sounds} onChange={setOn} />
              </Row>
            );
          }}
        </For>
      </Group>
    </Page>
  );
}


const AGENT_TOOLS: AgentTool[] = ["claude", "codex", "cursor"];

/** One agent's hooks: whether they are in its settings, and connect / update /
 *  disconnect through a diff the user confirms. */
function HooksSection(props: P & { tool: AgentTool }): JSX.Element {
  const t = tr(props);
  const tool = props.tool;
  // The agent's name and its settings file, for messages that name them.
  const named = () => ({ name: t(`claude.tool.${tool}`), file: (status()?.settingsPath ?? "").split(/[\\/]/).pop() || "settings.json" });
  const [status, { refetch }] = createResource(async () => {
    if (!IS_TAURI) return null;
    const r = await settingsBridge.hooksStatus(tool);
    return r.ok ? r.value : null;
  });
  const [preview, setPreview] = createSignal<HookPreview | null>(null);
  const [message, setMessage] = createSignal<{ kind: "ok" | "error"; text: string } | null>(null);
  const [busy, setBusy] = createSignal(false);

  const plan = async (install: boolean) => {
    setMessage(null);
    const r = await settingsBridge.hooksPreview(tool, install);
    if (r.ok) setPreview(r.value);
    else if (r.error !== NOT_IN_ASTRA) setMessage({ kind: "error", text: t("claude.unreadable", named()) });
  };

  const apply = async () => {
    const p = preview();
    if (!p) return;
    setBusy(true);
    const r = await settingsBridge.hooksApply(tool, p.install, p.fingerprint);
    setBusy(false);
    setPreview(null);
    if (r.ok) {
      const done = r.value ? t("claude.doneBackup", { path: r.value }) : t("claude.done");
      setMessage({ kind: "ok", text: tool === "codex" && p.install ? `${done} ${t("claude.codexTrust")}` : done });
    } else setMessage({ kind: "error", text: r.error === "changed" ? t("claude.changed") : t("claude.writeFailed", named()) });
    void refetch();
  };

  const state = () => {
    const st = status();
    if (!st) return "unknown";
    if (st.problem) return "problem";
    if (!st.installed) return "off";
    return st.current ? "on" : "stale";
  };

  return (
    <>
      <Group title={t(`claude.tool.${tool}`)} note={t(`claude.toolNote.${tool}`)}>
        <Row label={t("claude.connection")} description={status()?.settingsPath}>
          <span class="status" data-state={state()}>
            {t(`claude.state.${state()}`)}
          </span>
        </Row>
        <Show when={tool === "claude"}>
          <Row label={t("claude.relay")} description={status()?.hookPath}>
            <span class="status" data-state={status()?.hookReady ? "on" : "problem"}>
              {status()?.hookReady ? t("claude.relayReady") : t("claude.relayMissing")}
            </span>
          </Row>
        </Show>
        <Show when={status()?.problem}>
          <div class="row-message" data-kind="error">
            {t("claude.unreadable", named())}
            <code class="row-detail">{status()!.problem}</code>
          </div>
        </Show>
        <div class="row row-actions">
          <Show
            when={state() === "on"}
            fallback={
              <Button kind="primary" disabled={!status() || !!status()?.problem || !status()?.hookReady} onClick={() => void plan(true)}>
                {state() === "stale" ? t("claude.update") : t("claude.connect", named())}
              </Button>
            }
          >
            <Button kind="danger" onClick={() => void plan(false)}>
              {t("claude.disconnect")}
            </Button>
          </Show>
        </div>
      </Group>

      <Show when={preview()}>
        {(p) => (
          <Group title={p().install ? t("claude.previewInstall", named()) : t("claude.previewRemove")} note={t("claude.backupNote", { path: p().backup })}>
            <pre class="diff">
              <For each={p().diff.split("\n").filter((l) => l.length > 0)}>
                {(line) => <span data-kind={line[0] === "+" ? "add" : line[0] === "-" ? "del" : "ctx"}>{line + "\n"}</span>}
              </For>
            </pre>
            <div class="row row-actions">
              <Button onClick={() => setPreview(null)}>{t("claude.cancel")}</Button>
              <Button kind="primary" disabled={busy() || !p().changed} onClick={() => void apply()}>
                {t("claude.apply")}
              </Button>
            </div>
          </Group>
        )}
      </Show>

      <Show when={message()}>
        {(m) => (
          <div class="banner" data-kind={m().kind}>
            {m().text}
          </div>
        )}
      </Show>
    </>
  );
}

/** Coding agents: Claude Code, Codex and Cursor, each with its own hooks. */
export function ClaudeCodePage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Page title={t("claude.title")} subtitle={t("claude.subtitle")}>
      <FeatureOff store={props.store} feature="agents" />
      <For each={AGENT_TOOLS}>{(tool) => <HooksSection store={props.store} tool={tool} />}</For>
      <Group title={t("claude.alertsTitle")} note={t("notifications.approvalNote")}>
        <Row label={t("notifications.agentFinished")} description={t("notifications.agentFinishedHint")}>
          <Toggle
            label={t("notifications.agentFinished")}
            checked={s().general.announceAgentFinished}
            onChange={(v) => void props.store.update("general", { announceAgentFinished: v })}
          />
        </Row>
      </Group>
      <DevGroup store={props.store} />
      <HowTo title={t("claude.howTitle")}>
        <div class="howto">
          <p>{t("claude.how1")}</p>
          <p>{t("claude.how2")}</p>
          <p>{t("claude.how3")}</p>
          <p>{t("claude.how4")}</p>
        </div>
      </HowTo>
    </Page>
  );
}

/** One AI in Settings: on/off, its place in the order, its key or server,
 *  and its model (listed live from the provider). */
function AiProviderGroup(
  props: P & { id: AiProviderId; index: number; count: number; move: (from: number, to: number) => void; found: Accessor<ConnectFound | null> },
): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const setting = () => s().ai.providers.find((p) => p.id === props.id)!;
  const local = isLocal(props.id);
  const claude = props.id === "anthropic";
  const keyStored = () => s().aiKeys[props.id] === true;
  const [models, setModels] = createSignal<string[]>([]);
  const [loading, setLoading] = createSignal(false);
  const [note, setNote] = createSignal<{ kind: "ok" | "error"; text: string } | null>(null);
  const [url, setUrl] = createSignal(setting().url);

  const patch = (change: Partial<AiProviderSetting>) => {
    const providers = s().ai.providers.map((p) => (p.id === props.id ? { ...p, ...change } : p));
    void props.store.update("ai", { providers });
  };
  const loadModels = async () => {
    setLoading(true);
    setNote(null);
    const r = await settingsBridge.aiModels(props.id);
    setLoading(false);
    if (r.ok) {
      setModels(r.value);
      if (r.value.length === 0) setNote({ kind: "error", text: t("ai.noModels") });
    } else if (r.error !== NOT_IN_ASTRA) setNote({ kind: "error", text: t(`ai.reach.${props.store.catalog().has(`settings.ai.reach.${r.error}`) ? r.error : "generic"}`) });
  };
  const saveKey = async (value: string) => {
    const r = claude ? await settingsBridge.aiKeySet(value) : await settingsBridge.aiProviderKeySet(props.id, value);
    if (r.ok) setNote({ kind: "ok", text: r.value ? t("ai.saved") : t("ai.removed") });
    else if (r.error !== NOT_IN_ASTRA) setNote({ kind: "error", text: r.error === "invalid" ? t("ai.invalid") : props.store.describe(r.error) });
    await props.store.refresh();
  };
  const modelOptions = () => {
    const current = setting().model;
    let list = models().includes(current) || !current ? models() : [current, ...models()];
    // OpenRouter: its free models first, and said so.
    if (props.id === "openrouter") list = [...list.filter(isFree), ...list.filter((m) => !isFree(m))];
    return [
      { value: "", label: t("ai.pickModel") },
      ...list.map((m) => ({ value: m, label: isFree(m) ? `${m} · ${t("ai.free")}` : m })),
    ];
  };
  const state = () => {
    if (local) return { on: setting().enabled, text: setting().url };
    return { on: keyStored(), text: keyStored() ? t("ai.stored") : t("ai.none") };
  };

  return (
    <Group
      title={`${props.index + 1}. ${AI_NAMES[props.id]}${s().ai.active === props.id ? ` · ${t("ai.activeTag")}` : ""}`}
      note={t(`ai.about.${props.id}`)}
    >
      <Row label={t("ai.use", { name: AI_NAMES[props.id] })} description={state().text}>
        <span class="row-gap" />
        <Button label={t("ai.moveUp")} disabled={props.index === 0} onClick={() => props.move(props.index, props.index - 1)}>
          <span aria-hidden="true">↑</span>
        </Button>
        <Button label={t("ai.moveDown")} disabled={props.index === props.count - 1} onClick={() => props.move(props.index, props.index + 1)}>
          <span aria-hidden="true">↓</span>
        </Button>
        <span class="row-gap" />
        <Toggle
          label={t("ai.use", { name: AI_NAMES[props.id] })}
          checked={setting().enabled}
          disabled={s().ai.active === props.id}
          onChange={(v) => patch({ enabled: v })}
        />
      </Row>
      <Show when={setting().enabled}>
        <Show when={!local && !keyStored()}>
          <ConnectRow
            store={props.store}
            account={props.id as AccountId}
            name={AI_NAMES[props.id]}
            found={props.found}
            onConnected={() => props.store.refresh()}
          />
        </Show>
        <Show when={!local}>
          <SecretField
            t={t}
            placeholder={t(`ai.keyHint.${props.id}`)}
            present={keyStored()}
            onSave={(v) => saveKey(v)}
          />
        </Show>
        <Show when={local}>
          <div class="row">
            <input
              class="field"
              type="url"
              spellcheck={false}
              aria-label={t("ai.server")}
              placeholder={setting().url}
              value={url()}
              onInput={(e) => setUrl(e.currentTarget.value)}
              onKeyDown={(e) => e.key === "Enter" && patch({ url: url() })}
            />
            <Button disabled={url().trim() === setting().url} onClick={() => patch({ url: url() })}>
              {t("ai.save")}
            </Button>
          </div>
        </Show>
        <Show
          when={!claude}
          fallback={
            <Row label={t("ai.model")} description={t("ai.modelHint")}>
              <Select
                label={t("ai.model")}
                value={s().ai.model}
                options={s().models.map((m) => ({ value: m.tag, label: m.name }))}
                onChange={(v) => void props.store.update("ai", { model: v })}
              />
            </Row>
          }
        >
          <Row label={t("ai.model")} description={setting().model ? undefined : t("ai.modelMissing")}>
            <Show
              when={models().length > 0}
              fallback={
                <input
                  class="field field-model"
                  spellcheck={false}
                  aria-label={t("ai.model")}
                  placeholder={t("ai.modelPlaceholder")}
                  value={setting().model}
                  onChange={(e) => patch({ model: e.currentTarget.value })}
                />
              }
            >
              <Select label={t("ai.model")} value={setting().model} options={modelOptions()} onChange={(v) => patch({ model: v })} />
            </Show>
            <span class="row-gap" />
            <Button disabled={loading() || (!local && !keyStored())} onClick={() => void loadModels()}>
              {loading() ? t("ai.loading") : t("ai.loadModels")}
            </Button>
          </Row>
        </Show>
        <Show when={claude}>
          <Row label={t("ai.webSearch")} description={t("ai.webSearchHint")}>
            <Toggle label={t("ai.webSearch")} checked={s().ai.webSearch} onChange={(v) => void props.store.update("ai", { webSearch: v })} />
          </Row>
        </Show>
        <Show when={note()}>
          {(n) => (
            <div class="row-message" data-kind={n().kind}>
              {n().text}
            </div>
          )}
        </Show>
      </Show>
    </Group>
  );
}

export function AiPage(props: P): JSX.Element {
  const t = tr(props);
  const info = maybe(props);
  const s = () => props.store.snap()!;
  const ids = () => s().ai.providers.map((p) => p.id);
  const move = (from: number, to: number) =>
    keepingFocus(() => {
      const list = [...s().ai.providers];
      const [item] = list.splice(from, 1);
      list.splice(to, 0, item);
      void props.store.update("ai", { providers: list });
    });
  const usable = () => s().ai.providers.filter((p) => p.enabled);
  const enable = (id: AiProviderId) =>
    props.store.update("ai", { providers: s().ai.providers.map((p) => (p.id === id ? { ...p, enabled: true } : p)) });

  // Already on this PC: keys in environment variables, Ollama or LM Studio running.
  const found = useFound();
  const [running, setRunning] = createSignal<AiProviderId[]>([]);
  onMount(() => {
    for (const p of s().ai.providers) {
      if (!isLocal(p.id) || p.enabled) continue;
      void settingsBridge.aiModels(p.id).then((r) => r.ok && setRunning((l) => [...l, p.id]));
    }
  });
  const foundItems = (): FoundItem[] => [
    ...(found()?.env ?? [])
      .filter((e) => e.account in AI_NAMES && !s().aiKeys[e.account])
      .map((e) => {
        const id = e.account as AiProviderId;
        return {
          key: `env-${id}`,
          text: t("connect.foundEnv", { name: AI_NAMES[id], var: e.var, hint: e.hint }),
          use: async () => {
            const error = await importFound(props.store, e.account, AI_NAMES[id], "env");
            if (!error) await enable(id);
            await props.store.refresh();
            return error;
          },
        };
      }),
    ...running()
      .filter((id) => !s().ai.providers.find((p) => p.id === id)?.enabled)
      .map((id) => ({
        key: `local-${id}`,
        text: t("connect.foundLocal", { name: AI_NAMES[id] }),
        use: async () => {
          await enable(id);
          return null;
        },
      })),
  ];
  const keepOptions = () => {
    const now = s().ai.keepChatMinutes;
    const list = KEEP_CHAT_MINUTES.includes(now) ? KEEP_CHAT_MINUTES : [...KEEP_CHAT_MINUTES.slice(0, -1), now, 0].sort((a, b) => (a || Infinity) - (b || Infinity));
    return list.map((m) => ({ value: String(m), label: keepLabel((k, a) => props.store.catalog().t(k, a), m) }));
  };

  return (
    <Page title={t("ai.title")} subtitle={t("ai.subtitle")}>
      <FeatureOff store={props.store} feature="chat" />
      <FoundOnThisPc store={props.store} items={foundItems()} />
      <Group>
        <Row label={t("ai.active")} description={t("ai.activeHint")}>
          <Select
            label={t("ai.active")}
            value={s().ai.active}
            options={usable().map((p) => ({ value: p.id, label: AI_NAMES[p.id] }))}
            onChange={(v) => void props.store.update("ai", { active: v as AiProviderId })}
          />
        </Row>
        <Row label={t("ai.fallback")} description={t("ai.fallbackHint")} info={info("ai.fallbackInfo")}>
          <Toggle label={t("ai.fallback")} checked={s().ai.fallback} onChange={(v) => void props.store.update("ai", { fallback: v })} />
        </Row>
      </Group>
      <Group title={t("ai.chatTitle")}>
        <Row label={t("ai.keep")} description={t("ai.keepHint")} info={info("ai.keepInfo")}>
          <Select
            label={t("ai.keep")}
            value={String(s().ai.keepChatMinutes)}
            options={keepOptions()}
            onChange={(v) => void props.store.update("ai", { keepChatMinutes: Number(v) })}
          />
        </Row>
      </Group>
      <ActionsGroup store={props.store} />
      <For each={ids()}>
        {(id, i) => <AiProviderGroup store={props.store} id={id} index={i()} count={ids().length} move={move} found={found} />}
      </For>
      <Group title={t("ai.sentTitle")} fold="closed">
        <div class="howto">
          <p>{t("ai.sent1")}</p>
          <p>{t("ai.sent2")}</p>
          <p>{t("ai.sent3")}</p>
          <p>{t("ai.sent4")}</p>
        </div>
      </Group>
    </Page>
  );
}

/** What the chat may do on the computer, and whether it asks first (ADR 0014). */
function ActionsGroup(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const actions = () => s().ai.actions ?? { enabled: true, policies: {} };
  const possible = () => ACTION_KINDS.filter((k) => (s().actions ?? ACTION_KINDS).includes(k));
  const policy = (k: ActionKind): ActionPolicy => actions().policies[k] ?? "ask";
  const set = (k: ActionKind, p: ActionPolicy) =>
    void props.store.update("ai", { actions: { ...actions(), policies: { ...actions().policies, [k]: p } } });
  const always = () => possible().filter((k) => policy(k) === "always");
  return (
    <>
      <Group title={t("ai.actionsTitle")} fold="closed" note={t("ai.actionsNote")}>
        <Row label={t("ai.actions")} description={t("ai.actionsHint")}>
          <Toggle
            label={t("ai.actions")}
            checked={actions().enabled}
            onChange={(v) => void props.store.update("ai", { actions: { ...actions(), enabled: v } })}
          />
        </Row>
        <Show when={actions().enabled}>
          <For each={possible()}>
            {(k) => (
              <Row label={t(`ai.action.${k}`)} description={t(`ai.actionHint.${k}`)}>
                <Segmented
                  label={t(`ai.action.${k}`)}
                  value={policy(k)}
                  options={[
                    { value: "ask", label: t("ai.policy.ask") },
                    { value: "always", label: t("ai.policy.always") },
                    { value: "never", label: t("ai.policy.never") },
                  ]}
                  onChange={(v) => set(k, v)}
                />
              </Row>
            )}
          </For>
          <Show when={always().length > 0}>
            <Row label={t("ai.policy.resetLabel")} description={t("ai.policy.resetHint", { list: props.store.catalog().list(always().map((k) => t(`ai.action.${k}`))) })}>
              <Button
                onClick={() =>
                  void props.store.update("ai", {
                    actions: {
                      ...actions(),
                      policies: Object.fromEntries(Object.entries(actions().policies).filter(([, v]) => v !== "always")),
                    },
                  })
                }
              >
                {t("ai.policy.reset")}
              </Button>
            </Row>
          </Show>
        </Show>
      </Group>
    </>
  );
}

const PROVIDERS: { id: ProviderId; name: string }[] = [
  { id: "stripe", name: "Stripe" },
  { id: "vercel", name: "Vercel" },
  { id: "github", name: "GitHub" },
  { id: "calcom", name: "Cal.com" },
  { id: "n8n", name: "n8n" },
  { id: "resend", name: "Resend" },
  { id: "notion", name: "Notion" },
];

export function IntegrationsPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const [error, setError] = createSignal<string | null>(null);
  const enabled = (id: ProviderId) => s().integrations.enabled.includes(id);
  const toggle = (id: ProviderId, on: boolean) => {
    const list = s().integrations.enabled.filter((x) => x !== id);
    void props.store.update("integrations", { enabled: on ? [...list, id] : list });
  };
  const found = useFound();
  const name = (id: ProviderId) => PROVIDERS.find((p) => p.id === id)?.name ?? id;
  const foundItems = (): FoundItem[] => {
    const take = (id: ProviderId, source: "env" | "gh") => async () => {
      const error = await importFound(props.store, id, name(id), source);
      if (!error && !enabled(id)) toggle(id, true);
      await props.store.refresh();
      return error;
    };
    const items: FoundItem[] = (found()?.env ?? [])
      .filter((e) => PROVIDERS.some((p) => p.id === e.account) && !s().integrationKeys[e.account as ProviderId])
      .map((e) => ({
        key: `env-${e.account}`,
        text: t("connect.foundEnv", { name: name(e.account as ProviderId), var: e.var, hint: e.hint }),
        use: take(e.account as ProviderId, "env"),
      }));
    if (found()?.gh && !s().integrationKeys.github && !items.some((i) => i.key === "env-github")) {
      items.push({ key: "gh", text: t("connect.foundGh"), use: take("github", "gh") });
    }
    return items;
  };
  const saveKey = async (id: ProviderId | "n8n-url", v: string) => {
    const r = await settingsBridge.integrationKeySet(id, v);
    setError(r.ok || r.error === NOT_IN_ASTRA ? null : r.error === "bad-url" ? t("integrations.badUrl") : props.store.describe(r.error));
    await props.store.refresh();
  };
  return (
    <Page title={t("integrations.title")} subtitle={t("integrations.subtitle")}>
      <FeatureOff store={props.store} feature="integrations" />
      <FoundOnThisPc store={props.store} items={foundItems()} />
      <Group note={t("integrations.keysNote")}>
        <Row label={t("integrations.announce")} description={t("integrations.announceHint")}>
          <Toggle
            label={t("integrations.announce")}
            checked={s().integrations.announce}
            onChange={(v) => void props.store.update("integrations", { announce: v })}
          />
        </Row>
      </Group>
      <Show when={error()}>
        <div class="banner" data-kind="error">
          {error()}
        </div>
      </Show>
      <LiveGroups store={props.store} />
      <h2 class="group-title live-cards-title">{t("integrations.cardsTitle")}</h2>
      <For each={PROVIDERS}>
        {(p) => (
          <Group>
            <Row label={p.name} description={t(`integrations.about.${p.id}`)}>
              <span class="status" data-state={s().integrationKeys[p.id] ? "on" : "off"}>
                {s().integrationKeys[p.id] ? t("integrations.keyStored") : t("integrations.noKey")}
              </span>
              <span class="row-gap" />
              <Toggle label={p.name} checked={enabled(p.id)} onChange={(v) => toggle(p.id, v)} />
            </Row>
            <Show when={enabled(p.id)}>
              <Show when={p.id === "n8n"}>
                <SecretField
                  t={t}
                  plain
                  placeholder="https://n8n.example.com"
                  present={s().n8nUrlPresent}
                  onSave={(v) => saveKey("n8n-url", v)}
                />
              </Show>
              <Show when={!s().integrationKeys[p.id]}>
                <ConnectRow store={props.store} account={p.id} name={p.name} found={found} onConnected={() => props.store.refresh()} />
              </Show>
              <SecretField t={t} placeholder={t(`integrations.keyHint.${p.id}`)} present={s().integrationKeys[p.id]} onSave={(v) => saveKey(p.id, v)} />
            </Show>
          </Group>
        )}
      </For>
    </Page>
  );
}

/** Minutes before an event for its notice (0: none). */
const REMIND_OPTIONS = [0, 5, 10, 15, 30];

/** "Sevilla, Andalucía, España", without repeats ("Madrid, Madrid"). */
export function placeLabel(p: Place): string {
  const parts = [p.name, p.admin, p.country].filter((x): x is string => !!x);
  return parts.filter((x, i) => parts.indexOf(x) === i).join(", ");
}

/** The Today page of the drop: the city for the weather and up to three
 *  calendars. A calendar link is a secret: it goes to Rust, which checks it
 *  and keeps it in the system's secret store; the page only gets a name back. */
export function TodayPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const today = () => s().general.today;
  const save = (patch: Partial<TodayConfig>) => void props.store.update("general", { today: { ...today(), ...patch } });
  const why = (code: string) => ((TODAY_ERRORS as readonly string[]).includes(code) ? t(`today.error.${code}`) : props.store.describe(code));

  // The city.
  const [query, setQuery] = createSignal("");
  const [found, setFound] = createSignal<Place[] | null>(null);
  const [searching, setSearching] = createSignal(false);
  const [placeError, setPlaceError] = createSignal<string | null>(null);
  const search = async () => {
    const q = query().trim();
    if (q.length < 2 || searching()) return;
    setSearching(true);
    const r = await todayBridge.searchPlace(q);
    setSearching(false);
    setFound(r.ok ? r.value : null);
    setPlaceError(r.ok || r.error === NOT_IN_ASTRA ? null : why(r.error));
  };
  const choose = (p: Place) => {
    save({ place: p });
    setFound(null);
    setQuery("");
  };

  // The calendars.
  const [link, setLink] = createSignal("");
  const [adding, setAdding] = createSignal(false);
  const [calError, setCalError] = createSignal<string | null>(null);
  const [added, setAdded] = createSignal<string | null>(null);
  // What the last reading said, for a calendar that stopped working.
  const [status, { refetch }] = createResource(() => todayBridge.snapshot());
  const slot = () => [1, 2, 3].find((n) => !today().calendars.some((c) => c.slot === n)) ?? null;
  const add = async () => {
    const free = slot();
    if (free === null || !link().trim() || adding()) return;
    setAdding(true);
    setCalError(null);
    setAdded(null);
    const r = await todayBridge.addCalendar(free, link());
    setAdding(false);
    if (r.ok) {
      setLink("");
      setAdded(t("today.added", { name: r.value.name, count: r.value.upcoming }));
      await props.store.refresh();
      window.setTimeout(() => void refetch(), 4000);
    } else if (r.error !== NOT_IN_ASTRA) {
      setCalError(why(r.error));
    }
  };
  const remove = async (n: number) => {
    setAdded(null);
    setCalError(null);
    await todayBridge.removeCalendar(n);
    await props.store.refresh();
    window.setTimeout(() => void refetch(), 2000);
  };
  const lastError = () => {
    const e = status()?.calendarError;
    return e && (today().calendars.length > 0 || today().icloud?.on) && !calError() && !added() ? why(e) : null;
  };

  return (
    <Page title={t("today.title")} subtitle={t("today.subtitle")}>
      <Group title={t("today.weather")} note={t("today.weatherNote")}>
        <Show
          when={today().place}
          fallback={<Row label={t("today.city")} description={t("today.cityNone")} />}
        >
          {(p) => (
            <Row label={t("today.city")} description={placeLabel(p())}>
              <Button kind="danger" onClick={() => save({ place: null })}>
                {t("today.remove")}
              </Button>
            </Row>
          )}
        </Show>
        <div class="row">
          <input
            class="field"
            type="search"
            autocomplete="off"
            spellcheck={false}
            maxLength={80}
            placeholder={t("today.cityPlaceholder")}
            aria-label={t("today.city")}
            value={query()}
            onInput={(e) => setQuery(e.currentTarget.value)}
            onKeyDown={(e) => e.key === "Enter" && void search()}
          />
          <Button kind="primary" disabled={query().trim().length < 2 || searching()} onClick={() => void search()}>
            {searching() ? t("today.searching") : t("today.search")}
          </Button>
        </div>
        <Show when={found()}>
          {(list) => (
            <Show when={list().length > 0} fallback={<Row label={t("today.noPlaces")} />}>
              <For each={list()}>
                {(p) => (
                  <Row label={p.name} description={placeLabel(p).slice(p.name.length + 2) || undefined}>
                    <Button onClick={() => choose(p)}>{t("today.choose")}</Button>
                  </Row>
                )}
              </For>
            </Show>
          )}
        </Show>
        <Row label={t("today.units")}>
          <Segmented
            label={t("today.units")}
            value={today().fahrenheit ? "f" : "c"}
            options={[
              { value: "c", label: "°C" },
              { value: "f", label: "°F" },
            ]}
            onChange={(v) => save({ fahrenheit: v === "f" })}
          />
        </Row>
      </Group>
      <Show when={placeError()}>
        <div class="banner" data-kind="error">
          {placeError()}
        </div>
      </Show>
      <Group title={t("today.calendars")} note={t("today.calendarsNote")}>
        <For each={today().calendars}>
          {(c) => (
            <Row label={c.name} description={t("today.linkStored")}>
              <Button kind="danger" onClick={() => void remove(c.slot)}>
                {t("today.remove")}
              </Button>
            </Row>
          )}
        </For>
        <Show
          when={slot() !== null}
          fallback={<Row label={t("today.full")} />}
        >
          <Row label={t("today.addCalendar")} description={t("today.addHint")} />
          <div class="row">
            <input
              class="field"
              type="password"
              autocomplete="off"
              spellcheck={false}
              placeholder={t("today.linkPlaceholder")}
              aria-label={t("today.addCalendar")}
              value={link()}
              onInput={(e) => setLink(e.currentTarget.value)}
              onKeyDown={(e) => e.key === "Enter" && void add()}
            />
            <Button kind="primary" disabled={!link().trim() || adding()} onClick={() => void add()}>
              {adding() ? t("today.checking") : t("today.add")}
            </Button>
          </div>
        </Show>
        <IcloudTodayRow store={props.store} />
        <Row label={t("today.remind")} description={t("today.remindHint")}>
          <Select
            label={t("today.remind")}
            value={String(today().remindMinutes)}
            options={withCurrent(REMIND_OPTIONS, today().remindMinutes).map((m) => ({ value: String(m), label: m === 0 ? t("today.remindNone") : t("today.remindBefore", { count: m }) }))}
            onChange={(v) => save({ remindMinutes: Number(v) })}
          />
        </Row>
      </Group>
      <Show when={calError() ?? lastError()}>
        {(e) => (
          <div class="banner" data-kind="error">
            {e()}
          </div>
        )}
      </Show>
      <Show when={added()}>
        <div class="banner" data-kind="info" role="status">
          {added()}
        </div>
      </Show>
      <Countdowns store={props.store} list={today().countdowns ?? []} save={(countdowns) => save({ countdowns })} />
      <HowTo title={t("today.howTitle")}>
        <Row label={t("today.howGoogle")} description={t("today.howGoogleHint")} />
        <Row label={t("today.howOutlook")} description={t("today.howOutlookHint")} />
        <Row label={t("today.howOther")} description={t("today.howOtherHint")} />
      </HowTo>
    </Page>
  );
}

/** Phone ↔ PC with LocalSend: how this PC is seen, where files go, an
 *  optional PIN, and how to get started. On and off is in Features. */
export function PhonePage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const [status, setStatus] = createSignal<PhonePayload | null>(null);
  onMount(() => {
    void phoneBridge.status().then((p) => p && setStatus(p));
    const unlisten = on<PhonePayload>("astra://phone", setStatus);
    onCleanup(() => void unlisten.then((f) => f()));
  });
  const [name, setName] = createSignal(s().general.phoneName);
  const saveName = () => {
    const v = name().trim();
    if (v !== s().general.phoneName) void props.store.update("general", { phoneName: v });
  };
  const [pin, setPin] = createSignal("");
  const [pinNote, setPinNote] = createSignal<string | null>(null);
  const savePin = async (v: string) => {
    const r = await phoneBridge.setPin(v);
    if (r.ok) {
      setPin("");
      setPinNote(v ? t("phone.pinSaved") : t("phone.pinRemoved"));
    } else if (r.error !== NOT_IN_ASTRA) {
      setPinNote(r.error === "invalid" ? t("phone.pinInvalid") : props.store.describe(r.error));
    }
  };
  const error = () => {
    const e = status()?.error;
    return e && s().features.phone ? t(`phone.error.${(PHONE_ERRORS as readonly string[]).includes(e) ? e : "network"}`) : null;
  };
  return (
    <Page title={t("phone.title")} subtitle={t("phone.subtitle")}>
      <FeatureOff store={props.store} feature="phone" />
      <Show when={error()}>
        <div class="banner" data-kind="error">
          {error()}
        </div>
      </Show>
      <Group title={t("phone.thisPc")}>
        <Row label={t("phone.state")} description={status()?.on ? t("phone.visible", { name: status()!.name }) : t("phone.notVisible")}>
          <span class="status" data-state={status()?.on ? "on" : "off"}>
            {status()?.on ? t("phone.on") : t("phone.off")}
          </span>
        </Row>
        <Row label={t("phone.name")} description={t("phone.nameHint")}>
          <input
            class="field field-short"
            type="text"
            maxLength={40}
            spellcheck={false}
            placeholder={t("phone.namePlaceholder")}
            aria-label={t("phone.name")}
            value={name()}
            onInput={(e) => setName(e.currentTarget.value)}
            onBlur={saveName}
            onKeyDown={(e) => e.key === "Enter" && saveName()}
          />
        </Row>
      </Group>
      <Group title={t("phone.send")}>
        <Row label={t("phone.dropSend")} description={t("phone.dropSendHint")} info={t("phone.dropSendInfo")} />
      </Group>
      <Group title={t("phone.receive")} note={t("phone.receiveNote")}>
        <Row label={t("phone.folder")} description={status()?.folder ?? t("phone.folderHint")}>
          <Button onClick={() => void phoneBridge.reveal(null)}>{t("phone.openFolder")}</Button>
        </Row>
        <Row label={t("phone.pin")} description={status()?.pin ? t("phone.pinOn") : t("phone.pinHint")} />
        <div class="row">
          <input
            class="field"
            type="password"
            inputmode="numeric"
            autocomplete="off"
            maxLength={12}
            aria-label={t("phone.pin")}
            placeholder={status()?.pin ? t("phone.pinReplace") : t("phone.pinPlaceholder")}
            value={pin()}
            onInput={(e) => setPin(e.currentTarget.value.replace(/\D/g, ""))}
            onKeyDown={(e) => e.key === "Enter" && pin() && void savePin(pin())}
          />
          <Button kind="primary" disabled={pin().length < 4} onClick={() => void savePin(pin())}>
            {t("ai.save")}
          </Button>
          <Show when={status()?.pin}>
            <Button kind="danger" onClick={() => void savePin("")}>
              {t("ai.remove")}
            </Button>
          </Show>
        </div>
        <Show when={pinNote()}>
          <Row label={pinNote()!} />
        </Show>
      </Group>
      <HowTo title={t("phone.howTitle")}>
        <Row label={t("phone.how1")} description={t("phone.how1Hint")} />
        <Row label={t("phone.how2")} description={t("phone.how2Hint")} />
        <Row label={t("phone.how3")} description={t("phone.how3Hint")} />
        <Row label={t("phone.how4")} description={t("phone.how4Hint")} />
      </HowTo>
    </Page>
  );
}

/** Clipboard history: it lives in the palette; on and off is in Features. */
function ClipboardGroup(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const [cleared, setCleared] = createSignal(false);
  const on = () => s().features.clipboard && can(s(), "clipboard");
  return (
    <Group title={t("clipboard.title")} note={t("clipboard.note")}>
      <Row
        label={t("clipboard.history")}
        description={!can(s(), "clipboard") ? t("platform.unavailable") : on() ? t("clipboard.historyHint") : t("clipboard.off")}
        disabled={!can(s(), "clipboard")}
      >
        <Show
          when={on()}
          fallback={
            <Button kind="primary" disabled={!can(s(), "clipboard")} onClick={() => void props.store.update("features", { clipboard: true })}>
              {t("features.turnOn")}
            </Button>
          }
        >
          <Button
            onClick={() => {
              void clipboardBridge.clear();
              setCleared(true);
            }}
          >
            {cleared() ? t("clipboard.cleared") : t("clipboard.clear")}
          </Button>
        </Show>
      </Row>
    </Group>
  );
}

const PALETTE_KEYS = ["Ctrl+Alt+Space", "Ctrl+Shift+Space", "Alt+Shift+Space", "Ctrl+Alt+K"];
const MEDIA_KEYS = ["Ctrl+Alt+P", "Ctrl+Alt+M", "Ctrl+Shift+F9"];
const NOTE_KEYS = ["Ctrl+Alt+N", "Ctrl+Shift+N", "Ctrl+Alt+J"];
const SCREEN_KEYS = ["Ctrl+Alt+Shift+S", "Ctrl+Alt+Shift+Q", "Alt+Shift+Q"];

export function ShortcutsPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const key = (combo: string) => keyLabel(combo, t);
  // A shortcut set in shortcuts.json that is not on the list is shown as it is, not as "Off".
  const options = (keys: string[], current: string | null | undefined) => [
    { value: "off", label: t("shortcuts.off") },
    ...withCurrent(keys, current).map((k) => ({ value: k, label: key(k) })),
  ];
  // Another app may have the shortcut: say so, and which one ASTRA uses instead.
  const hotkeyNote = (which: "palette" | "media" | "note" | "screen") => {
    const st = s().shortcutStatus?.[which];
    if (!st?.requested) return null;
    if (!st.active) return t("shortcuts.taken", { combo: key(st.requested) });
    if (st.active !== st.requested) return t("shortcuts.fallback", { combo: key(st.requested), active: key(st.active) });
    return null;
  };
  return (
    <Page title={t("shortcuts.title")} subtitle={t("shortcuts.subtitle")}>
      <Show when={!can(s(), "hotkeys")}>
        <div class="banner" data-kind="info" role="status">
          {t("platform.noHotkeys")}
        </div>
      </Show>
      <Group title={t("shortcuts.keysTitle")} note={t("shortcuts.note")}>
        <Row label={t("shortcuts.palette")} description={hotkeyNote("palette") ?? t("shortcuts.paletteHint")}>
          <Select
            label={t("shortcuts.palette")}
            value={s().shortcuts.palette ?? "off"}
            options={options(PALETTE_KEYS, s().shortcuts.palette)}
            onChange={(v) => void props.store.update("shortcuts", { palette: v === "off" ? null : v })}
          />
        </Row>
        <Row label={t("shortcuts.media")} description={hotkeyNote("media") ?? t("shortcuts.mediaHint")}>
          <Select
            label={t("shortcuts.media")}
            value={s().shortcuts.media ?? "off"}
            options={options(MEDIA_KEYS, s().shortcuts.media)}
            onChange={(v) => void props.store.update("shortcuts", { media: v === "off" ? null : v })}
          />
        </Row>
        <Row label={t("shortcuts.quickNote")} description={hotkeyNote("note") ?? t("shortcuts.quickNoteHint")}>
          <Select
            label={t("shortcuts.quickNote")}
            value={s().shortcuts.note ?? "off"}
            options={options(NOTE_KEYS, s().shortcuts.note)}
            onChange={(v) => void props.store.update("shortcuts", { note: v === "off" ? null : v })}
          />
        </Row>
        <Row label={t("shortcuts.screen")} description={hotkeyNote("screen") ?? t("shortcuts.screenHint")} disabled={!s().features.screenLook || !s().features.chat}>
          <Select
            label={t("shortcuts.screen")}
            value={s().shortcuts.screen ?? "off"}
            options={options(SCREEN_KEYS, s().shortcuts.screen)}
            onChange={(v) => void props.store.update("shortcuts", { screen: v === "off" ? null : v })}
          />
        </Row>
      </Group>
      <ClipboardGroup store={props.store} />
    </Page>
  );
}

/** Settings › Dictation: which voice model is on the PC; download, switch or
 *  delete it (crates/astra-app/src/dictation.rs). On and off is in Features. */
export function DictationPage(props: P): JSX.Element {
  const t = tr(props);
  return (
    <Page title={t("dictation.title")} subtitle={t("dictation.subtitle")}>
      <FeatureOff store={props.store} feature="dictation" />
      <DictationGroup store={props.store} />
      <VoiceGroup store={props.store} />
      <ScreenGroup store={props.store} />
    </Page>
  );
}

/** «Oye ASTRA» (crates/astra-app/src/voice.rs): its switch (the same as in
 *  Features), whether it is listening now and why not, the sensitivity, the
 *  answers read aloud and with which voice, and when it pauses. */
function VoiceGroup(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const v = (): VoiceSettings => ({ ...DEFAULT_VOICE, ...(s().general.voice ?? {}) });
  const set = (patch: Partial<VoiceSettings>) => void props.store.update("general", { voice: { ...v(), ...patch } });
  const [status, setStatus] = createSignal<VoiceStatus | null>(null);
  void voiceBridge.status().then((x) => x && setStatus(x));
  const unlisten = on<VoiceStatus>("astra://voice-status", setStatus);
  onCleanup(() => void unlisten.then((f) => f()));
  const [voices] = createResource(async () => (await voiceBridge.voices()) ?? []);
  const enabled = () => s().features.wakeWord;
  const state = () => {
    if (!enabled()) return t("dictation.status.off");
    const st = status();
    if (st?.reason) return t(`dictation.status.${st.reason}`);
    return st?.listening ? t("dictation.status.listening") : t("dictation.wakeHint");
  };
  const voiceOptions = () => [
    { value: "", label: t("dictation.ttsVoiceAuto") },
    ...((voices() ?? []) as SystemVoice[]).map((x) => ({ value: x.id, label: `${x.name} (${x.language})` })),
  ];
  return (
    <>
    <Group title={t("dictation.voiceTitle")}>
      <Row label={t("dictation.wake")} description={state()} info={t("dictation.wakeInfo")}>
        <Show when={enabled() && status()?.listening && !status()?.reason}>
          <Button onClick={() => void voiceBridge.listenNow()}>{t("dictation.try")}</Button>
        </Show>
        <Toggle label={t("dictation.wake")} checked={enabled()} onChange={(x) => void props.store.update("features", { wakeWord: x })} />
      </Row>
      <Row label={t("dictation.sensitivity")} description={t("dictation.sensitivityHint")} disabled={!enabled()}>
        <Segmented<VoiceSensitivity>
          label={t("dictation.sensitivity")}
          value={v().sensitivity}
          options={[
            { value: "low", label: t("dictation.sensitivityLow") },
            { value: "normal", label: t("dictation.sensitivityNormal") },
            { value: "high", label: t("dictation.sensitivityHigh") },
          ]}
          onChange={(x) => set({ sensitivity: x })}
        />
      </Row>
      <Row label={t("dictation.askAi")} description={t("dictation.askAiHint")} disabled={!enabled()}>
        <Toggle label={t("dictation.askAi")} checked={v().askAi} disabled={!enabled()} onChange={(x) => set({ askAi: x })} />
      </Row>
      <Row label={t("dictation.speak")} description={t("dictation.speakHint")} disabled={!enabled()}>
        <Toggle label={t("dictation.speak")} checked={v().speak} disabled={!enabled()} onChange={(x) => set({ speak: x })} />
      </Row>
      <Show when={status()?.canSpeak !== false}>
        <Row label={t("dictation.ttsVoice")} disabled={!enabled() || !v().speak}>
          <Show when={(voices() ?? []).length > 0}>
            <Select label={t("dictation.ttsVoice")} value={v().ttsVoice} options={voiceOptions()} onChange={(x) => set({ ttsVoice: x })} />
          </Show>
          <Button onClick={() => void voiceBridge.tryVoice()}>{t("dictation.tryVoice")}</Button>
        </Row>
      </Show>
      <Row label={t("dictation.pauseBattery")} disabled={!enabled()}>
        <Toggle label={t("dictation.pauseBattery")} checked={v().pauseOnBatterySaver} disabled={!enabled()} onChange={(x) => set({ pauseOnBatterySaver: x })} />
      </Row>
      <Row label={t("dictation.pauseFullscreen")} description={t("dictation.pauseFullscreenHint")} disabled={!enabled()}>
        <Toggle label={t("dictation.pauseFullscreen")} checked={v().pauseInFullscreen} disabled={!enabled()} onChange={(x) => set({ pauseInFullscreen: x })} />
      </Row>
      <Row label={t("dictation.privacy")} description={t("dictation.privacyInfo")} />
    </Group>
    {/* What can be said without any AI (astra-core voice.rs; a test checks every example). */}
    <HowTo title={t("dictation.say.title")}>
      <div class="howto">
        <p>{t("dictation.say.intro")}</p>
      </div>
      <For each={VOICE_SAY}>
        {(k) => {
          const [label, examples] = splitSay(t(`dictation.say.${k}`));
          return <Row label={label} description={examples} />;
        }}
      </For>
    </HowTo>
    </>
  );
}

/** The groups of «Qué puedes decir», in order (`settings.dictation.say.<k>`). */
const VOICE_SAY = ["apps", "find", "settings", "astra", "sound", "music", "time", "pc", "modes"] as const;

/** "Apps: «Ábreme Spotify» · …" → its label and its examples. */
function splitSay(line: string): [string, string] {
  const i = line.indexOf(": ");
  return i < 0 ? ["", line] : [line.slice(0, i), line.slice(i + 2)];
}

/** «¿Qué hay en pantalla?»: its switch (also in Features); its shortcut is in Keyboard. */
function ScreenGroup(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  return (
    <Group title={t("dictation.screenTitle")}>
      <Row label={t("dictation.screenLook")} description={t("dictation.screenLookHint")} info={t("features.screenLookInfo")}>
        <Toggle label={t("dictation.screenLook")} checked={s().features.screenLook} onChange={(x) => void props.store.update("features", { screenLook: x })} />
      </Row>
    </Group>
  );
}

function DictationGroup(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const [status, setStatus] = createSignal<DictationStatus | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  void dictationBridge.status().then((v) => v && setStatus(v));
  const unlisten = on<DictationStatus>("astra://dictation", setStatus);
  onCleanup(() => void unlisten.then((f) => f()));
  const percent = () => {
    const d = status()?.download;
    return d && d.total > 0 ? Math.floor((d.done / d.total) * 100) : 0;
  };
  const get = async (model: "tiny" | "base") => {
    setError(null);
    const r = await dictationBridge.download(model);
    if (!r.ok && r.error !== "cancelled") setError(props.store.catalog().t(`dictation.error.${r.error}`));
  };
  const model = () => status()?.model ?? null;
  return (
    <Group note={t("dictation.note")}>
      <Row
        label={t("dictation.model")}
        description={
          error() ??
          (!s().features.dictation
            ? t("dictation.off")
            : status()?.download
              ? t("dictation.downloading", { percent: percent() })
              : model() === "better"
                ? t("dictation.better")
                : model() === "fast"
                  ? t("dictation.fast")
                  : t("dictation.none"))
        }
      >
        <Show
          when={!status()?.download}
          fallback={<Button onClick={() => void dictationBridge.cancelDownload()}>{t("dictation.cancel")}</Button>}
        >
          <Show when={model() !== "better"}>
            <Button kind={model() ? "plain" : "primary"} disabled={!s().features.dictation} onClick={() => void get("base")}>
              {model() ? t("dictation.useBetter") : t("dictation.getBetter")}
            </Button>
          </Show>
          <Show when={model() !== "fast"}>
            <Button disabled={!s().features.dictation} onClick={() => void get("tiny")}>
              {model() ? t("dictation.useFast") : t("dictation.getFast")}
            </Button>
          </Show>
          <Show when={model()}>
            <Button kind="danger" onClick={() => void dictationBridge.delete()}>
              {t("dictation.delete")}
            </Button>
          </Show>
        </Show>
      </Row>
    </Group>
  );
}


export function SystemPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const power = () => s().device.power;
  // Only a laptop (or tablet) gets battery saving; a desktop never sees it.
  const portable = () => s().device.kind === "portable";
  const now = () => {
    const parts: string[] = [];
    const p = power();
    if (p.battery !== null) parts.push(props.store.catalog().percent(p.battery));
    parts.push(t(p.charging ? "system.charging" : p.onBattery ? "system.onBattery" : "system.pluggedIn"));
    if (p.saver) parts.push(t("system.windowsSaver"));
    return parts.join(" · ");
  };
  return (
    <Page title={t("system.title")} subtitle={t("system.subtitle")}>
      <Show when={portable()}>
        <Group title={t("system.batteryTitle")} note={t("system.batteryNote")}>
          <Row label={t("system.batterySaver")} description={t(`system.batterySaverHint.${s().general.batterySaver}`)}>
            <Segmented<BatterySaver>
              label={t("system.batterySaver")}
              value={s().general.batterySaver}
              options={[
                { value: "auto", label: t("system.batterySaverAuto") },
                { value: "onBattery", label: t("system.batterySaverOnBattery") },
                { value: "off", label: t("system.batterySaverOff") },
              ]}
              onChange={(v) => void props.store.update("general", { batterySaver: v })}
            />
          </Row>
          <Row label={t("system.batteryNow")} description={now()}>
            <span class="status" data-state={s().device.saving ? "stale" : "off"}>
              {s().device.saving ? t("system.saving") : t("system.notSaving")}
            </span>
          </Row>
        </Group>
      </Show>
      <ScreenTime store={props.store} />
      <Show when={s().features.steam}>
        <PlayWeek store={props.store} />
      </Show>
    </Page>
  );
}

/** What the browser preview shows of screen time (no Rust behind it). */
function demoScreenTime(range: "today" | "week"): ScreenTimeView {
  const today: [string, number][] = [
    ["Google Chrome", 142],
    ["Visual Studio Code", 96],
    ["Discord", 41],
    ["Spotify", 18],
    ["Explorador de archivos", 9],
  ];
  const week: [string, number][] = [
    ["Visual Studio Code", 812],
    ["Google Chrome", 655],
    ["Discord", 230],
    ["Steam", 184],
    ["Spotify", 77],
    ["Explorador de archivos", 41],
  ];
  const weekday = (new Date().getDay() + 6) % 7;
  const days = [380, 512, 441, 298, 466, 306, 220].map((m, i) => (i < weekday ? m : i === weekday ? 306 : 0));
  return {
    todayMinutes: 306,
    weekMinutes: days.reduce((a, b) => a + b, 0),
    apps: (range === "today" ? today : week).map(([name, minutes]) => ({ name, minutes })),
    weekDays: days,
    weekday,
    icons: {},
  };
}

/** Screen time (Your PC): today or this week, the days of the week and the
 *  apps used most, with a switch (off until asked for) and "Borrar datos".
 *  Counted on this PC only (crates/astra-app/src/screen_time.rs). */
function ScreenTime(props: { store: P["store"] }): JSX.Element {
  const c = () => props.store.catalog();
  const t = (k: string, a?: Args) => c().t(`settings.system.${k}`, a);
  const s = () => props.store.snap()!;
  const on = () => s().features.screenTime;
  const time = (m: number) => playedFor(m, (k, a) => c().t(k, a));
  const [range, setRange] = createSignal<"today" | "week">("today");
  const [view, { refetch }] = createResource(
    () => (on() ? range() : null),
    async (r) => (IS_TAURI ? await screenTimeBridge.summary(r) : demoScreenTime(r)),
  );
  // Kept current while the page is open (it counts every 10 s).
  const tick = window.setInterval(() => on() && void refetch(), 60_000);
  onCleanup(() => clearInterval(tick));
  const [confirm, setConfirm] = createSignal(false);
  const [cleared, setCleared] = createSignal(false);
  const clear = async () => {
    if (!confirm()) {
      setConfirm(true);
      return;
    }
    setConfirm(false);
    const r = await screenTimeBridge.clear();
    if (r.ok || !IS_TAURI) {
      setCleared(true);
      void refetch();
    }
  };
  const total = () => (range() === "today" ? view()?.todayMinutes : view()?.weekMinutes) ?? 0;
  const top = () => Math.max(1, view()?.apps[0]?.minutes ?? 1);
  const peak = () => Math.max(1, ...(view()?.weekDays ?? [1]));
  // The week's days, Monday first, named as the user reads them ("L", "M"…).
  const dayName = (i: number) => {
    const d = new Date();
    d.setDate(d.getDate() - (view()?.weekday ?? 0) + i);
    return c().date(d, { weekday: "narrow" });
  };
  return (
    <Group title={t("screenTimeTitle")} note={t("screenTimeNote")}>
      <Row label={t("screenTime")} description={t("screenTimeHint")} info={t("screenTimeInfo")}>
        <Toggle label={t("screenTime")} checked={on()} onChange={(v) => void props.store.update("features", { screenTime: v })} />
      </Row>
      <Show when={on()}>
        <div class="row screen-time">
          <div class="st-head">
            <div class="st-total">
              <span class="st-caption">{t(range() === "today" ? "screenTimeToday" : "screenTimeWeek")}</span>
              <strong class="st-number">{time(total())}</strong>
              <Show when={range() === "week"}>
                <span class="st-caption">{t("screenTimeAverage", { time: time(Math.round(total() / ((view()?.weekday ?? 0) + 1))) })}</span>
              </Show>
            </div>
            <Segmented
              label={t("screenTimeTitle")}
              value={range()}
              options={[
                { value: "today", label: t("screenTimeTodayShort") },
                { value: "week", label: t("screenTimeWeekShort") },
              ]}
              onChange={setRange}
            />
          </div>
          <Show when={range() === "week"}>
            <div class="st-days" role="img" aria-label={t("screenTimeWeek")}>
              <For each={view()?.weekDays ?? []}>
                {(m, i) => (
                  <div class="st-day" data-today={i() === view()?.weekday ? "" : undefined} data-future={i() > (view()?.weekday ?? 6) ? "" : undefined} title={time(m)}>
                    <span class="st-day-bar" style={{ "--h": `${Math.round((m / peak()) * 100)}%`, "--i": i() }} />
                    <span class="st-day-name">{dayName(i())}</span>
                  </div>
                )}
              </For>
            </div>
          </Show>
          <Show when={(view()?.apps.length ?? 0) > 0} fallback={<p class="st-none">{t(range() === "today" ? "screenTimeNoneToday" : "screenTimeNoneWeek")}</p>}>
            <ul class="st-apps">
              <For each={view()?.apps ?? []}>
                {(a, i) => (
                  <li class="st-app" style={{ "--i": i() }}>
                    <Show when={view()?.icons[a.name]} fallback={<span class="st-icon st-icon-none">{a.name.slice(0, 1)}</span>}>
                      {(src) => <img class="st-icon" src={src()} alt="" />}
                    </Show>
                    <span class="st-app-main">
                      <span class="st-app-line">
                        <span class="st-app-name">{a.name}</span>
                        <span class="st-app-time">{time(a.minutes)}</span>
                      </span>
                      <span class="st-bar" style={{ "--w": `${Math.max(3, Math.round((a.minutes / top()) * 100))}%` }} />
                    </span>
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </div>
        <Row label={t("screenTimeClear")} description={cleared() ? t("screenTimeCleared") : t("screenTimeClearHint")}>
          <Button kind="danger" onClick={() => void clear()}>
            {confirm() ? t("screenTimeClearSure") : t("screenTimeClearButton")}
          </Button>
        </Row>
      </Show>
    </Group>
  );
}

/** Today › Countdowns: days left until something (at most 8). */
function Countdowns(props: { store: P["store"]; list: Countdown[]; save: (list: Countdown[]) => void }): JSX.Element {
  const c = () => props.store.catalog();
  const t = (k: string, a?: Args) => c().t(`settings.today.${k}`, a);
  const [name, setName] = createSignal("");
  const [date, setDate] = createSignal("");
  const [yearly, setYearly] = createSignal(false);
  const left = (cd: Countdown) => {
    const d = daysLeft(cd, new Date());
    return d === null ? c().t("countdown.past") : d === 0 ? c().t("countdown.today") : c().t("countdown.daysLong", { count: d });
  };
  const can = () => name().trim() !== "" && /^\d{4}-\d{2}-\d{2}$/.test(date()) && props.list.length < 8;
  const add = () => {
    if (!can()) return;
    props.save([...props.list, { name: name().trim().slice(0, 40), date: date(), yearly: yearly() }]);
    setName("");
    setDate("");
    setYearly(false);
  };
  return (
    <Group title={t("countdownTitle")} note={t("countdownNote")}>
      <For each={props.list}>
        {(cd, i) => (
          <Row label={cd.name} description={`${c().date(new Date(`${cd.date}T12:00:00`), { day: "numeric", month: "long", year: cd.yearly ? undefined : "numeric" })}${cd.yearly ? ` · ${t("countdownYearly")}` : ""} · ${left(cd)}`}>
            <Button onClick={() => props.save(props.list.filter((_, k) => k !== i()))}>{t("countdownRemove")}</Button>
          </Row>
        )}
      </For>
      <div class="row countdown-add">
        <input class="field" type="text" maxLength={40} placeholder={t("countdownName")} aria-label={t("countdownName")} value={name()} onInput={(e) => setName(e.currentTarget.value)} onKeyDown={(e) => e.key === "Enter" && add()} />
        <input class="field countdown-date" type="date" aria-label={t("countdownDate")} value={date()} onInput={(e) => setDate(e.currentTarget.value)} />
        <Toggle label={t("countdownYearly")} checked={yearly()} onChange={setYearly} />
        <span class="countdown-yearly">{t("countdownYearly")}</span>
        <Button kind="primary" disabled={!can()} onClick={add}>
          {t("countdownAdd")}
        </Button>
      </div>
    </Group>
  );
}

/** Steam's play time over the last seven days, per game (kept on this PC only). */
function PlayWeek(props: { store: P["store"] }): JSX.Element {
  const c = () => props.store.catalog();
  const time = (m: number) => playedFor(m, (k, a) => c().t(k, a));
  const [week] = createResource(async () => (await steamBridge.week()) ?? []);
  const total = () => (week() ?? []).reduce((n, [, m]) => n + m, 0);
  return (
    <Group title={c().t("steam.weekTitle")} note={(week() ?? []).length ? c().t("steam.weekTotal", { time: time(total()) }) : undefined}>
      <Show when={(week() ?? []).length} fallback={<Row label={c().t("steam.weekNone")} />}>
        <For each={(week() ?? []).slice(0, 8)}>
          {([name, minutes]) => (
            <Row label={name}>
              <span class="play-week">
                <span class="play-week-bar" style={{ "--w": `${Math.max(6, Math.round((minutes / Math.max(1, week()![0][1])) * 100))}%` }} />
                <span class="play-week-time">{time(minutes)}</span>
              </span>
            </Row>
          )}
        </For>
      </Show>
    </Group>
  );
}

export function BackupsPage(props: P): JSX.Element {
  const t = tr(props);
  const [files, setFiles] = createSignal<BackupFile[]>([]);
  const [pending, setPending] = createSignal<BackupSummary | null>(null);
  const [message, setMessage] = createSignal<{ kind: "ok" | "error"; text: string } | null>(null);
  const [busy, setBusy] = createSignal(false);
  onMount(() => void backupBridge.list().then((l) => setFiles(l ?? [])));

  const date = (ms: number) => props.store.catalog().date(ms, { dateStyle: "medium", timeStyle: "short" });
  const reason = (code: string) => t(`backups.error.${props.store.catalog().has(`settings.backups.error.${code}`) ? code : "generic"}`);
  const fail = (error: string) => error !== NOT_IN_ASTRA && setMessage({ kind: "error", text: t("backups.failed", { reason: reason(error) }) });
  const create = async () => {
    const r = await backupBridge.create();
    if (r.ok) {
      setFiles(r.value);
      setMessage({ kind: "ok", text: t("backups.made") });
    } else fail(r.error);
  };
  const save = async () => {
    const r = await backupBridge.export();
    if (r.ok && r.value) setMessage({ kind: "ok", text: t("backups.exported", { name: r.value }) });
    else if (!r.ok) fail(r.error);
  };
  const inspect = async (name?: string) => {
    setMessage(null);
    const r = await backupBridge.inspect(name);
    if (r.ok && r.value) setPending(r.value);
    else if (!r.ok && r.error !== NOT_IN_ASTRA) setMessage({ kind: "error", text: t("backups.invalid", { reason: reason(r.error) }) });
  };
  const restore = async () => {
    setBusy(true);
    const r = await backupBridge.restore();
    // On success ASTRA restarts and this window goes with it.
    if (!r.ok) {
      setBusy(false);
      fail(r.error);
    }
  };

  return (
    <Page title={t("backups.title")} subtitle={t("backups.subtitle")}>
      <Show when={message()}>
        {(m) => (
          <div class="banner" data-kind={m().kind}>
            {m().text}
          </div>
        )}
      </Show>
      <Show
        when={pending()}
        fallback={
          <>
            <Group note={t("backups.secretsNote")}>
              <Row label={t("backups.create")} description={t("backups.createHint")}>
                <Button kind="primary" onClick={() => void create()}>
                  {t("backups.createButton")}
                </Button>
              </Row>
              <Row label={t("backups.export")} description={t("backups.exportHint")}>
                <Button onClick={() => void save()}>{t("backups.exportButton")}</Button>
              </Row>
              <Row label={t("backups.import")} description={t("backups.importHint")}>
                <Button onClick={() => void inspect()}>{t("backups.importButton")}</Button>
              </Row>
            </Group>
            <Group title={t("backups.local")} note={files().length === 0 ? t("backups.none") : t("backups.keep")}>
              <For each={files()}>
                {(f) => (
                  <Row label={date(f.modifiedMs)} description={/ auto\.astra-backup$/.test(f.name) ? t("backups.autoLabel") : f.name}>
                    <Button onClick={() => void inspect(f.name)}>{t("backups.restore")}</Button>
                  </Row>
                )}
              </For>
              <div class="row row-actions">
                <Button onClick={() => void settingsBridge.openFolder("backups")}>{t("backups.openFolder")}</Button>
              </div>
            </Group>
          </>
        }
      >
        {(s) => (
          <Group title={t("backups.confirmTitle")} note={t("backups.confirmNote")}>
            <div class="backup-summary">
              <p>{t("backups.from", { date: date(s().createdAtMs), version: s().appVersion })}</p>
              <p>
                <strong>{t("backups.holds")}</strong> {props.store.catalog().list(s().parts.map((p) => t(`${p}.title`))) || t("backups.empty")}
              </p>
            </div>
            <div class="row row-actions">
              <Button
                onClick={() => {
                  setPending(null);
                  void backupBridge.discard();
                }}
              >
                {t("backups.cancel")}
              </Button>
              <Button kind="primary" disabled={busy()} onClick={() => void restore()}>
                {t("backups.restoreNow")}
              </Button>
            </div>
          </Group>
        )}
      </Show>
    </Page>
  );
}

/** Rows of a privacy table from the catalogue: `base.1.<col>`, `base.2.<col>`…
 *  as many as there are (no cap; keys.test.ts checks there is no gap). */
function rowsOf(props: P, base: string, cols: string[]): string[][] {
  const c = props.store.catalog();
  const out: string[][] = [];
  for (let i = 1; c.has(`${base}.${i}.${cols[0]}`); i++) out.push(cols.map((col) => c.t(`${base}.${i}.${col}`)));
  return out;
}

/** A small table that reads on a narrow window too (each row a card there). */
function FactTable(props: { head: string[]; rows: string[][] }): JSX.Element {
  return (
    <div class="facts" role="table" style={{ "--cols": String(props.head.length) }}>
      <div class="facts-row facts-head" role="row">
        <For each={props.head}>{(h) => <span role="columnheader">{h}</span>}</For>
      </div>
      <For each={props.rows}>
        {(row) => (
          <div class="facts-row" role="row">
            <For each={row}>
              {(cell, i) => (
                <span role="cell" data-label={props.head[i()]}>
                  {cell}
                </span>
              )}
            </For>
          </div>
        )}
      </For>
    </div>
  );
}

/** Privacy & security (ADR 0017): every claim here is checked against the code. */
export function PrivacyPage(props: P): JSX.Element {
  const t = tr(props);
  const list = (base: string) => linesOf(props.store.catalog(), base);
  const keeps = ["what", "where", "howLong"];
  const leaves = ["what", "to", "sent", "when"];
  return (
    <Page title={t("privacy.title")} subtitle={t("privacy.subtitle")}>
      <Group title={t("privacy.neverTitle")}>
        <ul class="howto facts-list">
          <For each={list("setup.consent.never")}>{(l) => <li>{l}</li>}</For>
        </ul>
      </Group>
      <Group title={t("privacy.leavesTitle")} fold="closed" note={t("privacy.leavesNote")}>
        <FactTable head={leaves.map((c) => t(`privacy.leavesCols.${c}`))} rows={rowsOf(props, "settings.privacy.leaves", leaves)} />
      </Group>
      <Group title={t("privacy.keepsTitle")} fold="closed">
        <FactTable head={keeps.map((c) => t(`privacy.keepsCols.${c}`))} rows={rowsOf(props, "settings.privacy.keeps", keeps)} />
        <div class="row row-actions">
          <Button onClick={() => void settingsBridge.openFolder("data")}>{t("privacy.openData")}</Button>
        </div>
      </Group>
      <Group title={t("privacy.readsTitle")} fold="closed">
        <ul class="howto facts-list">
          <For each={list("setup.consent.does")}>{(l) => <li>{l}</li>}</For>
        </ul>
      </Group>
      <Group title={t("privacy.securityTitle")} fold="closed">
        <ul class="howto facts-list">
          <For each={list("settings.privacy.security")}>{(l) => <li>{l}</li>}</For>
        </ul>
      </Group>
      <Group title={t("privacy.deleteTitle")} fold="closed">
        <ul class="howto facts-list">
          <For each={list("settings.privacy.delete")}>{(l) => <li>{l}</li>}</For>
        </ul>
      </Group>
    </Page>
  );
}

export function DeveloperPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap()!;
  const [logs, setLogs] = createSignal<string[]>([]);
  const [events, setEvents] = createSignal<BusEvent[]>([]);
  const [paused, setPaused] = createSignal(false);
  let box: HTMLPreElement | undefined;
  const load = async () => {
    if (paused()) return;
    const [l, e] = await Promise.all([devBridge.logs(), devBridge.events()]);
    if (l) {
      const stick = !box || box.scrollTop + box.clientHeight >= box.scrollHeight - 8;
      setLogs(l.slice(-300));
      if (stick && box) queueMicrotask(() => box && (box.scrollTop = box.scrollHeight));
    }
    if (e) setEvents(e.slice(-40).reverse());
  };
  onMount(() => void load());
  // Live while this page is open; nothing runs once you leave it.
  const timer = setInterval(() => void load(), 2000);
  onCleanup(() => clearInterval(timer));
  const source = (e: BusEvent) => (e.source.id ? `${e.source.kind}:${e.source.id}` : e.source.kind);
  return (
    <Page title={t("developer.title")} subtitle={t("developer.subtitle")}>
      <Group>
        <Row label={t("developer.outline")} description={t("developer.outlineHint")}>
          <Toggle label={t("developer.outline")} checked={s().developer.outline} onChange={(v) => void props.store.update("developer", { outline: v })} />
        </Row>
        <Row label={t("developer.verbose")} description={t("developer.verboseHint")}>
          <Toggle label={t("developer.verbose")} checked={s().developer.verbose} onChange={(v) => void props.store.update("developer", { verbose: v })} />
        </Row>
      </Group>
      <Group title={t("developer.logsTitle")} note={t("developer.logsNote")}>
        <pre class="notices dev-log" ref={box} tabindex="0" aria-label={t("developer.logsTitle")}>
          {logs().join("\n") || t("developer.empty")}
        </pre>
        <div class="row row-actions">
          <Button onClick={() => setPaused(!paused())}>{paused() ? t("developer.resume") : t("developer.pause")}</Button>
          <Button onClick={() => void navigator.clipboard?.writeText(logs().join("\n"))}>{t("developer.copy")}</Button>
          <Button onClick={() => void settingsBridge.openFolder("logs")}>{t("developer.openLogs")}</Button>
        </div>
      </Group>
      <Group title={t("developer.eventsTitle")} note={t("developer.eventsNote")}>
        <Show when={events().length > 0} fallback={<div class="howto"><p>{t("developer.empty")}</p></div>}>
          <div class="dev-events" role="list">
            <For each={events()}>
              {(e) => (
                <div class="dev-event" role="listitem">
                  <span class="dev-time">{props.store.catalog().date(e.ts, { hour: "2-digit", minute: "2-digit", second: "2-digit" })}</span>
                  <span class="dev-topic">{e.topic}</span>
                  <span class="dev-source">{source(e)}</span>
                </div>
              )}
            </For>
          </div>
        </Show>
      </Group>
    </Page>
  );
}

const GITHUB = "https://github.com/jgr-ry";
const UPDATES_REPO = "https://github.com/jgr-ry/Astra";
/** The weather's source: its data is CC BY 4.0 and credited here (M-7). */
const OPEN_METEO = "https://open-meteo.com/";

/** Who made ASTRA, this build, its licence and what it is built with. */
export function AboutPage(props: P): JSX.Element {
  const t = tr(props);
  const s = () => props.store.snap();
  const [info] = createResource(async () => (IS_TAURI ? await aboutBridge.info() : null));
  const [show, setShow] = createSignal<"license" | "openSource" | null>(null);
  const [openSource] = createResource(
    () => show() === "openSource",
    async (on) => (on && IS_TAURI ? await aboutBridge.openSource() : ""),
  );
  const version = () => info()?.version ?? s()?.version ?? "";
  const beta = () => version().includes("-");
  const built = () => {
    const i = info();
    if (!i?.built) return null;
    const date = props.store.catalog().date(i.built * 1000, { day: "numeric", month: "long", year: "numeric" });
    return i.commit ? t("about.buildValue", { commit: i.commit, date }) : date;
  };
  const toggle = (what: "license" | "openSource") => setShow(show() === what ? null : what);
  return (
    <Page title={t("about.title")}>
      <div class="about">
        <img class="about-mark" src={logoUrl} alt="" aria-hidden="true" />
        <div class="about-text">
          <div class="about-name">
            ASTRA
            <Show when={beta()}>
              <span class="about-beta">{t("about.beta")}</span>
            </Show>
          </div>
          <div class="about-version">{t("about.version", { version: version() })}</div>
          <div class="about-tagline">{t("about.tagline")}</div>
        </div>
      </div>
      <Group>
        <Row label={t("about.madeBy")} description={t("about.rights")}>
          <Button onClick={() => void aboutBridge.openUrl(GITHUB)}>{t("about.github")}</Button>
        </Row>
        <Row label={t("about.updates")} description={t("about.updatesHint")}>
          <Button onClick={() => void aboutBridge.openUrl(UPDATES_REPO)}>{t("about.open")}</Button>
        </Row>
        <Show when={built()}>
          <Row label={t("about.build")} description={built() ?? ""} />
        </Show>
        <Show when={info()?.system}>
          <Row label={t("about.system")} description={info()?.system ?? ""} />
        </Show>
      </Group>
      <Group>
        <Row label={t("about.privacy")} description={t("about.privacyHint")}>
          <Button onClick={() => void settingsBridge.open("privacy")}>{t("about.open")}</Button>
        </Row>
        <Row label={t("about.checkUpdates")} description={t("about.checkUpdatesHint")}>
          <Button onClick={() => void settingsBridge.open("updates")}>{t("about.open")}</Button>
        </Row>
      </Group>
      <Group title={t("about.licenseTitle")} note={t("about.licenseNote")}>
        <Row label={t("about.license")} description={t("about.licenseHint")}>
          <Button onClick={() => toggle("license")}>{show() === "license" ? t("about.hide") : t("about.show")}</Button>
        </Row>
        <Show when={show() === "license"}>
          <pre class="notices" tabindex="0">{info()?.license ?? ""}</pre>
        </Show>
        <Row label={t("about.openSource")} description={t("about.openSourceHint", { count: info()?.components ?? 0 })}>
          <Button onClick={() => toggle("openSource")}>{show() === "openSource" ? t("about.hide") : t("about.show")}</Button>
        </Row>
        <Show when={show() === "openSource"}>
          <pre class="notices" tabindex="0">{openSource() ?? ""}</pre>
        </Show>
        <Row label={t("about.weatherData")} description={t("about.weatherDataHint")}>
          <Button onClick={() => void aboutBridge.openUrl(OPEN_METEO)}>{t("about.open")}</Button>
        </Row>
      </Group>
    </Page>
  );
}

