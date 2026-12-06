// Settings › Personality: Astro (the mascot in the island), the one-touch
// modes and what each one changes, and the achievements earned so far.
// Everything here can be switched off.

import { createResource, createSignal, For, onCleanup, Show, type JSX } from "solid-js";
import { IS_TAURI, on, personalityBridge, type AchievementView, type AstraMode, type MascotSize, type ModeKnob, type PersonalityConfig } from "../shared/bridge";
import { Mascot } from "../bodies/bubble/Mascot";
import type { MascotPose } from "../state/mascot";
import { Group, Page, Row, Segmented, Toggle } from "./controls";
import type { SettingsStore } from "./store";

type P = { store: SettingsStore };

/** The modes Settings offers, in order. */
export const MODES: AstraMode[] = ["normal", "work", "game", "night"];
/** The modes that change something (Normal puts everything back). */
export const EDITABLE_MODES = ["work", "game", "night"] as const;
/** What a mode can change, in the order the table lists it. */
export const MODE_KNOBS: ModeKnob[] = ["doNotDisturb", "notificationsOpen", "announceAgents", "noLyrics", "mute", "softSounds", "gameMode", "hideInFullscreen", "darkTheme"];

/** Every achievement (crates/astra-core/src/personality.rs ACHIEVEMENTS), for the preview. */
export const ACHIEVEMENT_IDS = [
  "firstQuestion",
  "chatty",
  "firstAgent",
  "agentSquad",
  "firstPalette",
  "palette50",
  "noticesTen",
  "firstCode",
  "firstTimer",
  "firstNote",
  "firstShot",
  "karaoke",
  "quiet",
  "firstMode",
  "nightOwl",
  "week",
];

/** Each achievement's small drawing (24×24, stroked). */
const GLYPH: Record<string, string> = {
  firstQuestion: "M5 6.5A2.5 2.5 0 0 1 7.5 4h9A2.5 2.5 0 0 1 19 6.5v7a2.5 2.5 0 0 1-2.5 2.5H11l-4 3.5V16a2.5 2.5 0 0 1-2-2.5Z",
  chatty: "M4 6.5A2 2 0 0 1 6 4.5h8a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H9l-3 2.5v-2.5a2 2 0 0 1-2-2ZM18 9h.5a1.5 1.5 0 0 1 1.5 1.5v4.5a1.5 1.5 0 0 1-1.5 1.5H18v2l-2.5-2H12",
  firstAgent: "M5 7l4 5-4 5M11 17h8",
  agentSquad: "M3.5 7l3.5 4-3.5 4M9 15h5M12.5 5l3 3.5-3 3.5M17 12h3.5",
  firstPalette: "M12 3.5l1.7 4.6 4.8.3-3.7 3 1.2 4.7L12 13.5l-4 2.6 1.2-4.7-3.7-3 4.8-.3Z",
  palette50: "M9 6.5a2.5 2.5 0 1 0-2.5 2.5H9Zm0 0v11M15 6.5A2.5 2.5 0 1 1 17.5 9H15Zm0 0v11M9 17.5a2.5 2.5 0 1 1-2.5-2.5H9Zm0 0h6m0 0a2.5 2.5 0 1 0 2.5-2.5H15M9 9h6v6H9Z",
  noticesTen: "M12 4a5 5 0 0 0-5 5v3.5L5.5 15h13L17 12.5V9a5 5 0 0 0-5-5Zm-2 13a2 2 0 0 0 4 0",
  firstCode: "M8 11V8a4 4 0 0 1 8 0v3M6.5 11h11a1 1 0 0 1 1 1v6.5a1 1 0 0 1-1 1h-11a1 1 0 0 1-1-1V12a1 1 0 0 1 1-1ZM12 14.5v2",
  firstTimer: "M12 6.5a7 7 0 1 0 0 14 7 7 0 0 0 0-14ZM12 10v3.5l2.2 1.5M10 3.5h4",
  firstNote: "M6 4.5h9l3 3v12H6ZM9 10h6M9 13.5h6M9 17h3.5",
  firstShot: "M4 7.5h3l1.5-2h7l1.5 2h3v11H4ZM12 9.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z",
  karaoke: "M9 17.5V6l10-2v11.5M9 17.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0ZM19 15.5a2.5 2.5 0 1 1-5 0 2.5 2.5 0 0 1 5 0Z",
  quiet: "M14.5 4.2A8 8 0 1 0 19.8 13a6.3 6.3 0 0 1-5.3-8.8Z",
  firstMode: "M13 3 5 13.5h6L10 21l8-10.5h-6Z",
  nightOwl: "M7 9.5a5 5 0 0 1 10 0v4a5 5 0 0 1-10 0ZM7 7.5 5.5 5M17 7.5 18.5 5M10 10.5h.01M14 10.5h.01M11 14l1 1 1-1",
  week: "M5 6.5h14v13H5ZM5 10.5h14M9 4v4M15 4v4M8.5 14l1.8 1.8 3.7-3.8",
};

