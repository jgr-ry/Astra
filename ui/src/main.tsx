// Surface window entry: boot from Rust, then mount the active body.
//
// Everything follows Settings live: language, features, motion, battery saver,
// the drop's shape. Nothing reloads the page (only the developer outline does).
import {
  createEffect,
  createMemo,
  createSignal,
  on as onChange,
  onCleanup,
  untrack,
} from "solid-js";
import { render } from "solid-js/web";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import type { Activity } from "./bodies/bubble/Activity";
import { Bubble } from "./bodies/bubble/Bubble";
import type { Presence } from "./bodies/bubble/presence";
import {
  agentLabelOf,
  callOf,
  countUp,
  createStartTracker,
  DEFAULT_NOTCH,
  meetingOf,
  NOTCH_MAX,
  notchActivities,
  noticeLogoOf,
  phoneProgressOf,
} from "./panel/notch";
import {
  availableViews,
  chooseView,
  dotsUnder,
  tapChoice,
  viewOfActivity,
  type ViewId,
} from "./panel/router";
import { agentView, approvalView } from "./panel/views/Agent";
import { chatView } from "./panel/views/Chat";
import { integrationsView } from "./panel/views/Integrations";
import { buildActions } from "./panel/actions";
import { astraPages } from "./panel/palette";
import { paletteView } from "./panel/views/Palette";
import { systemView } from "./panel/views/System";
import { clockView } from "./panel/views/Clock";
import { noteView } from "./panel/views/Note";
import { timerView, type ReminderDraftText } from "./panel/views/Timer";
import { soundView } from "./panel/views/Sound";
import { createOutputStore } from "./state/output";
import {
  filesView,
  type FileHooks,
} from "./panel/views/Files";
import { createFilesStore } from "./state/files";
import { createShotStore } from "./state/shots";
import { createRecordingStore, recordError } from "./state/recording";
import { shotView } from "./panel/views/Shot";
import { createTodayStore, soonest } from "./state/today";
import { createPhoneStore } from "./state/phone";
import { phoneView } from "./panel/views/Phone";
import { whatsNewView } from "./panel/views/WhatsNew";
import { inUseView } from "./panel/views/InUse";
import { mediaView } from "./panel/views/Media";
import { createFavoriteStore } from "./state/musicFavorite";
import { noticeKind, noticeView, type Notice } from "./panel/views/Notice";
import { arrivedView, notificationsView } from "./panel/views/Notifications";
import { incomingView } from "./panel/views/Call";
import { gameView } from "./panel/views/Game";
import { airpodsView } from "./panel/views/AirPods";
import { homeAlertView, smartHomeView } from "./panel/views/Home";
import { shortcutView } from "./panel/views/Shortcut";
import { voiceView } from "./panel/views/Voice";
import { answerTo, createVoiceStore, type ShowOutcome } from "./state/voice";
import { dropTargetView } from "./panel/views/DropTarget";
import { createAirPodsStore } from "./state/airpods";
import { createNoiseStore } from "./state/noise";
import { createHomeStore } from "./state/home";
import { createShortcutStore } from "./state/shortcut";
import { dropDestination, dropZones, zoneAt, type DropZone } from "./state/dropSend";
import { createSteamStore } from "./state/steam";
import { createPrinterStore, printerActivity } from "./state/printer";
import { printerView } from "./panel/views/Printer";
import { buildActivity, createDevStore, runningBuild, serverActivity } from "./state/dev";
import { devView } from "./panel/views/Dev";
import { nowView, type NowDetail } from "./panel/views/Now";
import { isNowKind, nowDetailOf, nowKeyOf } from "./panel/nowDetails";
import { nearest } from "./shared/countdown";
import { questionView } from "./panel/views/Question";
import type { ViewSpec } from "./panel/Panel";
import { createAgentsStore } from "./state/agents";
import { createChatStore } from "./state/chat";
import { createIntegrationsStore } from "./state/integrations";
import { createLiveStore, liveWords } from "./state/live";
import { createLyricsStore } from "./state/lyrics";
import { createWatchingStore } from "./state/watching";
import { createDictationStore } from "./state/dictation";
import { createInUseStore } from "./state/inUse";
import { createSelectionStore } from "./state/selection";
import { createAwayStore, type BackCard } from "./state/away";
import { backView, cardReady } from "./panel/views/Back";
import { join, joinable } from "./shared/meetings";
import { AI_NAMES } from "./shared/ai";
import { createMediaStore } from "./state/media";
import { createNoteStore } from "./state/note";
import { createRemindersStore } from "./state/reminders";
import { createNotificationsStore } from "./state/notifications";
import { createDigestStore } from "./state/digest";
import type { NotificationsAi } from "./panel/views/Notifications";
import { clock as timerClock, createTimerStore } from "./state/timer";
import { createStopwatchStore } from "./state/stopwatch";
import { createHudStore, sampleHud, undoableRoute, type Hud } from "./state/hud";
import { createMascotStore, previewPose } from "./state/mascot";
import { createDownloadingStore } from "./state/downloading";
import { createDeviceBatteryStore } from "./state/deviceBattery";
import { createIphoneStore, iphoneLow, lowest, openReminders, reminderWhen } from "./state/iphone";
import physics from "./shared/tokens/physics.json";
import {
  airpodsBridge,
  bridge,
  DEFAULT_PERSONALITY,
  iphoneBridge,
  type IphoneReminder,
  phoneBridge,
  remoteBridge,
  pushBridge,
  integrationsBridge,
  FIND_MY_URL,
  type PhoneDevice,
  effectiveLook,
  personalityBridge,
  IS_TAURI,
  isFixedMode,
  liveBridge,
  on,
  paletteBridge,
  settingsBridge,
  snipBridge,
  steamBridge,
  customSoundBridge,
  whatsNewBridge,
  systemBridge,
  voiceBridge,
  type AgentState,
  type AstraMode,
  type AchievementCounter,
  type BootInfo,
  type DisplayMode,
  type FeaturesConfig,
  type MotionPreset,
  type Placement,
  type SettingsSnapshot,
  DEFAULT_FILES,
} from "./shared/bridge";
import { Catalog } from "./shared/i18n";
import { Sounds, type Cue } from "./shared/sound";
import type { SoundEvent } from "./shared/bridge";
import { applyTheme } from "./shared/theme";
import { accentOf, glassOn, glassTint, paintPreviewWallpaper, PREVIEW_WALLPAPER_INFO, previewWallpaper } from "./shared/look";
import { behaveLikeAnApp } from "./shared/appwindow";
import "./global.css";

window.addEventListener(
  "error",
  (e) => void bridge.log("error", `${e.message} @ ${e.filename}:${e.lineno}`),
);
behaveLikeAnApp();
window.addEventListener(
  "unhandledrejection",
  (e) => void bridge.log("error", `unhandled: ${String(e.reason)}`),
);

/** Stand-in placement for `npm run dev` in a browser: the page is the window. */
function browserPlacement(): Placement {
  return {
    bounds: { x: 0, y: 0, width: window.innerWidth, height: 1080 },
    scale: 1,
    windowWidth: window.innerWidth,
    windowHeight: physics.drop.windowHeight,
    seq: 0,
  };
}

const ALL_ON: FeaturesConfig = {
  media: true,
  lyrics: !IS_TAURI,
  agents: true,
  chat: true,
  integrations: true,
  clipboard: true,
  palette: true,
  system: true,
  automations: true,
  // Off until asked for (Rust's default; it needs Windows' permission too); on
  // in the browser preview, to see it.
  notifications: !IS_TAURI,
  screenshots: true,
  downloads: true,
  // Off until asked for; on in the browser preview, to see it.
  phone: !IS_TAURI,
  dictation: true,
  inUse: true,
  selection: true,
  steam: true,
  away: true,
  morning: true,
  record: true,
  airpods: true,
  shortcuts: !IS_TAURI,
  printer: true,
  screenTime: false,
  smartHome: !IS_TAURI,
  wakeWord: !IS_TAURI,
  screenLook: true,
  remote: !IS_TAURI,
  presentation: true,
  output: true,
  // Off until asked for; on in the browser preview, to see «Seguir viendo».
  watching: !IS_TAURI,
};

/** The lyrics switch in the browser preview (no settings there): `?lyrics=on`
 *  or `?lyrics=none` (on, for a song without words) start it on. */
const [previewLyrics, setPreviewLyrics] = createSignal(
  !IS_TAURI && ["on", "none"].includes(new URLSearchParams(location.search).get("lyrics") ?? ""),
);

let revealOnStart: (() => void) | null = null;

/** A stand-in screenshot for the browser preview of its quick alert. */
const PREVIEW_SHOT =
  "data:image/svg+xml," +
  encodeURIComponent(
    '<svg xmlns="http://www.w3.org/2000/svg" width="160" height="100"><defs><linearGradient id="g" x2="1" y2="1"><stop offset="0" stop-color="#5e5ce6"/><stop offset="1" stop-color="#ff375f"/></linearGradient></defs><rect width="160" height="100" fill="url(#g)"/><rect x="14" y="14" width="80" height="54" rx="6" fill="#fff" opacity=".85"/><rect x="104" y="14" width="42" height="72" rx="6" fill="#fff" opacity=".5"/></svg>',
  );