/** The browser preview: a few earned, the rest on their way. */
function demoAchievements(): AchievementView[] {
  const goals: Record<string, number> = { chatty: 25, agentSquad: 10, palette50: 50, noticesTen: 10, week: 7 };
  const earned = ["firstQuestion", "firstAgent", "firstPalette", "firstMode", "quiet", "karaoke"];
  return ACHIEVEMENT_IDS.map((id, i) => ({
    id,
    at: earned.includes(id) ? Date.now() - i * 86_400_000 : null,
    count: earned.includes(id) ? (goals[id] ?? 1) : id === "palette50" ? 18 : id === "week" ? 3 : 0,
    goal: goals[id] ?? 1,
  }));
}

/** The order the preview's taps go through. */
const PREVIEW_POSES: MascotPose[] = ["idle", "music", "listening", "speaking", "cheer", "worried", "sleep", "stretch"];

export function PersonalityPage(props: P): JSX.Element {
  const t = (k: string, a?: Record<string, string>) => props.store.catalog().t(`settings.${k}`, a);
  const p = (): PersonalityConfig => props.store.snap()!.personality;
  const set = (patch: Partial<PersonalityConfig>) => void props.store.update("personality", patch);

  // The preview: a tap shows what Astro does next.
  const [pose, setPose] = createSignal<MascotPose>("idle");
  const nextPose = () => setPose(PREVIEW_POSES[(PREVIEW_POSES.indexOf(pose()) + 1) % PREVIEW_POSES.length]);

  const [error, setError] = createSignal<string | null>(null);
  const switchMode = async (mode: AstraMode) => {
    if (!IS_TAURI) return set({ mode });
    const r = await personalityBridge.apply(mode);
    setError(r.ok ? null : props.store.describe(r.error));
  };
  const toggleKnob = (mode: (typeof EDITABLE_MODES)[number], knob: ModeKnob) => {
    const list = p()[mode];
    set({ [mode]: list.includes(knob) ? list.filter((k) => k !== knob) : [...list, knob] } as Partial<PersonalityConfig>);
  };

  const [list, { refetch }] = createResource(async () => (IS_TAURI ? ((await personalityBridge.achievements()) ?? []) : demoAchievements()));
  const unlisten = on<{ id: string }>("astra://achievement", () => void refetch());
  onCleanup(() => void unlisten.then((f) => f()));
  const earned = () => (list() ?? []).filter((a) => a.at !== null).length;

  return (
    <Page title={t("personality.title")} subtitle={t("personality.subtitle")}>
      <Group title={t("personality.mascotTitle")}>
        <div class="mascot-hero">
          <button type="button" class="mascot-stage" onClick={nextPose} aria-label={`${t(`personality.pose.${pose()}`)}. ${t("personality.previewTap")}`} title={t("personality.previewTap")}>
            <span class="mascot-pill">
              <Show when={p().mascot} fallback={<span class="mascot-off">{t("personality.mascotOffShort")}</span>}>
                <Mascot pose={pose()} look={0} away={false} size={p().mascotSize} paused={false} />
              </Show>
            </span>
            <span class="mascot-pose">{t(`personality.pose.${pose()}`)}</span>
          </button>
          <div class="mascot-about">
            <div class="mascot-name">{t("personality.mascotName")}</div>
            <div class="row-description">{t("personality.mascotAbout")}</div>
          </div>
        </div>
        <Row label={t("personality.mascot")} description={t("personality.mascotHint")} info={t("personality.mascotInfo")}>
          <Toggle label={t("personality.mascot")} checked={p().mascot} onChange={(v) => set({ mascot: v })} />
        </Row>
        <Row label={t("personality.mascotSize")} disabled={!p().mascot}>
          <Segmented<MascotSize>
            label={t("personality.mascotSize")}
            value={p().mascotSize}
            options={[
              { value: "small", label: t("personality.sizeSmall"), disabled: !p().mascot },
              { value: "normal", label: t("personality.sizeNormal"), disabled: !p().mascot },
            ]}
            onChange={(v) => set({ mascotSize: v })}
          />
        </Row>
        <Row label={t("personality.mascotNight")} description={t("personality.mascotNightHint")} disabled={!p().mascot}>
          <Toggle label={t("personality.mascotNight")} checked={p().mascotNight} disabled={!p().mascot} onChange={(v) => set({ mascotNight: v })} />
        </Row>
      </Group>

      <Group title={t("personality.modesTitle")}>
        <Row label={t("personality.modes")} description={t("personality.modesHint")} info={t("personality.modesInfo")}>
          <Toggle label={t("personality.modes")} checked={p().modes} onChange={(v) => set({ modes: v })} />
        </Row>
        <Row label={t("personality.modeNow")} description={p().mode === "normal" ? t("personality.modeNowNormal") : t("personality.modeNowOn")} disabled={!p().modes}>
          <Segmented<AstraMode>
            label={t("personality.modeNow")}
            value={p().mode}
            options={MODES.map((m) => ({ value: m, label: t(`personality.mode.${m}`), disabled: !p().modes }))}
            onChange={(m) => void switchMode(m)}
          />
        </Row>
        <Show when={error()}>
          <div class="row-message" data-kind="error">
            {error()}
          </div>
        </Show>
        <div class="knob-table" role="table" aria-label={t("personality.knobsTitle")} data-disabled={p().modes ? undefined : ""}>
          <div class="knob-row knob-head" role="row">
            <span role="columnheader" class="knob-name">
              {t("personality.knobsTitle")}
            </span>
            <For each={EDITABLE_MODES}>
              {(m) => (
                <span role="columnheader" class="knob-mode" data-mode={m} data-on={p().mode === m ? "" : undefined}>
                  {t(`personality.mode.${m}`)}
                </span>
              )}
            </For>
          </div>
          <For each={MODE_KNOBS}>
            {(k) => (
              <div class="knob-row" role="row">
                <span role="rowheader" class="knob-name">
                  {t(`personality.knob.${k}`)}
                </span>
                <For each={EDITABLE_MODES}>
                  {(m) => {
                    const on = () => p()[m].includes(k);
                    return (
                      <span role="cell" class="knob-cell">
                        <button
                          type="button"
                          class="knob-check"
                          role="checkbox"
                          aria-checked={on()}
                          aria-label={`${t(`personality.mode.${m}`)}: ${t(`personality.knob.${k}`)}`}
                          data-on={on() ? "" : undefined}
                          data-mode={m}
                          disabled={!p().modes}
                          onClick={() => toggleKnob(m, k)}
                        >
                          <svg viewBox="0 0 12 12" aria-hidden="true">
                            <path d="M2.6 6.3l2.2 2.2 4.6-5" />
                          </svg>
                        </button>
                      </span>
                    );
                  }}
                </For>
              </div>
            )}
          </For>
        </div>
        <div class="group-note knob-note">{t("personality.knobsNote")}</div>
      </Group>

      <Group title={t("personality.achievementsTitle")}>
        <Row label={t("personality.achievements")} description={t("personality.achievementsHint")} info={t("personality.achievementsInfo")}>
          <Toggle label={t("personality.achievements")} checked={p().achievements} onChange={(v) => set({ achievements: v })} />
        </Row>
        <div class="trophy-count">{t("personality.earned", { count: String(earned()), total: String(ACHIEVEMENT_IDS.length) })}</div>
        <div class="trophy-grid" data-off={p().achievements ? undefined : ""}>
          <For each={list() ?? []}>
            {(a) => (
              <div class="trophy" data-earned={a.at !== null ? "" : undefined} title={props.store.catalog().t(`achievements.${a.id}.text`)}>
                <span class="trophy-badge" aria-hidden="true">
                  <svg viewBox="0 0 24 24">
                    <path d={GLYPH[a.id] ?? GLYPH.firstMode} />
                  </svg>
                  <Show when={a.at === null}>
                    <span class="trophy-lock">
                      <svg viewBox="0 0 12 12">
                        <path d="M3.8 5.4V4.1a2.2 2.2 0 0 1 4.4 0v1.3M3 5.4h6v4.3H3Z" />
                      </svg>
                    </span>
                  </Show>
                </span>
                <span class="trophy-text">
                  <span class="trophy-title">{props.store.catalog().t(`achievements.${a.id}.title`)}</span>
                  <span class="trophy-sub">
                    {a.at !== null
                      ? props.store.catalog().date(new Date(a.at), { day: "numeric", month: "short", year: "numeric" })
                      : a.goal > 1
                        ? t("personality.progress", { count: String(a.count), goal: String(a.goal) })
                        : props.store.catalog().t(`achievements.${a.id}.text`)}
                  </span>
                </span>
                <Show when={a.at === null && a.goal > 1}>
                  <span class="trophy-bar" aria-hidden="true">
                    <i style={{ width: `${Math.min(100, (a.count / a.goal) * 100)}%` }} />
                  </span>
                </Show>
              </div>
            )}
          </For>
        </div>
      </Group>
    </Page>
  );
}