async function main() {
  // Listen for the window's placement *before* asking for the boot info: the
  // drop's driver may place the window in between (at start-up it usually
  // does), and an event sent before anyone listens is lost — the notch would
  // then be drawn for the window's initial size, off centre and deaf to the
  // pointer.
  let latest: Placement | null = null;
  let follow: ((p: Placement) => void) | null = null;
  await on<Placement>("astra://placement", (p) => {
    latest = p;
    follow?.(p);
  });
  // The same for the notes said in the drop: Rust keeps the ones said before
  // the boot info and hands them over with it; one said between that and the
  // page being drawn waits here.
  const earlyNotices: Notice[] = [];
  let hearNotice: ((n: Notice) => void) | null = null;
  await on<Notice>("astra://notice", (n) =>
    hearNotice ? hearNotice(n) : earlyNotices.push(n),
  );
  const boot: BootInfo | null = await bridge.boot();
  const first = boot?.settings ?? null;
  const catalog = new Catalog(
    first?.language.tag ?? navigator.language,
    first?.regionLocale || undefined,
  );
  document.documentElement.lang = catalog.tag;
  applyTheme(first?.appearance.theme ?? "dark");
  const initialPlacement: Placement =
    latest ?? boot?.placement ?? browserPlacement();
  const query = new URLSearchParams(location.search);
  // Browser preview (`?glass`, `?wallpaper=`): a wallpaper behind the drop.
  paintPreviewWallpaper();
  const outline = boot?.outline ?? query.has("outline");
  const root = document.getElementById("root");
  if (!root) return;
  render(() => {
    const [placement, setPlacement] = createSignal<Placement>(initialPlacement);
    follow = setPlacement;
    const [snap, setSnap] = createSignal<SettingsSnapshot | null>(first);
    void on<SettingsSnapshot | null>("astra://settings-changed", (s) => {
      if (!s) return;
      if (s.developer.outline !== outline) {
        location.reload();
        return;
      }
      setSnap(s);
      catalog.setTag(s.language.tag, s.regionLocale || undefined);
      document.documentElement.lang = catalog.tag;
      applyTheme(s.appearance.theme);
    });

    const features = () => snap()?.features ?? ALL_ON;
    const dnd = () => snap()?.general.doNotDisturb ?? false;
    // The mascot, the modes and the achievements (Settings › Personality).
    const personality = () => snap()?.personality ?? DEFAULT_PERSONALITY;
    /** Something worth counting for an achievement (Rust counts it, with them on). */
    const count = (c: AchievementCounter) => {
      if (personality().achievements) void personalityBridge.bump(c);
    };
    /** Counted once per start (a note saved, the words of a song): the first time is what counts. */
    const counted = new Set<AchievementCounter>();
    const countOnce = (c: AchievementCounter) => {
      if (counted.has(c)) return;
      counted.add(c);
      count(c);
    };
    const saving = () => snap()?.device.saving ?? false;
    const reduced = () => {
      const s = snap();
      if (s)
        return (
          s.motion.preset === "reduced" ||
          (s.motion.followSystem && s.systemReducedMotion)
        );
      // Browser preview (no Rust): the browser's own setting.
      return (
        boot?.reducedMotion ??
        window.matchMedia("(prefers-reduced-motion: reduce)").matches
      );
    };
    // Saving battery: no bounce (fewer frames), unless motion is reduced anyway.
    const preset = (): MotionPreset => {
      const p = snap()?.motion.preset ?? "full";
      return saving() && p !== "reduced" ? "minimal" : p;
    };
    // Without a global pointer (Wayland) the drop cannot see the pointer coming: notch only.
    const pagePointer = () => snap()?.platform?.drop === false;
    const mode = (): DisplayMode =>
      pagePointer()
        ? "notch"
        : (snap()?.general.displayMode ??
          (query.has("island")
            ? "island"
            : query.has("notch")
              ? "notch"
              : "bubble"));
    createEffect(() => {
      document.documentElement.toggleAttribute("data-reduced", reduced());
      document.documentElement.toggleAttribute("data-saving", saving());
      // The CSS reads the preset too (list cascades, the view swap's blur).
      document.documentElement.dataset.preset = preset();
    });

    // ── Accessibility and appearance (Settings › Accessibility, › Appearance) ─
    // Text size, contrast and opaque surfaces: the own switches and, when
    // following, Windows' (astra-platform/src/look.rs).
    const look = () => {
      const s = snap();
      return s?.accessibility && s.systemLook
        ? effectiveLook(s.accessibility, s.systemLook)
        : { contrast: false, opaque: false, scale: 1 };
    };
    // The drop's colour: black, white, or white with ASTRA's light theme
    // ("system" theme: Windows', live).
    const lightScheme = window.matchMedia("(prefers-color-scheme: light)");
    const [systemLight, setSystemLight] = createSignal(lightScheme.matches);
    lightScheme.addEventListener("change", (e) => setSystemLight(e.matches));
    const tone = (): "dark" | "light" => {
      const t = snap()?.appearance.dropTone ?? "dark";
      if (t !== "system") return t;
      const theme = snap()?.appearance.theme ?? "dark";
      return theme === "system" ? (systemLight() ? "light" : "dark") : theme;
    };
    // Windows' accent colour, the wallpaper's, or ASTRA's blue (also when
    // Windows has none). The browser preview's `?accent=wallpaper` takes its
    // wallpaper's (`?wallpaper=`).
    const previewWall = previewWallpaper();
    const accent = () =>
      !snap() && previewWall && query.get("accent") === "wallpaper"
        ? PREVIEW_WALLPAPER_INFO[previewWall].accent
        : accentOf(snap());
    // «Liquid Glass» (Appearance), solid with Reduce transparency; its tint
    // stronger over a bright wallpaper so the text keeps reading.
    const glass = () => {
      if (!glassOn(snap())) return null;
      const top =
        snap()?.wallpaper?.topLuminance ??
        (previewWall ? PREVIEW_WALLPAPER_INFO[previewWall].topLuminance : null);
      return { tint: glassTint(tone(), top, look().contrast) };
    };

    // ── Sounds (only when nothing asks for quiet) ─────────────────────────────
    const sounds = new Sounds();
    createEffect(() => {
      sounds.enabled = snap()?.general.sounds ?? true;
      sounds.volume = snap()?.general.soundVolume ?? 40;
    });
    /** A sound for something that happened, unless it is muted (Settings ›
     *  Alerts and quiet) or something asks for quiet: Do not disturb,
     *  Windows' quiet, a game full screen with game mode on. */
    const cue = async (event: SoundEvent, c: Cue) => {
      if (dnd() || !sounds.enabled) return;
      if (snap()?.general.mutedSounds?.includes(event)) return;
      if (await bridge.soundsQuiet()) return;
      // The user's own sound for it, when they chose one (Settings › Sounds).
      const g = snap()?.general;
      const file =
        g?.customSoundsOn !== false ? g?.customSounds?.[event] : undefined;
      if (
        file &&
        (await sounds.playFile(file, () => customSoundBridge.read(event)))
      )
        return;
      sounds.play(c);
    };

    // The view picked with the page dots (or by what just happened), until the
    // drop goes away. Declared before the stores: they may pick one at once.
    const [chosen, setChosen] = createSignal<ViewId | null>(
      (boot?.notices.length ?? 0) > 0 ? "notice" : null,
    );
    const [presence, setPresence] = createSignal<Presence>("hidden");
    const open = () =>
      presence() === "expanded" || presence() === "interactive";
    // Something happened in the background: its view comes first the next
    // time the drop opens. While the panel is open the user is looking at, or
    // typing in, something else: that is never pulled away (the text would be
    // lost and the keystrokes would land in another app).
    let pendingView: ViewId | null = null;
    /** `chosen` was just set from `pendingView`: "hidden" must not clear it. */
    let fromPending = false;
    /** The news were on show in this opening: closing counts as having read them. */
    let newsShown = false;
    /** The same for «Mientras no estabas». */
    let backShown = false;
    /** A Shortcut's note was on show in this opening: closing clears it. */
    let shortcutShown = false;
    const suggest = (view: ViewId) => {
      if (open()) pendingView = view;
      else setChosen(view);
    };

    const media = createMediaStore();
    // «Favorito en Apple Music» (Settings › iPhone › iCloud); the preview: `?media&applemusic`.
    const musicFavorite = createFavoriteStore(media, () => (IS_TAURI ? (snap()?.general.appleMusicFavorite ?? false) : query.has("applemusic")));
    const lyrics = createLyricsStore(media);
    // «Te quedaste en…» (needs Music): «Seguir viendo» when nothing plays.
    // The preview: `?island&watching`.
    const watching = createWatchingStore(() => features().media && features().watching && (IS_TAURI || query.has("watching")));
    // Astro: asleep when nothing happens (and at night), bobbing to the music,
    // cheering and worrying with what happens. `?island&mascot=sleep` (idle,
    // cheer, music, worried, stretch) keeps one pose in a plain browser.
    const mascot = createMascotStore(
      () => ({
        music: features().media && (media.info()?.playing ?? false),
        sleepAtNight: personality().mascotNight,
        nightMode: personality().mode === "night",
      }),
      IS_TAURI ? null : previewPose(query.get("mascot")),
    );
    const dictation = createDictationStore();
    const inUse = createInUseStore();
    // Text selected in the app in front when the palette's shortcut was
    // pressed: only for the palette that shortcut opens.
    const selection = createSelectionStore(() => chosen() === "palette");
    const agents = createAgentsStore(
      () => snap()?.platform?.terminal !== false,
    );
    // The chat: a sound when an answer is ready and the chat is not in view,
    // when an action needs the user (the drop opens on it) or is done, and
    // when files land in its field.
    const chatInView = () => open() && current() === "chat";
    /** When the AI last answered with the chat out of sight («Mientras no estabas»). */
    let replyAt: number | null = null;
    const chat = createChatStore({
      onEvent: (e) => {
        if (e.kind === "done" && e.turn !== 0) count("chat");
        if (e.kind === "done" && e.turn !== 0 && !chatInView()) {
          replyAt = Date.now();
          suggest("chat");
          void cue("chatReply", "message");
        } else if (e.kind === "action" && e.action.status === "ask") {
          void cue("chatAsk", "attention");
          // Asked by voice: the island asks it there (Voice.tsx), not in the chat.
          if (voice.state().phase === "answer") {
            if (!dnd() && !open()) revealPanel();
          } else if (!chatInView()) {
            setChosen("chat");
            if (!dnd()) revealPanel();
          }
        } else if (e.kind === "action" && e.action.status === "done") {
          void cue("chatAction", "action");
        }
      },
      onFiles: () => void cue("chatFiles", "drop"),
    });
    /** Words for the palette to open with («Oye ASTRA, búscame…»). */
    let paletteSeed: string | null = null;
    // «Oye ASTRA» (state/voice.ts): the island opens on the voice; a question
    // goes to the chat (its answer is shown there and read aloud), the screen
    // too when that is what was asked.
    // What the island does itself when asked by «Oye ASTRA» or by «Oye
    // Siri» (crates/astra-app/src/siri.rs, `astra://siri`): the palette,
    // ASTRA's Settings, a capture, recording the screen, a page.
    const islandDoes = (target: string, detail: string | null = null): ShowOutcome => {
        switch (target) {
          case "palette":
            paletteSeed = detail ?? "";
            setChosen("palette");
            return "left";
          case "settings":
            void settingsBridge.open();
            return { done: "astraSettings" };
          case "snip":
            if (!canSnip()) return { error: "noSnip" };
            void snip();
            return "left";
          case "record":
            if (!canRecord()) return { error: "noRecord" };
            if (!recording.busy()) toggleRecord();
            return "left";
          case "recordStop":
            if (!recording.busy()) return { error: "notRecording" };
            recording.stop();
            return { done: "recordStop" };
          default: {
            const view = target as ViewId;
            if (!available().includes(view))
              return { error: "noView", detail: catalog.t(`panel.view.${target}`) };
            if (view === "chat") chat.requestFocus();
            setChosen(view);
            return "left";
          }
        }
    };
    // The question said aloud could not be asked (no picture of the screen, a
    // file refused): said, rather than «Preguntando…» for ever.
    const unanswered = () => {
      const s = voice.state();
      if (s.phase === "answer" && s.writing && !chat.busy())
        voice.setAnswer(catalog.t("voice.error.ai"), false, true);
    };
    const voice = createVoiceStore({
      open: () => {
        setChosen("voice");
        revealPanel();
      },
      close: () => {
        if (open() && current() === "voice") closePanel();
      },
      ask: (q) => void chat.send(q, false, true).finally(unanswered),
      screen: (q) => void lookAtScreen(q).finally(unanswered),
      // The offline commands the island does itself.
      show: (target, detail) => islandDoes(target, detail),
      launch: async (app) => (await paletteBridge.launch(app.id)).ok,
      answer: (id, a) => void chat.answer(id, a),
      chime: () => {
        if (!dnd() && sounds.enabled) sounds.play("notice");
      },
    });
    // The orb listens and speaks with the voice.
    const voicePose = (): "listening" | "speaking" | null => {
      const v = voice.state();
      if (v.phase === "listening") return "listening";
      if (v.speaking || (v.phase === "answer" && v.writing)) return "speaking";
      return null;
    };
    // The chat's answer to the question said aloud, as it is written.
    // (The answer to the question before it is not this one's.)
    let askedAfter = 0;
    createEffect(() => {
      if (voice.state().phase !== "answer") {
        askedAfter = untrack(() => chat.messages().at(-1)?.id ?? 0);
        return;
      }
      const last = answerTo(chat.messages(), askedAfter);
      if (!last) return;
      if (last.status === "error")
        voice.setAnswer(catalog.t("voice.error.ai"), false, true);
      else voice.setAnswer(last.text, last.status === "streaming");
      // An action the AI asks for on the way: allowed (or not) in the island.
      voice.setConfirm(last.actions?.find((a) => a.status === "ask") ?? null);
    });
    // «¿Qué hay en pantalla?» (its shortcut, the palette, or by voice): the
    // screen under the pointer, without ASTRA, into the chat's field with a
    // question that suits it — sent only when the user sends it, or at once
    // with the question just said aloud.
    let looking = false;
    const lookAtScreen = async (spoken?: string) => {
      if (looking || !features().chat || !features().screenLook) return;
      looking = true;
      const hide = snap()?.platform?.capture === "hide";
      const root = document.documentElement;
      try {
        if (!spoken && open() && current() === "palette") {
          closePanel();
          await new Promise((r) => window.setTimeout(r, 260));
        }
        if (hide) {
          root.style.visibility = "hidden";
          await new Promise((r) =>
            requestAnimationFrame(() =>
              requestAnimationFrame(() => window.setTimeout(r, 30)),
            ),
          );
        }
        const r = await voiceBridge.screenLook();
        if (hide) root.style.visibility = "";
        if (!r.ok) {
          setNotices((l) =>
            [
              {
                id: `screen-${Date.now()}`,
                title: catalog.t("voice.screen.failedTitle"),
                text: catalog.t("voice.screen.failed"),
              },
              ...l,
            ].slice(0, 5),
          );
          suggest("notice");
          if (!dnd()) revealPanel();
          return;
        }
        chat.attach(r.value.file);
        if (spoken) {
          await chat.send(spoken, true);
          return;
        }
        chat.setDraft(catalog.t(`voice.screen.question.${r.value.context}`));
        chat.requestFocus();
        setChosen("chat");
        revealPanel();
      } finally {
        root.style.visibility = "";
        looking = false;
      }
    };
    // A notification arrived: the drop opens on it alone (or on the list, or
    // stays closed with the notch's dot: Settings › Alerts and quiet).
    const notifications = createNotificationsStore(
      catalog,
      () => {
        const arrival = snap()?.notifications.arrival ?? "one";
        if (arrival === "one") suggest("arrived");
        else if (arrival === "list") suggest("notifications");
        void cue("notification", "notification");
        // Browser preview (`?otp`, `?iphone=otp`): the drop opens on it, as Rust opens it.
        if (
          !IS_TAURI &&
          (query.has("otp") ||
            query.has("reply") ||
            query.get("iphone") === "otp")
        )
          revealPanel(window.innerWidth / 2);
      },
      // A call ringing (Rust opens the drop on it): its page, at once — even
      // over another page open, but never over one being typed in. No sound:
      // the app rings.
      () => {
        if (!open()) setChosen("incoming");
        else
          queueMicrotask(() =>
            ["chat", "palette", "note"].includes(current())
              ? (pendingView = "incoming")
              : setChosen("incoming"),
          );
      },
    );
    // Steam told something (a game ready, a session over): its page, like an arrival.
    const steam = createSteamStore(() => suggest("game"));
    // Browser preview of a card told once (`?airpods`, `?shortcut`): the drop opens on it.
    const previewOpen = () => {
      if (!IS_TAURI)
        window.setTimeout(() => revealPanel(window.innerWidth / 2), 300);
    };
    // A printer that needs a hand (no paper, a jam…): its card, with "Ver cola" (Rust opens the drop).
    // «Para programar» (Settings › Agentes de código): Rust sends nothing
    // while both switches are off. The preview: `?island&dev`.
    const dev = createDevStore();
    // «En curso»: which thing going on was tapped (its card is built below,
    // once the island's activities are known). Preview:
    // `?island&steam&now=steam&open=now` (or download, recording, live:<id>…).
    const [nowKey, setNowKey] = createSignal<string | null>(!IS_TAURI ? query.get("now") : null);
    const printer = createPrinterStore(() => {
      if (!features().printer) return;
      suggest("printer");
      previewOpen();
    });
    // AirPods: their case opened nearby (or they connected): the battery card (Rust opens the drop).
    const airpods = createAirPodsStore(() => {
      suggest("airpods");
      previewOpen();
    });
    // An iPhone Shortcut sent a note, a link or the clipboard (Rust opens the drop).
    const shortcut = createShortcutStore(() => {
      suggest("shortcut");
      void cue("notice", "notice");
      previewOpen();
    });
    // The smart home (Home Assistant): a watched sensor alerted (a door, the
    // doorbell): its card (Rust opens the drop, unless quiet).
    const home = createHomeStore(() => {
      suggest("homeAlert");
      void cue("notice", "notice");
      previewOpen();
    });
    // Browser preview of the Sound page with its outputs (`?sound`): the drop opens on it.
    if (!IS_TAURI && query.has("sound")) {
      queueMicrotask(() => {
        setChosen("sound");
        previewOpen();
      });
    }
    // Browser preview of any page (`?open=clock`, `?open=music`…): the drop opens on it.
    const openPreview = !IS_TAURI ? query.get("open") : null;
    if (openPreview) {
      queueMicrotask(() => {
        setChosen(openPreview as ViewId);
        previewOpen();
      });
    }
    // Browser preview of the Casa page (`?home`, no alert): the drop opens on it.
    if (!IS_TAURI && query.has("home") && !home.alert()) {
      queueMicrotask(() => {
        setChosen("smartHome");
        previewOpen();
      });
    }
    // The call stopped ringing (answered, declined, gone): its page goes, and
    // the drop it opened closes.
    createEffect(
      onChange(
        () => notifications.rung()?.id ?? null,
        (id, prev) => {
          if (
            id !== null ||
            prev === null ||
            prev === undefined ||
            chosen() !== "incoming"
          )
            return;
          setChosen(null);
          if (open()) closePanel();
        },
      ),
    );
    // The timer: when its time comes Rust opens the drop; its page shows and it rings.
    const timer = createTimerStore(() => {
      suggest("timer");
      void cue("timerDone", "timer");
      mascot.cheer();
      count("timer");
    });
    // Reminders (listed under the timer; one typed in the palette lands there
    // half-written when it could not be read) and the quick note (opened to
    // type by its shortcut or from the palette).
    // The stopwatch beside it (M-5).
    const stopwatch = createStopwatchStore();
    // A browser download going on, and Bluetooth devices low on battery (M-5).
    const downloading = createDownloadingStore();
    const deviceBattery = createDeviceBatteryStore();
    // The iPhone's battery, from its Shortcut (Settings › iPhone): beside them.
    const iphone = createIphoneStore();
    const reminders = createRemindersStore();
    const [reminderDraft, setReminderDraft] =
      createSignal<ReminderDraftText | null>(null);
    const note = createNoteStore();
    const [noteFocus, setNoteFocus] = createSignal(false);
    const openNote = () => {
      setChosen("note");
      setNoteFocus(true);
    };
    /** «Para el iPhone»: the quick note, saved first, waits for the iPhone's
     *  Notes (Rust says so in the island). False when it could not. */
    const noteToIphone = async (): Promise<boolean> => {
      await note.flush();
      return (await iphoneBridge.noteQueue()).ok;
    };
    /** When an iPhone reminder is due, in words ("Vencido", "Hoy", "Mañana 9:00"). */
    const reminderWords = (r: IphoneReminder, now: number): string => {
      const w = reminderWhen(r, now);
      if (w === "none" || r.due === null) return "";
      if (w === "overdue") return catalog.t("today.reminderOverdue");
      const time = r.allDay ? "" : catalog.date(r.due, { hour: "numeric", minute: "2-digit" });
      if (w === "today") return time ? `${catalog.t("today.today")} ${time}` : catalog.t("today.today");
      if (w === "tomorrow") return time ? `${catalog.t("today.tomorrow")} ${time}` : catalog.t("today.tomorrow");
      return catalog.date(r.due, { weekday: "short", day: "numeric" });
    };
    // Snipping: the panel closes, the drop's page hides itself where the
    // system cannot leave it out of a capture, and the layer opens; the
    // capture lands with the screenshots (and so in Files) by itself.
    const canSnip = () => features().screenshots && !!snap()?.platform?.capture;
    let snipping = false;
    const snip = async () => {
      if (snipping || !canSnip()) return;
      snipping = true;
      closePanel();
      const hide = snap()?.platform?.capture === "hide";
      const root = document.documentElement;
      try {
        // The panel's close has gone by; then, where needed, out of the picture.
        await new Promise((r) => window.setTimeout(r, 260));
        if (hide) root.style.visibility = "hidden";
        const r = await snipBridge.start();
        if (!r.ok && r.error !== "busy") {
          void bridge.log("warn", `snip: ${r.error}`);
          // Said in the drop, as a note: the capture did not happen.
          const why = r.error === "folder" ? "folder" : "capture";
          setNotices((l) =>
            [
              {
                id: `snip-${Date.now()}`,
                title: catalog.t("snip.failedTitle"),
                text: catalog.t(`snip.failed.${why}`),
              },
              ...l,
            ].slice(0, 5),
          );
          suggest("notice");
          if (!dnd()) revealPanel();
        }
      } finally {
        if (hide) root.style.visibility = "";
        snipping = false;
      }
    };
    // The weather and the next events (Today), and a clock for "in 8 min" in
    // the notch that ticks only while an event is less than an hour away.
    const today = createTodayStore();
    const [minute, setMinute] = createSignal(Date.now());
    createEffect(() => {
      minute();
      const n = Date.now();
      const next = Math.min(
        ...today()
          .events.filter((e) => !e.allDay && e.start > n)
          .map((e) => e.start),
      );
      if (!Number.isFinite(next)) return;
      // Every half minute within the hour before the next event; until then
      // one wake-up when that hour starts (the calendars may not be read again
      // before it: every 60 minutes while saving battery).
      const wait = next - n < 3_600_000 ? 30_000 : next - n - 3_600_000 + 1_000;
      const timer = window.setTimeout(() => setMinute(Date.now()), wait);
      onCleanup(() => window.clearTimeout(timer));
    });
    // A screenshot or a download arrived: the drop opens on it (Rust opens it).
    const files = createFilesStore((f) => {
      suggest("fileArrived");
      void cue("fileArrived", "drop");
      // A download done: Astro jumps for joy; a screenshot counts.
      if (f.source === "download") mascot.cheer();
      else mascot.poke();
      if (f.source === "screenshot") count("screenshot");
    });
    // A new capture with its actions (Settings › Top › "After a screenshot"):
    // the drop opens on its thumbnail (Rust opens it); a screen recording
    // just saved shows the same way.
    const shots = createShotStore(() => {
      // Already on show (a recording being saved): it updates in place.
      if (!(open() && current() === "shot")) suggest("shot");
      void cue("fileArrived", "drop");
      // Browser preview (`?shot`): the drop opens on it, as Rust would.
      if (!IS_TAURI) window.setTimeout(() => revealPanel(), 400);
    });
    // Recording the screen (Windows): the red dot and the time in the closed
    // notch or island; what went wrong is said in the drop, as a note.
    const recording = createRecordingStore((st) => {
      const failed = !!st.error;
      const text = failed
        ? catalog.t(`record.failed.${recordError(st.error ?? "")}`)
        : catalog.t(
            `record.stopped.${st.why === "diskFull" ? "diskFull" : "maxLength"}`,
          );
      setNotices((l) =>
        [
          {
            id: `record-${Date.now()}`,
            title: catalog.t(
              failed ? "record.failedTitle" : "record.stoppedTitle",
            ),
            text,
          },
          ...l,
        ].slice(0, 5),
      );
      // A recording that stopped by itself shows anyway (its thumbnail): the note waits in the notch.
      if (failed) {
        suggest("notice");
        if (!dnd()) revealPanel();
      }
    });
    const canRecord = () =>
      features().record &&
      recording.available() &&
      snap()?.platform?.record !== false;
    /** Starts recording, or stops the one going on (its thumbnail then shows). */
    const toggleRecord = () => {
      if (recording.busy()) {
        recording.stop();
        suggest("shot");
      } else if (recording.status().state === "idle" && canRecord()) {
        closePanel();
        void recording.start();
      }
    };
    // Quick alerts (M-6): a moment in the closed notch or island (Rust picks
    // what may show); never over the open panel, gone as it opens.
    const hud = createHudStore(
      () => isFixedMode(mode()) && !open(),
      (path) => files.thumb(path),
    );
    createEffect(() => {
      if (open()) hud.clear();
    });
    // Browser preview: `?island&hud=volume` (or mute, mic, bt, output, caps, num, dnd, shot, copied) keeps one on show.
    const previewHud = sampleHud(query.get("hud"), PREVIEW_SHOT);
    if (previewHud && !query.has("cycle")) hud.pin(previewHud);
    // `?island&hud=airpods&cycle`: the AirPods pill comes and goes (its entrance and exit), again and again.
    if (!IS_TAURI && query.has("cycle")) {
      const sample = sampleHud(query.get("hud") || "airpods", PREVIEW_SHOT);
      if (sample) {
        const play = () => hud.show(sample);
        window.setTimeout(play, 600);
        window.setInterval(play, 6000);
      }
    }
    // A mode switched (`astra://mode`) or an achievement earned (`astra://achievement`):
    // a bouncy moment in the island, and Astro cheers for the achievement.
    // «Oye Siri» or the Apple Watch asked for one of the island's own
    // (recording, a capture, the palette): as if said to «Oye ASTRA».
    void on<{ target: string }>("astra://siri", (e) => {
      const r = islandDoes(e.target);
      if (e.target === "palette" && r === "left") revealPanel();
    });
    // Each also has its own switch among the island's alerts (Settings › Arriba).
    const quickOn = (k: "mode" | "achievement") => snap()?.general.quick?.[k] !== false;
    void on<{ mode: AstraMode }>("astra://mode", (e) => {
      mascot.poke();
      if (quickOn("mode")) hud.show({ kind: "mode", mode: e.mode });
    });
    void on<{ id: string }>("astra://achievement", (e) => {
      if (!personality().achievements) return;
      mascot.cheer();
      if (quickOn("achievement")) hud.show({ kind: "achievement", id: e.id });
    });
    // Settings' «Probar»: one alert's sample, whatever its switch.
    void on<string>("astra://hud-try", (name) => {
      const h = sampleHud(name);
      if (h) hud.show(h);
    });
    // Browser preview: `?island&mode=juego` (or game, work, night…) and `?island&achievement` (`=firstAgent`…).
    if (!IS_TAURI) {
      const modeName = query.get("mode");
      const alias: Record<string, AstraMode> = {
        juego: "game",
        trabajo: "work",
        noche: "night",
        game: "game",
        work: "work",
        night: "night",
        normal: "normal",
      };
      const sample: Hud | null =
        modeName && alias[modeName]
          ? { kind: "mode", mode: alias[modeName] }
          : query.has("achievement")
            ? {
                kind: "achievement",
                id: query.get("achievement") || "firstAgent",
              }
            : null;
      if (sample) hud.pin(sample);
    }
    // The phone (LocalSend): an offer or a message opens the drop on it (Rust opens it).
    const phone = createPhoneStore(() => {
      suggest("phone");
      void cue("phoneOffer", "attention");
    });
    // An update's news: shown once (the drop comes out for it at start).
    const [news, setNews] = createSignal<string | null>(null);
    void whatsNewBridge.pending().then((v) => v && setNews(v));
    // Browser preview: `?news` shows a version's news (`?news=0.6.0`; 0.2.0 by default).
    if (!IS_TAURI && new URLSearchParams(location.search).has("news"))
      setNews(new URLSearchParams(location.search).get("news") || "0.2.0");
    // Something happened in an integration: its tiles come first when the drop opens.
    const integrations = createIntegrationsStore((_, what) => {
      suggest("integrations");
      void cue("integration", what.success ? "success" : "error");
    });
    // Live integrations on the island (a run, a deploy, a payment, a booking):
    // a short sound with each piece of news.
    const live = createLiveStore(
      (n) => void cue("integration", n.tone === "ok" ? "success" : "error"),
      () => features().integrations,
    );

    // Coding agents: a sound for what needs you and for what is done.
    let lastApproval: string | null = null;
    createEffect(() => {
      const a = agents.approval() ?? agents.question();
      if (a && a.requestId !== lastApproval)
        void cue("agentNeeds", "attention");
      lastApproval = a?.requestId ?? null;
    });
    const seen = new Map<string, AgentState>();
    createEffect(() => {
      for (const s of agents.sessions()) {
        const before = seen.get(s.id);
        if (before !== undefined && before !== s.state) {
          if (s.state === "question") void cue("agentNeeds", "attention");
          else if (s.state === "finished") {
            void cue("agentFinished", "finished");
            mascot.cheer();
            count("agent");
          } else if (s.state === "error" || s.state === "rateLimited") {
            void cue("agentError", "error");
            mascot.worried();
          }
        }
        seen.set(s.id, s.state);
      }
    });

    // Browser preview: Ctrl+K stands in for the global shortcut.
    if (!IS_TAURI) {
      window.addEventListener("keydown", (e) => {
        if (e.ctrlKey && e.key.toLowerCase() === "k") {
          e.preventDefault();
          setChosen("palette");
          revealPanel(window.innerWidth / 2);
        }
      });
    }
    // Notes from automations wait in the drop until dismissed; a rule can also
    // open the drop on a view.
    const [notices, setNotices] = createSignal<Notice[]>(
      // `?notice=find` (browser preview): «Buscar mi iPhone» just went.
      !IS_TAURI && query.get("notice") === "find"
        ? [{ id: "find-preview", title: catalog.t("push.sentTitle"), text: catalog.t("push.sentText"), find: true }]
        : (boot?.notices ?? []).slice(0, 5),
    );
    // A reminder of an event (Today) and one of the user's own have sounds of their own in Settings.
    const noticeSound = (id: string): SoundEvent =>
      id.startsWith("event-")
        ? "eventSoon"
        : id.startsWith("reminder-")
          ? "reminder"
          : "notice";
    /** When each note came («Mientras no estabas» says only what came while away). */
    const noticeTimes = new Map<string, number>();
    hearNotice = (n) => {
      noticeTimes.set(n.id, Date.now());
      setNotices((l) => [n, ...l].slice(0, 5));
      mascot.poke();
      suggest("notice");
      void cue(noticeSound(n.id), "notice");
    };
    earlyNotices.splice(0).forEach(hearNotice);
    // Back after ten minutes or more: what arrived meanwhile, from what the
    // drop already holds; the first time back each morning, the day ahead too.
    const startedAt = performance.now();
    // The AI on notifications (Settings › Notifications): the summary. It
    // needs its switch and the chat on.
    const digest = createDigestStore();
    onCleanup(() => digest.dispose());
    const nc = () => snap()?.notifications;
    const notifAi: NotificationsAi = {
      digest,
      summary: () =>
        features().notifications &&
        features().chat &&
        (nc()?.aiSummary ?? true),
    };
    // `?summary` in a plain browser: a summary written at once (in the page
    // back after being away with `?back`, else in the list).
    if (!IS_TAURI && query.has("summary"))
      window.setTimeout(() => {
        const back = query.has("back");
        digest.ask(back ? "back" : "list", null, false);
        if (!back) {
          setChosen("notifications");
          revealPanel(window.innerWidth / 2);
        }
      }, 900);
    const away = createAwayStore({
      sources: {
        notifications: () =>
          features().notifications ? notifications.items() : [],
        sessions: () => (features().agents ? agents.sessions() : []),
        files: () => files.items(),
        notices: () =>
          notices().map((n) => ({ ...n, at: noticeTimes.get(n.id) ?? 0 })),
        chatReplyAt: () => replyAt,
      },
      wanted: () => ({ away: features().away, morning: features().morning }),
      // A morning with nothing to say yet (the weather still coming at
      // start-up) waits a minute for it; then it is not worth a card.
      onCard: (card) =>
        window.setTimeout(
          () => away.card() === card && !backReady() && away.dismiss(),
          60_000,
        ),
    });
    const backReady = () =>
      cardReady(away.card(), today(), reminders.list(), Date.now());
    // The drop comes out once for each card, as soon as it is worth it.
    let backFor: BackCard | null = null;
    createEffect(() => {
      const card = away.card();
      if (!card || card === backFor || !backReady()) return;
      backFor = card;
      suggest("back");
      // «Hola de nuevo» greets in the island instead: its tap opens the page.
      if (card.greeted) return;
      // Just started: the drop is placed first (as for the notes of a start).
      if (!dnd())
        window.setTimeout(
          () => revealPanel(),
          performance.now() - startedAt < 5_000 ? 1_200 : 0,
        );
    });
    // One due while ASTRA was closed rings as it is shown (start-up fixes do not).
    const dueAtStart = (boot?.notices ?? []).find(
      (n) => noticeSound(n.id) !== "notice",
    );
    if (dueAtStart) void cue(noticeSound(dueAtStart.id), "notice");
    // An automation's "show this page": like anything else from the background,
    // it never pulls the panel away from what the user is looking at or typing in.
    void on<{ view: ViewId }>("astra://show-view", (e) => suggest(e.view));
    // The global shortcut opens the drop on the command palette.
    void on<{ action: string }>("astra://hotkey", (e) => {
      if (e.action === "palette" && features().palette) {
        // The text selected now comes next (or nothing): never the last one.
        selection.clear();
        setChosen("palette");
      }
      if (e.action === "note") openNote();
      if (e.action === "screen") void lookAtScreen();
    });
    // Browser preview: `?screen` (or `?screen=code|general`) shows the chat with a capture and its question.
    if (!IS_TAURI && query.has("screen")) {
      const ctx = query.get("screen") || "error";
      chat.attach({
        path: "/preview/screenshot.png",
        name: "screenshot 2026-12-05 10.42.07.png",
        kind: "screen",
        size: 412_000,
        preview: PREVIEW_SHOT,
      });
      chat.setDraft(
        catalog.t(
          `voice.screen.question.${["error", "code", "general"].includes(ctx) ? ctx : "error"}`,
        ),
      );
      setChosen("chat");
      window.setTimeout(() => revealPanel(window.innerWidth / 2), 300);
    }
    let closePanel = () => {};
    let revealPanel: (x?: number) => void = () => {};
    revealOnStart = () => revealPanel();
    // Files dragged up to the drop: the tray keeps them at hand, the chat takes
    // them to ask about, the phone gets them (ADR 0021, 0026) — each a target
    // while it is on. With the chat already open they go to the chat, and with
    // only the chat on it opens for them, ready to ask.
    const [dragging, setDragging] = createSignal(false);
    const phoneReady = () => features().phone && phone.payload().on;
    const filesPrefs = () => snap()?.general.files ?? DEFAULT_FILES;
    const [dropDevice, setDropDevice] = createSignal<
      PhoneDevice | null | undefined
    >(undefined);
    const [dropZone, setDropZone] = createSignal<DropZone | null>(null);
    const [dropCount, setDropCount] = createSignal(0);
    const zones = createMemo(() =>
      dropZones({
        tray: filesPrefs().tray,
        chat: features().chat,
        phone: phoneReady() || (!IS_TAURI && query.has("drop")),
      }),
    );
    /** The targets are shown for this drag (null: it goes to the chat). */
    let choosing = false;
    let before: ViewId | null = null;
    /** Files dropped for the phone: straight to the device shown, or the picker. */
    const sendDropped = async (paths: string[]) => {
      const device = dropDevice();
      if (device) {
        const r = await phoneBridge.send(device.id, paths);
        if (r.ok) {
          setChosen("phone");
          return;
        }
      }
      phone.pick(paths);
      setChosen("phone");
    };
    // Browser preview: `?drop` (or `?drop=tray|phone|chat`) shows the targets of files dragged in.
    if (!IS_TAURI && query.has("drop")) {
      setDropDevice({
        id: "A",
        name: "iPhone de Jose",
        model: "iPhone",
        kind: "mobile",
      });
      setDropCount(2);
      const z = query.get("drop");
      setDropZone(z === "tray" || z === "phone" || z === "chat" ? z : null);
      setChosen("dropTarget");
      previewOpen();
    }
    if (IS_TAURI) {
      void getCurrentWebview().onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "enter") {
          const inChat = open() && current() === "chat" && features().chat;
          const only = zones().length === 1 ? zones()[0] : null;
          choosing = zones().length > 0 && !inChat && only !== "chat";
          if (choosing) {
            before = open() ? chosen() : null;
            setDropCount(p.paths.length);
            setDropZone(null);
            setDropDevice(undefined);
            if (phoneReady()) void phoneBridge.dropTarget().then((d) => setDropDevice(d ?? null));
            setChosen("dropTarget");
            revealPanel();
          }
        }
        if (choosing) {
          const scale = window.devicePixelRatio || 1;
          if (p.type === "enter") {
            if (features().chat) chat.setDragging(p.paths);
          } else if (p.type === "over") {
            setDropZone(
              zoneAt(p.position.x, p.position.y, scale) ?? dropZone(),
            );
          } else if (p.type === "drop") {
            choosing = false;
            const to = dropDestination(
              zoneAt(p.position.x, p.position.y, scale),
              dropZone(),
              zones(),
            );
            chat.setDragging(null);
            if (to === "tray") {
              setChosen("files");
              void files.keep("tray", p.paths, true).then((r) => {
                if (!r.ok) filesPage.say(r.error);
              });
            } else if (to === "chat") {
              void chat.attachDropped(p.paths);
              setChosen("chat");
            } else if (to === "phone") void sendDropped(p.paths);
            else setChosen(before);
          } else if (p.type === "leave") {
            choosing = false;
            chat.setDragging(null);
            setChosen(before);
          }
          return;
        }
        if (!features().chat) return;
        if (p.type === "enter") {
          // What is coming: names now, kind and pictures as Rust reads them.
          chat.setDragging(p.paths);
          setDragging(true);
          setChosen("chat");
          revealPanel();
        } else if (p.type === "drop") {
          setDragging(false);
          chat.setDragging(null);
          // Added to the files waiting in the field: the conversation goes on.
          void chat.attachDropped(p.paths);
          setChosen("chat");
        } else if (p.type === "leave") {
          setDragging(false);
          chat.setDragging(null);
        }
      });
    }
    const available = createMemo(() =>
      availableViews(
        {
          approval: features().agents && agents.approval() !== null,
          question: features().agents && agents.question() !== null,
          agent: features().agents && agents.active(),
          media: features().media && (media.info() !== null || watching.items().length > 0),
          dev: dev.now().servers.length > 0 || dev.now().builds.length > 0,
          now: nowKey() !== null,
          integrations: features().integrations && integrations.any(),
          smartHome: features().smartHome && home.tiles().length > 0,
          notice: notices().length > 0,
          notifications:
            features().notifications && notifications.items().length > 0,
          system: features().system,
          chat: features().chat,
          sound: snap()?.platform?.sound ?? !IS_TAURI,
          files:
            features().screenshots ||
            features().downloads ||
            features().phone ||
            filesPrefs().tray ||
            filesPrefs().folders.length > 0,
          phone: features().phone && phone.busy(),
          whatsNew: news() !== null,
          back: backReady(),
          // A call going on (its page first) and the dot's apps (a page too).
          call:
            features().inUse &&
            callOf(inUse.now(), inUse.firstSeen, Date.now()) !== null,
          inUse:
            features().inUse &&
            inUse.now().camera.length + inUse.now().microphone.length > 0,
        },
        snap()?.general.pages,
        chosen(),
      ),
    );
    const current = createMemo(() =>
      chooseView(available(), chosen(), {
        arrived: notifications.latest() !== null,
        fileArrived: files.arrived() !== null,
        ringing: notifications.rung() !== null,
        game: steam.told() !== null,
        shot: shots.current() !== null || recording.status().state === "saving",
        airpods: airpods.card() !== null,
        shortcut: shortcut.pushed() !== null,
        printing: features().printer && printer.now() !== null,
        homeAlert: features().smartHome && home.alert() !== null,
        voice: voice.state().phase !== "idle",
      }),
    );
    /** The capture whose thumbnail was on show in this opening: it goes when the drop closes. */
    let shotShown: number | null = null;
    // Achievements counted from what the drop already knows.
    createEffect(
      onChange(
        () => open() && current() === "palette",
        (on, before) => on && !before && count("palette"),
      ),
    );
    // "Salida de sonido": the outputs, read as the palette opens (the Sound
    // page reads them itself while it shows).
    const outputs = createOutputStore(
      () => features().output && (snap()?.platform?.sound ?? !IS_TAURI),
    );
    // The AirPods' listening mode (experimental; where ASTRA can set it).
    const noise = createNoiseStore(() => snap()?.general.airpodsNoise ?? !IS_TAURI);
    createEffect(
      onChange(
        () => open() && current() === "palette",
        (on, before) => {
          if (on && !before) {
            void outputs.refresh();
            void noise.refresh();
          }
        },
      ),
    );
    createEffect(
      onChange(
        () =>
          open() && (current() === "notifications" || current() === "arrived"),
        (on, before) => on && !before && count("notice"),
      ),
    );
    createEffect(
      onChange(dnd, (on, before) => on && before === false && count("dnd")),
    );
    createEffect(() => {
      if (features().lyrics && media.info()?.playing && lyrics.current())
        countOnce("lyrics");
    });
    // The news, once on show in an open panel, count as read when the panel
    // closes (however it closes): not shown again at the next start. Watched
    // as an effect, not only on presence changes: the news page may become
    // the current one a moment after the panel opened (its data arriving).
    createEffect(() => {
      if (open() && current() === "shortcut") shortcutShown = true;
      if (open() && current() === "whatsNew") newsShown = true;
      if (open() && current() === "back") backShown = true;
      if (open() && current() === "shot")
        shotShown = shots.current()?.id ?? null;
    });

    // Notch mode: what the closed notch shows — an agent waiting for an
    // answer first, then the user's items in the user's order (panel/notch.ts).
    const notchItems = () => snap()?.general.notchItems ?? DEFAULT_NOTCH;
    // The time for the notch, kept only while the clock is one of its items.
    const [time, setTime] = createSignal("");
    createEffect(() => {
      if (
        !isFixedMode(mode()) ||
        !notchItems().some((i) => i.id === "clock" && i.visible)
      )
        return;
      let timer = 0;
      const tick = () => {
        setTime(
          catalog.date(new Date(), { hour: "numeric", minute: "2-digit" }),
        );
        // Again just after the next minute starts.
        timer = window.setTimeout(tick, 60_500 - (Date.now() % 60_000));
      };
      tick();
      onCleanup(() => window.clearTimeout(timer));
    });
    // A call going on (an app using the microphone or the camera, ASTRA's own
    // dictation aside): only with the camera and microphone feature on.
    const call = createMemo(() =>
      features().inUse
        ? callOf(inUse.now(), inUse.firstSeen, Date.now())
        : null,
    );
    // What counts up in the closed notch or island (a call, the stopwatch)
    // ticks once a second, a meeting going on every half minute — only while
    // the closed shape shows it: nothing at rest, nothing while open.
    const [second, setSecond] = createSignal(Date.now());
    createEffect(() => {
      if (!isFixedMode(mode()) || open()) return;
      minute();
      const shown = (id: string) =>
        notchItems().some((i) => i.id === id && i.visible);
      const fast =
        (shown("call") && call() !== null) ||
        (shown("stopwatch") && stopwatch.view().state === "running") ||
        (shown("recording") && recording.busy());
      const n = Date.now();
      const live =
        shown("meeting") &&
        today().events.some((e) => !e.allDay && e.start <= n && n < e.end);
      if (!fast && !live) return;
      setSecond(Date.now());
      const id = window.setInterval(
        () => setSecond(Date.now()),
        fast ? 1000 : 30_000,
      );
      onCleanup(() => window.clearInterval(id));
    });
    // How many things the notch or island shows at once (Settings › Drop); `?max=3` in a plain browser.
    const notchMax = () =>
      snap()?.general.notchMax ??
      (Number(query.get("max")) || NOTCH_MAX.default);
    // The most recently started thing in the middle (Settings › Top, on by
    // default; `?recent=0` in a plain browser): when each one started.
    const recentFirst = () =>
      snap()?.general.notchRecentFirst ?? query.get("recent") !== "0";
    const starts = createStartTracker();
    const activities = createMemo<{
      primary: Activity | null;
      others: Activity[];
    }>(() => {
      const f = features();
      const m = media.info();
      const at = Math.max(second(), Date.now());
      return notchActivities(
        {
          attention:
            f.agents &&
            (agents.approval() !== null || agents.question() !== null),
          agents: f.agents ? agents.sessions().map((s) => s.state) : [],
          agentLabel: f.agents ? agentLabelOf(agents.sessions()) : null,
          notices:
            notices().length > 0 ||
            (f.notifications && notifications.unread() > 0),
          noticeOf: (() => {
            const first = notices()[0];
            const k = first ? noticeKind(first.id) : "note";
            return k === "note" || k === "find" ? null : k;
          })(),
          // Unread notifications: the newest one's app logo, not a generic glyph.
          noticeLogo: f.notifications
            ? noticeLogoOf(
                notices().length,
                notifications.unread(),
                notifications.items()[0],
                (id) => notifications.icon(id),
              )
            : null,
          media:
            f.media && m?.playing
              ? {
                  artwork: media.artwork(),
                  accent: media.accent(),
                  lyric: f.lyrics ? lyrics.current() : null,
                }
              : null,
          time: time(),
          timer:
            timer.view().state === "running" || timer.view().state === "paused"
              ? {
                  left: timerClock(timer.left()),
                  done: timer.done(),
                  paused: timer.view().state === "paused",
                }
              : null,
          call: (() => {
            const c = call();
            return c
              ? { name: c.name, elapsed: countUp(at - c.since), video: c.video }
              : null;
          })(),
          // A call ringing (not with Do not disturb: it stays a missed call), one missed.
          ring: (() => {
            const r =
              f.notifications && !dnd() ? notifications.ringing() : null;
            return r ? { name: r.who, video: r.video } : null;
          })(),
          missedCall: (() => {
            const m = f.notifications ? notifications.missed() : null;
            return m ? { name: m.who } : null;
          })(),
          meeting: (() => {
            const mt = meetingOf(today().events, Math.max(minute(), at));
            return mt
              ? {
                  title: mt.event.title,
                  text: catalog.t(
                    mt.live ? "bubble.meeting.left" : "bubble.meeting.in",
                    { count: mt.minutes },
                  ),
                  live: mt.live,
                }
              : null;
          })(),
          stopwatch:
            stopwatch.view().state === "running"
              ? { elapsed: countUp(stopwatch.elapsed(at)) }
              : null,
          recording: (() => {
            const st = recording.status().state;
            if (st === "idle") return null;
            return {
              elapsed: countUp(recording.elapsed(at)),
              saving: st === "saving",
            };
          })(),
          download: (() => {
            const d = f.downloads ? downloading.now() : null;
            return d
              ? {
                  name: d.name || catalog.t("bubble.download.unnamed"),
                  size: catalog.bytes(d.bytes),
                  done: d.done,
                }
              : null;
          })(),
          phone: (() => {
            const p = f.phone ? phoneProgressOf(phone.activity()) : null;
            return p
              ? {
                  label: catalog.t(
                    p.sending
                      ? "bubble.phone.sending"
                      : "bubble.phone.receiving",
                  ),
                  done: p.done,
                  text: catalog.percent(Math.floor(p.done * 100)),
                  sending: p.sending,
                }
              : null;
          })(),
          countdown: (() => {
            const n = nearest(
              snap()?.general.today?.countdowns ?? [],
              new Date(Math.max(minute(), Date.now())),
            );
            return n
              ? {
                  name: n.c.name,
                  text:
                    n.days === 0
                      ? catalog.t("countdown.today")
                      : catalog.t("countdown.days", { count: n.days }),
                  today: n.days === 0,
                }
              : null;
          })(),
          steam: (() => {
            const g = f.steam ? steam.now() : null;
            return g
              ? {
                  name: g.name,
                  cover: g.cover,
                  done: g.progress,
                  text:
                    g.speed > 0
                      ? catalog.t("steam.speed", {
                          size: catalog.bytes(g.speed),
                        })
                      : catalog.percent(Math.floor(g.progress * 100)),
                }
              : null;
          })(),
          printer: f.printer
            ? printerActivity(printer.now(), (k, a) => catalog.t(k, a))
            : null,
          build: buildActivity(runningBuild(dev.now().builds), dev.clock()),
          server: serverActivity(dev.now().servers),
          live: (() => {
            const n = live.shown();
            if (!n) return null;
            const w = liveWords(n, (k, a) => catalog.t(k, a));
            return {
              id: n.id,
              source: n.source,
              tone: n.tone,
              label: w.label,
              value: w.value,
              news: n.news,
            };
          })(),
          parcel: (() => {
            const p =
              f.notifications && (snap()?.notifications.parcels ?? true)
                ? notifications.parcelNow()
                : null;
            if (!p) return null;
            return {
              id: p.n.id,
              carrier: p.parcel.carrier,
              status: p.parcel.status,
              label: catalog.t(`parcels.carrier.${p.parcel.carrier}`),
              text: catalog.t(`parcels.status.${p.parcel.status}`),
            };
          })(),
          deviceBattery: (() => {
            const d = lowest([
              deviceBattery.low()[0],
              iphoneLow(
                iphone.battery(),
                snap()?.general.iphone?.lowBattery ?? 20,
                Math.max(minute(), Date.now()),
              ),
            ]);
            return d
              ? {
                  name: d.name,
                  percent: d.percent,
                  text: catalog.percent(d.percent),
                }
              : null;
          })(),
          event: (() => {
            const n = Math.max(minute(), Date.now());
            const e = soonest(today().events, n, 15 * 60_000);
            return e
              ? {
                  soon: catalog.t("today.soon", {
                    count: Math.max(1, Math.ceil((e.start - n) / 60_000)),
                  }),
                }
              : null;
          })(),
          weather: (() => {
            const w = today().weather;
            return w
              ? {
                  code: w.code,
                  day: w.isDay,
                  temp: `${Math.round(w.temperature)}°`,
                }
              : null;
          })(),
          battery: (() => {
            const d = snap()?.device;
            if (!d || d.kind !== "portable" || d.power.battery === null)
              return null;
            const percent = Math.round(d.power.battery);
            return {
              percent,
              text: catalog.percent(percent),
              charging: d.power.charging,
              onBattery: d.power.onBattery,
            };
          })(),
        },
        notchItems(),
        notchMax(),
        recentFirst() ? { tracker: starts, now: Date.now() } : null,
      );
    });
    // Swipes on the closed drop while the music is what it shows: sideways
    // changes the song (Rust waits for the release to tell a swipe from a tap).
    const swipeable = createMemo(
      () => !open() && activities().primary?.kind === "media",
    );
    createEffect(onChange(swipeable, (on) => void bridge.surfaceSwipeable(on)));
    const offSwipe = on<{ dir: number }>("astra://swipe", ({ dir }) => {
      if (!swipeable()) return;
      media.command(dir > 0 ? "next" : "previous");
      const root = document.documentElement;
      root.dataset.swipe = dir > 0 ? "next" : "previous";
      window.setTimeout(() => delete root.dataset.swipe, 420);
    });
    onCleanup(() => void offSwipe.then((f) => f()));
    const activity = () => activities().primary;
    // The next things going on: bubbles beside the island's pill, segments of
    // the notch's tab. The drop shows nothing closed (it is hidden at rest).
    const others = () => (isFixedMode(mode()) ? activities().others : []);
    // «En curso»: the thing going on that was tapped (by its key), followed
    // live; when it ends while on show its last card stays, said as ended,
    // until the panel closes.
    let nowLast: NowDetail | null = null;
    const nowDetail = createMemo<NowDetail | null>(() => {
      const key = nowKey();
      if (!key) {
        nowLast = null;
        return null;
      }
      const all = [activities().primary, ...activities().others].filter((a): a is Activity => a !== null);
      const d = nowDetailOf(key, {
        t: (k, a) => catalog.t(k, a),
        bytes: (n) => catalog.bytes(n),
        percent: (n) => catalog.percent(n),
        steam: features().steam ? steam.now() : null,
        download: features().downloads ? downloading.now() : null,
        live: [...(live.shown() ? [live.shown()!] : []), ...live.ongoing()],
        liveWords: (n) => liveWords(n, (k, a) => catalog.t(k, a)),
        parcel: notifications.parcelNow(),
        activityOf: (kind, k) => all.find((a) => a.kind === kind && (k === undefined || nowKeyOf(a) === k)) ?? null,
        act: {
          steamDownloads: () => void steamBridge.downloads(),
          files: () => setChosen("files"),
          openLive: (id) => void liveBridge.open(id),
          openParcel: () => {
            const p = notifications.parcelNow();
            if (p && notifications.openable(p.n.appId))
              void notifications.open(p.n.id).then((ok) => !ok && setChosen("notifications"));
            else setChosen("notifications");
          },
          notifications: () => setChosen("notifications"),
          stopRecording: () => {
            if (recording.busy()) recording.stop();
            setChosen("shot");
          },
          system: () => setChosen("system"),
        },
      });
      if (d) nowLast = d;
      else if (nowLast && nowLast.key === key) nowLast = { ...nowLast, ended: true, status: catalog.t("now.ended"), progress: nowLast.progress === undefined ? undefined : 1, low: false, actions: nowLast.actions.filter((a) => a.id === "files" || a.id === "steam" || a.id === "list" || a.id === "system") };
      return d ?? nowLast;
    });
    // What the Files page does with the chat and the panel.
    const fileHooks: FileHooks = {
      canAsk: () => features().chat,
      ask: (path) => {
        setChosen("chat");
        void chat.attachFound(path);
        chat.requestFocus();
      },
      close: () => closePanel(),
      canSend: () => features().phone && phone.payload().on,
      send: (paths) => {
        phone.pick(paths);
        setChosen("phone");
      },
      tray: () => filesPrefs().tray,
      folders: () => filesPrefs().folders,
      settings: () => void settingsBridge.open("files"),
      canSnip,
      snip: () => void snip(),
      canRecord,
      recording: () => recording.busy(),
      record: toggleRecord,
    };
    const filesPage = filesView(catalog, files, fileHooks, open);
    const setDnd = (value: boolean) => {
      const s = snap();
      if (s)
        void settingsBridge.set("general", {
          ...s.general,
          doNotDisturb: value,
        });
    };
    const views: Record<ViewId, ViewSpec> = {
      approval: approvalView(catalog, agents, () => closePanel()),
      question: questionView(catalog, agents, () => closePanel()),
      notice: noticeView(catalog, notices, () => {
        setNotices((l) => l.slice(1));
        if (notices().length === 0) closePanel();
      }),
      notifications: notificationsView(catalog, notifications, open, notifAi),
      shot: shotView(catalog, shots, recording, {
        canAsk: () => features().chat,
        ask: (path) => {
          setChosen("chat");
          void chat.attachFound(path);
          chat.requestFocus();
        },
        canSend: () => features().phone && phone.payload().on,
        send: (path) => {
          phone.pick([path]);
          setChosen("phone");
        },
        close: () => closePanel(),
      }),
      arrived: arrivedView(
        catalog,
        notifications,
        () => setChosen("notifications"),
        () => closePanel(),
        // A copied code leaves the clipboard after 2 min (Windows only).
        () =>
          snap()?.platform?.os !== "linux" &&
          (snap()?.notifications.otpClear ?? true),
      ),
      incoming: incomingView(catalog, notifications, () => closePanel()),
      game: gameView(catalog, steam, () => closePanel()),
      printer: printerView(catalog, printer, () => closePanel()),
      dev: devView(catalog, dev),
      now: nowView(catalog, nowDetail),
      airpods: airpodsView(catalog, airpods),
      shortcut: shortcutView(catalog, shortcut, () => closePanel()),
      smartHome: smartHomeView(catalog, home),
      homeAlert: homeAlertView(
        catalog,
        home,
        () => {
          home.clearAlert();
          setChosen("smartHome");
        },
        () => {
          home.clearAlert();
          closePanel();
        },
      ),
      voice: voiceView(catalog, voice),
      dropTarget: dropTargetView(catalog, {
        device: dropDevice,
        zone: dropZone,
        zones,
        ai: () => AI_NAMES[snap()?.ai?.active ?? "anthropic"],
        count: dropCount,
      }),
      agent: agentView(catalog, agents, open),
      media: mediaView(catalog, media, lyrics, open, {
        // Off until the settings say otherwise (never "on" while they load).
        // The browser preview keeps its own (`?lyrics=on`, `?lyrics=none`).
        on: () =>
          IS_TAURI ? (snap()?.features.lyrics ?? false) : previewLyrics(),
        set: (on) => {
          if (!IS_TAURI) return setPreviewLyrics(on);
          const s = snap();
          if (s)
            void settingsBridge.set("features", { ...s.features, lyrics: on });
        },
      }, musicFavorite, watching),
      integrations: integrationsView(catalog, integrations),
      clock: clockView(
        catalog,
        open,
        () => features().chat && setChosen("chat"),
        today,
        () => snap()?.general.today?.place?.name ?? null,
        () => features().chat,
        iphone.reminders,
      ),
      timer: timerView(
        catalog,
        timer,
        reminders,
        open,
        { draft: reminderDraft, clearDraft: () => setReminderDraft(null) },
        stopwatch,
      ),
      note: noteView(catalog, note, open, noteFocus, () => setNoteFocus(false), () => (snap()?.general.iphone?.notes ? noteToIphone : null)),
      sound: soundView(catalog, open, () => current() === "sound", outputs, noise),
      files: filesPage.page,
      fileArrived: filesPage.arrived(() => setChosen("files")),
      phone: phoneView(catalog, phone, { seeFiles: () => setChosen("files") }),
      whatsNew: whatsNewView(catalog, news, () => {
        setNews(null);
        void whatsNewBridge.seen();
        closePanel();
      }),
      system: systemView(catalog, open, saving, iphone.battery),
      back: backView(catalog, away, today, reminders.list, {
        go: (view) => {
          away.dismiss();
          setChosen(view);
        },
        done: () => {
          away.dismiss();
          closePanel();
        },
        place: () => snap()?.general.today?.place?.name ?? null,
        join: (e) => (joinable(e, Date.now()) ? () => join(e) : null),
        appIcon: (id) => notifications.icon(id),
        digest: {
          store: digest,
          can: notifAi.summary,
          auto: () => notifAi.summary() && (nc()?.summaryOnBack ?? false),
        },
      }),
      inUse: inUseView(catalog, inUse, {
        controls: () => snap()?.general.callControls !== false,
        close: () => closePanel(),
      }),
      chat: chatView(
        catalog,
        chat,
        open,
        () => closePanel(),
        dragging,
        {
          config: () => snap()?.ai ?? null,
          keys: () => snap()?.aiKeys ?? {},
          models: () => snap()?.models ?? [],
        },
        () => snap()?.platform?.capture ?? null,
        dictation,
        (id) => selection.replace(id),
      ),
      palette: paletteView(
        catalog,
        createMemo(() =>
          buildActions(catalog, {
            features: features(),
            hasMedia: media.info() !== null,
            playing: media.info()?.playing ?? false,
            media: (a) => media.command(a),
            dnd: dnd(),
            setDnd,
            newChat: () => {
              chat.reset();
              chat.requestFocus();
              setChosen("chat");
            },
            agentSession: agents.focused()?.id ?? null,
            openTerminal: agents.terminal()
              ? (id) => agents.openTerminal(id)
              : undefined,
            openEditor: agents.editor()
              ? (id) => agents.openEditor(id)
              : undefined,
            quit: () => void systemBridge.quit(),
            close: () => closePanel(),
            timer: {
              state: timer.view().state,
              start: (s) => timer.start(s),
              pause: () => timer.pause(),
              resume: () => timer.resume(),
              stop: () => timer.stop(),
              show: () => setChosen("timer"),
            },
            note: openNote,
            snip: canSnip() ? () => void snip() : undefined,
            screen:
              features().chat &&
              features().screenLook &&
              snap()?.platform?.capture !== null
                ? () => void lookAtScreen()
                : undefined,
            record: canRecord()
              ? { recording: recording.busy(), toggle: toggleRecord }
              : undefined,
            reminder: () => {
              setChosen("timer");
              setReminderDraft({ text: "", error: null });
            },
            modes: personality().modes
              ? {
                  current: personality().mode,
                  set: (m) => void personalityBridge.apply(m),
                }
              : undefined,
            home:
              features().smartHome && home.tiles().length > 0
                ? { tiles: home.tiles(), act: (t, a) => home.act(t, a) }
                : undefined,
            sendPhone: () => void remoteBridge.sendClipboard(),
            // «Buscar mi iPhone» (its switch on): the island then says how it went.
            findPhone: snap()?.general.phonePush?.find && snap()?.general.remoteHttps ? () => void pushBridge.findPhone() : undefined,
            openFind: () => void integrationsBridge.openUrl(FIND_MY_URL),
            outputs: {
              list: outputs.list(),
              choose: (id) => void outputs.choose(id),
            },
            noise: noise.ready() ? { status: noise.ready()!, set: (m) => void noise.set(m) } : undefined,
            noteToIphone: snap()?.general.iphone?.notes && note.text().trim() ? () => void noteToIphone() : undefined,
            iphoneReminders: snap()?.general.iphone?.reminders
              ? {
                  list: openReminders(iphone.reminders()),
                  when: (r) => reminderWords(r, Date.now()),
                  show: () => setChosen("clock"),
                }
              : undefined,
          }),
        ),
        (text) => {
          if (!features().chat) return;
          setChosen("chat");
          // An answer still coming: the question waits in the chat's field.
          if (chat.busy()) chat.setDraft(text);
          else void chat.send(text, false);
          // Asked from the keyboard: the keyboard stays with the chat (Escape
          // stops the answer, a follow-up can be typed at once), as with the
          // palette's "New conversation".
          chat.requestFocus();
        },
        // Typed as a reminder: set it and show the list; one that could not
        // be read goes to the field under the timer, to be finished there.
        async (text) => {
          const r = await reminders.add(text);
          setChosen("timer");
          // With why it could not be set (no time in it, a time gone by…).
          if (!r.ok) setReminderDraft({ text, error: r.error });
          return r.ok;
        },
        () => closePanel(),
        dictation,
        {
          store: selection,
          ai: () => AI_NAMES[snap()?.ai?.active ?? "anthropic"],
          ask: (instruction, s) => {
            if (!features().chat) return;
            setChosen("chat");
            void chat.askSelection(s.id, instruction, s.preview, s.replace);
            selection.clear();
            chat.requestFocus();
          },
        },
        // The chat off: nothing in the palette offers to ask an AI.
        () => features().chat,
        // ASTRA's Settings pages it can open, as Settings lists them.
        createMemo(() => astraPages(snap()?.device.kind)),
        // «Oye ASTRA, búscame…»: the words said, once.
        () => {
          const q = paletteSeed;
          paletteSeed = null;
          return q;
        },
      ),
    };
    return (
      <Bubble
        catalog={catalog}
        placement={placement()}
        reducedMotion={reduced()}
        motionPreset={preset()}
        mode={mode()}
        pagePointer={pagePointer()}
        activity={activity()}
        others={others()}
        hud={hud.current()}
        mascot={
          personality().mascot
            ? {
                pose: voicePose() ?? mascot.pose(),
                size: personality().mascotSize,
              }
            : null
        }
        dot={features().inUse && isFixedMode(mode()) ? inUse.dot() : null}
        autoCloseSecs={snap()?.general.autoCloseSecs ?? 5}
        gap={snap()?.general.dropGap ?? 3}
        grab={snap()?.general.grabDepth ?? 14}
        textScale={look().scale}
        contrast={look().contrast}
        tone={tone()}
        accent={accent()}
        glass={glass()}
        outline={outline}
        view={views[current()]}
        pager={{
          count: dotsUnder(current(), available()),
          index: available().indexOf(current()),
          select: (i) => setChosen(available()[i] ?? null),
          label: (i) => catalog.t(`panel.view.${available()[i] ?? "clock"}`),
          groupLabel: catalog.t("panel.pages"),
          ids: available(),
        }}
        bindClose={(close) => (closePanel = close)}
        bindReveal={(reveal) => (revealPanel = reveal)}
        onTap={(on, slot) => {
          // «Sonido en tus AirPods» on show: a tap on the pill is its
          // «Deshacer» (Rust moves the sound back and says so).
          if (on === null && undoableRoute(hud.current(), Date.now())) {
            void airpodsBridge.undoRoute();
            return true;
          }
          // The camera and microphone dot says which apps use them.
          if (on === "dot") {
            setChosen("inUse");
            return;
          }
          // «Hola de nuevo» on show: it goes, and the drop opens on what
          // arrived meanwhile («Mientras no estabas»), if anything did.
          const greeting = hud.current()?.hud;
          if (on === null && greeting?.kind === "welcome") {
            hud.clear();
            if (!greeting.quiet && (away.card() !== null || away.open(greeting.since, greeting.until))) {
              setChosen("back");
              return;
            }
          }
          // An island's side bubble or a notch segment opens what it shows, and so does the pill
          // while it shows a call, a meeting, the stopwatch, a download, the
          // phone at work or a device low on battery; otherwise a
          // click (not something that just happened) opens the music while it plays.
          const first = activity();
          const tapped =
            on === "side"
              ? (others()[slot ?? 0] ?? null)
              : isFixedMode(mode()) &&
                  first &&
                  [
                    "call",
                    "meeting",
                    "stopwatch",
                    "download",
                    "steam",
                    "phone",
                    "device",
                    "recording",
                    "live",
                    "parcel",
                    "printer",
                    "dev",
                    "agent",
                    "timer",
                    "countdown",
                    "event",
                    "weather",
                    "battery",
                  ].includes(first.kind)
                ? first
                : null;
          if (tapped?.kind === "countdown") {
            setChosen("clock");
            return;
          }
          // A build or the servers: «Programación».
          if (tapped?.kind === "dev") {
            setChosen("dev");
            return;
          }
          // Printing: its card (the document, its pages, "Ver cola").
          if (tapped?.kind === "printer") {
            setChosen("printer");
            return;
          }
          // Steam downloading, a download, a live item, a parcel, the
          // recording, a device low on battery: «En curso», its card in the
          // island (what it is, how it goes, what can be done there).
          if (tapped && isNowKind(tapped.kind)) {
            const key = nowKeyOf(tapped);
            if (key) {
              setNowKey(key);
              setChosen("now");
              return;
            }
          }
          if (tapped?.kind === "call" && tapped.state === "ringing") {
            setChosen(
              notifications.showRinging() ? "incoming" : "notifications",
            );
            return;
          }
          // A missed call: its app opens (seen to), or the list where it is.
          if (tapped?.kind === "call" && tapped.state === "missed") {
            const m = notifications.missed();
            notifications.clearMissed();
            if (m && notifications.openable(m.appId))
              void notifications.open(m.id);
            else setChosen("notifications");
            return;
          }
          if (tapped) {
            // A notice is a page only while there is one; the list stands in.
            const view =
              tapped.kind === "notice" && notices().length === 0
                ? "notifications"
                : viewOfActivity(tapped.kind);
            setChosen(view);
            return;
          }
          const playing = features().media && (media.info()?.playing ?? false);
          const waiting =
            isFixedMode(mode()) && activity()?.kind === "notice"
              ? notices().length > 0
                ? "notice"
                : "notifications"
              : null;
          setChosen(
            tapChoice(
              chosen(),
              playing,
              snap()?.general.tapOpens ?? "media",
              waiting,
            ),
          );
        }}
        onPresence={(p) => {
          setPresence(p);
          // The pointer near, the panel open: a sign of life (asleep, Astro wakes).
          if (p !== "hidden") mascot.poke();
          const isOpen = p === "expanded" || p === "interactive";
          if (
            isOpen &&
            (current() === "notifications" || current() === "arrived")
          )
            notifications.markRead();
          // What just arrived is shown alone once; afterwards it is in the list.
          if (p === "hidden") {
            // «En curso» goes with the panel.
            setNowKey(null);
            notifications.clearArrived();
            files.clearArrived();
            // A capture's thumbnail, once seen, goes with the drop.
            if (shotShown !== null && shots.current()?.id === shotShown)
              shots.dismiss();
            shotShown = null;
            // Told once: the AirPods card, and a Shortcut's note once seen.
            airpods.clear();
            home.clearAlert();
            // The voice goes with the island (its reading stops).
            if (voice.state().phase !== "idle") voice.dismiss();
            if (shortcutShown) {
              shortcutShown = false;
              shortcut.clear();
            }
            // A selection not acted on is not offered again by surprise.
            selection.clear();
            // A request to type in the note is for this opening only.
            setNoteFocus(false);
            if (backShown) {
              backShown = false;
              away.dismiss();
            }
            if (newsShown && news() !== null) {
              newsShown = false;
              setNews(null);
              void whatsNewBridge.seen();
            }
            // A finished transfer is not kept; a message stays until closed.
            const pa = phone.activity()?.state;
            if (
              pa === "received" ||
              pa === "sent" ||
              pa === "failed" ||
              (!pa && phone.picking())
            )
              phone.close();
          }
          // A view suggested while the panel was open (a chat answer, a file
          // that arrived) is what the next tap opens: taken as soon as the
          // panel is no longer open and kept through "hidden", which would
          // otherwise forget it on its way (QA 160).
          if (isOpen) fromPending = false;
          else if (pendingView) {
            setChosen(pendingView);
            pendingView = null;
            fromPending = true;
          } else if (p === "hidden" && !fromPending) setChosen(null);
          else if (
            p !== "hidden" &&
            (chosen() === "palette" || chosen() === "inUse")
          )
            setChosen(null);
        }}
      />
    );
  }, root);
  void bridge.log("info", `surface ready (${catalog.tag})`);
  // Something had to be fixed at start-up: the drop says so once it is up.
  if (
    (boot?.notices.length ?? 0) > 0 &&
    !(first?.general.doNotDisturb ?? false)
  ) {
    setTimeout(() => revealOnStart?.(), 900);
  }
}

void main();
